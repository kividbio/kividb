/* Short scripts for suite 63 (#1167): each connection sends one script call
 * at a time, from one thread of its own, as a lock's or a counter's users do.
 *
 *   script_load <port> <connections> <warmup s> <seconds> <case>
 *
 * Cases:
 *   hot_eval     EVAL <compare-and-delete> 1 lock:hot <token> with the
 *                script's text, every connection on the one key `lock:hot`;
 *                the token is never the key's value, so every reply is :0
 *   hot_evalsha  the same by EVALSHA
 *   keys         EVALSHA <incr-expire> 1 cnt:<n> 1, n drawn per call from
 *                100,000 (no hash tag); every reply an integer
 *   tags         the same on {cnt:<n>}: each key its own hash tag
 *   asynq        asynq's enqueue script (`enqueueCmd`) by EVALSHA on
 *                asynq:{default}:t:<id> and asynq:{default}:pending, a new
 *                task id every call: every call on the one tag `default`;
 *                every reply :1
 *
 * Each connection loads both scripts first (SCRIPT LOAD). Prints one line of
 * JSON: the calls measured, calls a second, the p50 and p99 of a call in
 * microseconds, and how many replies were not what the case expects.
 */
#include <arpa/inet.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#define BUCKETS 200001 /* 1 us each, the last one 200 ms and over */
#define KEYS 100000

static const char *CAD =
    "if redis.call(\"GET\",KEYS[1])==ARGV[1] then return redis.call(\"DEL\",KEYS[1]) else return 0 end";
static const char *INCR =
    "local v=redis.call(\"INCRBY\",KEYS[1],ARGV[1]) "
    "if v==tonumber(ARGV[1]) then redis.call(\"EXPIRE\",KEYS[1],60) end return v";

static const char *ENQUEUE =
    "if redis.call(\"EXISTS\", KEYS[1]) == 1 then return 0 end "
    "redis.call(\"HSET\", KEYS[1], \"msg\", ARGV[1], \"state\", \"pending\", \"pending_since\", ARGV[3]) "
    "redis.call(\"LPUSH\", KEYS[2], ARGV[2]) return 1";

enum { HOT_EVAL, HOT_EVALSHA, KEYS_CASE, TAGS_CASE, ASYNQ_CASE };

static int port, mode;
static atomic_int measuring, stopping;

struct worker {
    pthread_t thread;
    int id;
    uint32_t *hist;
    uint64_t calls, bad;
};

static uint64_t now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000u + (uint64_t)t.tv_nsec;
}

static void send_all(int fd, const char *buf, size_t len) {
    while (len > 0) {
        ssize_t n = send(fd, buf, len, 0);
        if (n <= 0) {
            perror("send");
            exit(1);
        }
        buf += n;
        len -= (size_t)n;
    }
}

struct reader {
    char buf[4096];
    size_t start, end;
};

/* One line of a reply, without its CRLF, into line; its length. */
static size_t read_line(int fd, struct reader *r, char *line, size_t cap) {
    for (;;) {
        for (size_t i = r->start; i + 1 < r->end; i++) {
            if (r->buf[i] == '\r' && r->buf[i + 1] == '\n') {
                size_t len = i - r->start;
                if (len >= cap) len = cap - 1;
                memcpy(line, r->buf + r->start, len);
                line[len] = 0;
                r->start = i + 2;
                return len;
            }
        }
        if (r->start > 0) {
            memmove(r->buf, r->buf + r->start, r->end - r->start);
            r->end -= r->start;
            r->start = 0;
        }
        ssize_t n = recv(fd, r->buf + r->end, sizeof r->buf - r->end, 0);
        if (n <= 0) {
            fprintf(stderr, "the server closed the connection\n");
            exit(1);
        }
        r->end += (size_t)n;
    }
}

static size_t bulk(char *out, size_t cap, int argc, const char **argv) {
    size_t at = (size_t)snprintf(out, cap, "*%d\r\n", argc);
    for (int i = 0; i < argc; i++)
        at += (size_t)snprintf(out + at, cap - at, "$%zu\r\n%s\r\n", strlen(argv[i]), argv[i]);
    return at;
}

/* SCRIPT LOAD of body: its SHA-1, into sha (41 bytes). */
static void load(int fd, struct reader *r, const char *body, char *sha) {
    char out[1024], line[256];
    const char *argv[] = {"SCRIPT", "LOAD", body};
    send_all(fd, out, bulk(out, sizeof out, 3, argv));
    read_line(fd, r, line, sizeof line);
    if (strcmp(line, "$40") != 0) {
        fprintf(stderr, "SCRIPT LOAD answered %s\n", line);
        exit(1);
    }
    read_line(fd, r, line, sizeof line);
    memcpy(sha, line, 40);
    sha[40] = 0;
}

static void *run(void *arg) {
    struct worker *w = arg;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in sa = {.sin_family = AF_INET, .sin_port = htons((uint16_t)port)};
    sa.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (connect(fd, (struct sockaddr *)&sa, sizeof sa) != 0) {
        perror("connect");
        exit(1);
    }
    int one = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
    struct reader r = {.start = 0, .end = 0};
    char cad_sha[41], incr_sha[41], enq_sha[41], key[96], token[32], id[48], out[1024], line[256];
    load(fd, &r, CAD, cad_sha);
    load(fd, &r, INCR, incr_sha);
    load(fd, &r, ENQUEUE, enq_sha);
    /* A task message of about 100 bytes, as asynq's encoded ones are. */
    static const char msg[] = "type=email:deliver payload={\"user_id\":42,\"template_id\":\"welcome\"} "
                              "id=a3c1f0de-6b1e-4c55-9d2a-2b7f5e8e9a10 queue=default retry=25";
    uint64_t task = 0;
    uint64_t seed = 0x9E3779B97F4A7C15ull * (uint64_t)(w->id + 1);
    snprintf(token, sizeof token, "token-of-%02d", w->id % 100);
    while (!atomic_load(&stopping)) {
        size_t len;
        if (mode == HOT_EVAL) {
            const char *argv[] = {"EVAL", CAD, "1", "lock:hot", token};
            len = bulk(out, sizeof out, 5, argv);
        } else if (mode == HOT_EVALSHA) {
            const char *argv[] = {"EVALSHA", cad_sha, "1", "lock:hot", token};
            len = bulk(out, sizeof out, 5, argv);
        } else if (mode == ASYNQ_CASE) {
            snprintf(id, sizeof id, "%02d-%llu", w->id, (unsigned long long)++task);
            snprintf(key, sizeof key, "asynq:{default}:t:%s", id);
            const char *argv[] = {"EVALSHA", enq_sha, "2", key, "asynq:{default}:pending", msg, id, "1765400000"};
            len = bulk(out, sizeof out, 8, argv);
        } else {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            unsigned n = (unsigned)(seed % KEYS);
            snprintf(key, sizeof key, mode == TAGS_CASE ? "{cnt:%u}" : "cnt:%u", n);
            const char *argv[] = {"EVALSHA", incr_sha, "1", key, "1"};
            len = bulk(out, sizeof out, 5, argv);
        }
        uint64_t t0 = now_ns();
        send_all(fd, out, len);
        read_line(fd, &r, line, sizeof line);
        uint64_t took = now_ns() - t0;
        int ok = (mode == HOT_EVAL || mode == HOT_EVALSHA) ? strcmp(line, ":0") == 0
                 : mode == ASYNQ_CASE                      ? strcmp(line, ":1") == 0
                                                           : line[0] == ':';
        if (atomic_load(&measuring)) {
            uint64_t us = took / 1000;
            w->hist[us < BUCKETS ? us : BUCKETS - 1]++;
            w->calls++;
            w->bad += !ok;
        }
    }
    close(fd);
    return NULL;
}

static long pct(struct worker *ws, int n, double p) {
    uint64_t total = 0;
    for (int i = 0; i < n; i++) total += ws[i].calls;
    if (total == 0) return -1;
    uint64_t want = (uint64_t)(total * p), acc = 0;
    for (long b = 0; b < BUCKETS; b++) {
        for (int i = 0; i < n; i++) acc += ws[i].hist[b];
        if (acc > want) return b;
    }
    return BUCKETS - 1;
}

int main(int argc, char **argv) {
    if (argc != 6) {
        fprintf(stderr, "usage: script_load <port> <connections> <warmup s> <seconds> "
                        "<hot_eval|hot_evalsha|keys|tags|asynq>\n");
        return 2;
    }
    port = atoi(argv[1]);
    int conns = atoi(argv[2]);
    double warmup = atof(argv[3]), seconds = atof(argv[4]);
    if (strcmp(argv[5], "hot_eval") == 0) mode = HOT_EVAL;
    else if (strcmp(argv[5], "hot_evalsha") == 0) mode = HOT_EVALSHA;
    else if (strcmp(argv[5], "keys") == 0) mode = KEYS_CASE;
    else if (strcmp(argv[5], "tags") == 0) mode = TAGS_CASE;
    else if (strcmp(argv[5], "asynq") == 0) mode = ASYNQ_CASE;
    else {
        fprintf(stderr, "unknown case %s\n", argv[5]);
        return 2;
    }
    struct worker *ws = calloc((size_t)conns, sizeof *ws);
    for (int i = 0; i < conns; i++) {
        ws[i].id = i;
        ws[i].hist = calloc(BUCKETS, sizeof(uint32_t));
        pthread_create(&ws[i].thread, NULL, run, &ws[i]);
    }
    usleep((useconds_t)(warmup * 1e6));
    atomic_store(&measuring, 1);
    uint64_t t0 = now_ns();
    usleep((useconds_t)(seconds * 1e6));
    atomic_store(&measuring, 0);
    double took = (double)(now_ns() - t0) / 1e9;
    atomic_store(&stopping, 1);
    uint64_t calls = 0, bad = 0;
    for (int i = 0; i < conns; i++) {
        pthread_join(ws[i].thread, NULL);
        calls += ws[i].calls;
        bad += ws[i].bad;
    }
    printf("{\"calls\": %llu, \"ops\": %.1f, \"p50\": %ld, \"p99\": %ld, \"bad\": %llu, \"seconds\": %.3f}\n",
           (unsigned long long)calls, (double)calls / took, pct(ws, conns, 0.5), pct(ws, conns, 0.99),
           (unsigned long long)bad, took);
    return 0;
}
