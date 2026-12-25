/* knn-writes.c: one paced writer of vectors beside concurrent KNN searches.
 *
 *   cc -O3 -march=native -o knn-writes scripts/perf/knn-writes.c -lpthread -lm
 *   knn-writes PORT load DOCS DIM [ALGO]
 *   knn-writes PORT run SHAPE SEARCHERS WRITES_PER_S SECONDS DIM DOCS [WRITE]
 *   knn-writes PORT recall DIM DOCS
 *
 * load    creates the index `idx` (HASH, ALGO HNSW or FLAT, FLOAT32 COSINE,
 *         M 16, EF_CONSTRUCTION 200, TAG fields `kb` and `file`; for
 *         `cache` also a NUMERIC `t`, and a string of 1,000 bytes for each
 *         document) and writes
 *         DOCS documents over 8 connections; returns when none waits to be
 *         linked. `kb` has 10 values, `file` one for each 100 documents.
 * run     SEARCHERS connections each send KNN 10 after KNN 10, and one
 *         connection writes, a write started every 1/WRITES_PER_S seconds or
 *         when the one before it is answered. SHAPE: `all` (no filter), `kb`
 *         (a tenth of the documents), `file` (100 documents). WRITE: `new`
 *         (a new document each, the default), `cache` (a semantic cache's
 *         write, as Octelium sends it: FT._LIST; HSET, SET and PERSIST in
 *         MULTI/EXEC; a count of the `file`'s documents; its oldest; a DEL,
 *         here of the document written, so that the index keeps its size.
 *         Each search is followed by an MGET of 8, which its time
 *         includes. Load with WRITE=cache in the environment), `update` (one that is there),
 *         `multi` (new, inside MULTI/EXEC), `ping` (a PING in its place:
 *         what a command that costs nothing waits for its turn). WRITERS in
 *         the environment: how many connections write, 1 if not set, each at
 *         that rate; a rate no server reaches (100000) is a writer with no
 *         pace of its own, which writes again as soon as it is answered. The
 *         writers' starts are spread over one interval. PER in the
 *         environment, for load and run: documents a `file` has, 100 if not
 *         set.
 * recall  KNN 10 at EF_RUNTIME 64 against the exact answer, 200 queries.
 *
 * One line a run: searches/s, their p50 and p99, writes/s, their p50 and p99
 * (ms). See scripts/perf/knn-writes.sh, which starts the servers.
 */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <math.h>
#include <netinet/tcp.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#define CLUSTERS 200

static int port, dim, docs, per = 100, cache;
static float *centres;

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

static uint64_t next(uint64_t *s) {
    uint64_t z = (*s += 0x9e3779b97f4a7c15ull);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}

static float unit(uint64_t *s) { return (float)((next(s) >> 40) / 8388608.0 - 1.0); }

static void make_centres(void) {
    centres = malloc(sizeof(float) * CLUSTERS * dim);
    uint64_t s = 42;
    for (long i = 0; i < (long)CLUSTERS * dim; i++) centres[i] = unit(&s);
}

/* The vector numbered `n`: near one of the centres. */
static void vector(uint64_t n, float *out) {
    uint64_t s = n * 7919 + 17;
    const float *c = centres + (next(&s) % CLUSTERS) * dim;
    for (int i = 0; i < dim; i++) out[i] = c[i] + 0.8f * unit(&s);
}

typedef struct {
    int fd;
    char *in;
    size_t len, at, cap;
} Conn;

static void die(const char *what) {
    fprintf(stderr, "%s: %s\n", what, strerror(errno));
    exit(1);
}

static Conn dial(void) {
    Conn c = {.cap = 1 << 16};
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    c.fd = socket(AF_INET, SOCK_STREAM, 0);
    if (connect(c.fd, (void *)&a, sizeof a)) die("connect");
    int one = 1;
    setsockopt(c.fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
    c.in = malloc(c.cap);
    return c;
}

static void put(Conn *c, const char *b, size_t n) {
    while (n) {
        ssize_t w = write(c->fd, b, n);
        if (w <= 0) die("write");
        b += w;
        n -= w;
    }
}

static void fill(Conn *c) {
    if (c->at == c->len) c->at = c->len = 0;
    if (c->len == c->cap) {
        if (c->at) {
            memmove(c->in, c->in + c->at, c->len - c->at);
            c->len -= c->at;
            c->at = 0;
        } else {
            c->in = realloc(c->in, c->cap *= 2);
        }
    }
    ssize_t r = read(c->fd, c->in + c->len, c->cap - c->len);
    if (r <= 0) die("read");
    c->len += r;
}

static long line(Conn *c, char *kind, char *text, size_t room) {
    size_t i = c->at;
    for (;;) {
        for (; i + 1 < c->len; i++)
            if (c->in[i] == '\r' && c->in[i + 1] == '\n') {
                *kind = c->in[c->at];
                size_t n = i - c->at - 1;
                if (n >= room) n = room - 1;
                memcpy(text, c->in + c->at + 1, n);
                text[n] = 0;
                c->at = i + 2;
                return atol(text);
            }
        size_t off = i - c->at;
        fill(c);
        i = c->at + off;
    }
}

/* Read one reply. `keys` takes the bulk strings that begin with "d:". */
static long reply(Conn *c, char (*keys)[32], int *nkeys) {
    char kind, text[256];
    long n = line(c, &kind, text, sizeof text);
    if (kind == '-') {
        fprintf(stderr, "error reply: %s\n", text);
        exit(1);
    }
    if (kind == '$' && n >= 0) {
        while (c->len - c->at < (size_t)n + 2) fill(c);
        if (keys && n > 2 && n < 32 && !memcmp(c->in + c->at, "d:", 2)) {
            memcpy(keys[*nkeys], c->in + c->at, n);
            keys[(*nkeys)++][n] = 0;
        }
        c->at += n + 2;
    } else if (kind == '*' || kind == '%') {
        for (long i = 0; i < n * (kind == '%' ? 2 : 1); i++) reply(c, keys, nkeys);
    }
    return n;
}

static size_t arg(char *b, const void *v, size_t n) {
    size_t at = sprintf(b, "$%zu\r\n", n);
    memcpy(b + at, v, n);
    memcpy(b + at + n, "\r\n", 2);
    return at + n + 2;
}
static size_t word(char *b, const char *s) { return arg(b, s, strlen(s)); }

/* How many values `file` has. */
static long files(void) { return docs > per ? docs / per : 1; }

static size_t hset(char *b, long id, uint64_t seed, float *v) {
    char t[32];
    size_t n = sprintf(b, cache ? "*10\r\n" : "*8\r\n");
    vector(seed, v);
    n += word(b + n, "HSET");
    sprintf(t, "d:%ld", id);
    n += word(b + n, t);
    n += word(b + n, "kb");
    sprintf(t, "k%ld", id % 10);
    n += word(b + n, t);
    n += word(b + n, "file");
    sprintf(t, "f%ld", id % files());
    n += word(b + n, t);
    if (cache) {
        n += word(b + n, "t");
        sprintf(t, "%ld", id);
        n += word(b + n, t);
    }
    n += word(b + n, "v");
    n += arg(b + n, v, 4 * dim);
    return n;
}

static size_t knn(char *b, const char *shape, uint64_t *s, float *v, const char *tail) {
    char q[160], f[64];
    long r = next(s) >> 1;
    if (!strcmp(shape, "all")) strcpy(f, "*");
    else if (!strcmp(shape, "kb")) sprintf(f, "(@kb:{k%ld})", r % 10);
    else sprintf(f, "(@file:{f%ld})", r % files());
    snprintf(q, sizeof q, "%s=>[KNN 10 @v $q%s AS s]", f, tail);
    vector((1ull << 40) + (next(s) >> 24), v);
    size_t n = sprintf(b, "*13\r\n");
    n += word(b + n, "FT.SEARCH");
    n += word(b + n, "idx");
    n += word(b + n, q);
    n += word(b + n, "PARAMS");
    n += word(b + n, "2");
    n += word(b + n, "q");
    n += arg(b + n, v, 4 * dim);
    n += word(b + n, "RETURN");
    n += word(b + n, "1");
    n += word(b + n, "s");
    n += word(b + n, "NOCONTENT");
    n += word(b + n, "DIALECT");
    n += word(b + n, "2");
    return n;
}

typedef struct {
    pthread_t t;
    int n;
    const char *shape;
    double *ms;
    long count, cap;
} Worker;

static double begin_at, end_at;
static const char *write_kind = "new";
static double write_rate;

static void took(Worker *w, double from, double to) {
    if (from < begin_at || to > end_at) return;
    if (w->count == w->cap) w->ms = realloc(w->ms, sizeof(double) * (w->cap = w->cap * 2 + 1024));
    w->ms[w->count++] = (to - from) * 1e3;
}

/* `SET x:ID` of 1,000 bytes: what the document stands for. */
static size_t set_data(char *b, long id) {
    char k[32];
    int l = sprintf(k, "x:%ld", id);
    return sprintf(b, "*3\r\n$3\r\nSET\r\n$%d\r\n%s\r\n$1000\r\n%01000d\r\n", l, k, 7);
}

static void *searcher(void *p) {
    Worker *w = p;
    Conn c = dial();
    char *b = malloc(4 * dim + 8192);
    float *v = malloc(4 * dim);
    uint64_t s = 1000 + w->n;
    for (double t = now(); t < end_at;) {
        size_t n = knn(b, w->shape, &s, v, "");
        t = now();
        put(&c, b, n);
        reply(&c, NULL, NULL);
        if (cache) {
            n = sprintf(b, "*9\r\n$4\r\nMGET\r\n");
            for (int i = 0; i < 8; i++) {
                char k[32];
                int l = sprintf(k, "x:%ld", (long)(next(&s) % docs));
                n += sprintf(b + n, "$%d\r\n%s\r\n", l, k);
            }
            put(&c, b, n);
            reply(&c, NULL, NULL);
        }
        double done = now();
        took(w, t, done);
        t = done;
    }
    return NULL;
}

/* What `cache` sends after its transaction wrote document `id`. */
static void make_room(Conn *c, char *b, long id) {
    char f[32], k[32];
    int l = sprintf(f, "@file:{f%ld}", id % files());
    put(c, b, sprintf(b, "*8\r\n$9\r\nFT.SEARCH\r\n$3\r\nidx\r\n$%d\r\n%s\r\n$5\r\nLIMIT\r\n"
                         "$1\r\n0\r\n$1\r\n0\r\n$7\r\nDIALECT\r\n$1\r\n2\r\n", l, f));
    reply(c, NULL, NULL);
    put(c, b, sprintf(b, "*11\r\n$9\r\nFT.SEARCH\r\n$3\r\nidx\r\n$%d\r\n%s\r\n$6\r\nSORTBY\r\n"
                         "$1\r\nt\r\n$3\r\nASC\r\n$5\r\nLIMIT\r\n$1\r\n0\r\n$1\r\n1\r\n$7\r\n"
                         "DIALECT\r\n$1\r\n2\r\n", l, f));
    reply(c, NULL, NULL);
    l = sprintf(k, "d:%ld", id);
    put(c, b, sprintf(b, "*2\r\n$3\r\nDEL\r\n$%d\r\n%s\r\n", l, k));
    reply(c, NULL, NULL);
}

static void *writer(void *p) {
    Worker *w = p;
    Conn c = dial();
    char *b = malloc(4 * dim + 8192);
    float *v = malloc(4 * dim);
    int multi = cache || !strcmp(write_kind, "multi"), update = !strcmp(write_kind, "update");
    int ping = !strcmp(write_kind, "ping");
    uint64_t s = (uint64_t)(now() * 1e6) + 10000019ull * w->n, from = s;
    long id = docs + (long)(from % 1000000000);
    int writers = getenv("WRITERS") ? atoi(getenv("WRITERS")) : 1;
    double due = now() + (double)(w->n % writers) / writers / write_rate;
    while (now() < end_at) {
        size_t n = 0;
        if (multi) n += sprintf(b, "*1\r\n$5\r\nMULTI\r\n");
        if (ping) n += sprintf(b, "*1\r\n$4\r\nPING\r\n");
        else n += hset(b + n, update ? (long)(next(&s) % docs) : id++, next(&s) >> 20, v);
        if (cache) {
            char k[32];
            int l = sprintf(k, "d:%ld", id - 1);
            n += set_data(b + n, (id - 1) % docs);
            n += sprintf(b + n, "*2\r\n$7\r\nPERSIST\r\n$%d\r\n%s\r\n", l, k);
        }
        if (multi) n += sprintf(b + n, "*1\r\n$4\r\nEXEC\r\n");
        double t = now();
        if (t < due) {
            usleep((due - t) * 1e6);
            t = now();
        }
        if (cache) {
            put(&c, "*1\r\n$8\r\nFT._LIST\r\n", 18);
            reply(&c, NULL, NULL);
        }
        put(&c, b, n);
        for (int i = 0; i < (cache ? 5 : multi ? 3 : 1); i++) reply(&c, NULL, NULL);
        if (cache) make_room(&c, b, id - 1);
        took(w, t, now());
        due += 1 / write_rate;
        if (due < t) due = t; /* what was not written in time is not made up for */
    }
    /* The new documents go, so that the next run finds the index as this did. */
    for (long d = docs + (long)(from % 1000000000); d < id; d++) {
        char k[32];
        sprintf(k, "d:%ld", d);
        put(&c, b, sprintf(b, "*2\r\n$3\r\nDEL\r\n$%zu\r\n%s\r\n", strlen(k), k));
        reply(&c, NULL, NULL);
    }
    return NULL;
}

static void *loader(void *p) {
    Worker *w = p;
    Conn c = dial();
    char *b = malloc(4 * dim + 8192);
    float *v = malloc(4 * dim);
    for (long id = w->n; cache && id < docs; id += 8) {
        put(&c, b, set_data(b, id));
        reply(&c, NULL, NULL);
    }
    for (long id = w->n; id < docs; id += 8 * 8)
        for (int pass = 0; pass < 2; pass++)
            for (long i = id; i < docs && i < id + 8 * 8; i += 8)
                if (pass == 0) put(&c, b, hset(b, i, i, v));
                else reply(&c, NULL, NULL);
    return NULL;
}

static int by_value(const void *a, const void *b) {
    double x = *(double *)a, y = *(double *)b;
    return x < y ? -1 : x > y;
}
static double at(Worker *w, double q) {
    return w->count ? w->ms[(long)(q * (w->count - 1))] : 0;
}

/* The number after `name` in FT.INFO, or -1. */
static long info(Conn *c, const char *name) {
    put(c, "*2\r\n$7\r\nFT.INFO\r\n$3\r\nidx\r\n", 27);
    usleep(100000);
    fill(c);
    c->in[c->len - 1] = 0;
    char *p = memmem(c->in + c->at, c->len - c->at, name, strlen(name));
    long n = -1;
    if (p) {
        p += strlen(name) + 2;
        if (*p == '$') p = strchr(p, '\n');
        if (p) n = atol(p + 1);
    }
    c->at = c->len = 0;
    return n;
}

int main(int argc, char **argv) {
    if (argc < 5) return fprintf(stderr, "see the top of the file\n"), 1;
    port = atoi(argv[1]);
    if (getenv("PER")) per = atoi(getenv("PER"));
    if (per < 1) return fprintf(stderr, "PER is a number of documents, 1 or more\n"), 1;
    cache = getenv("WRITE") && !strcmp(getenv("WRITE"), "cache");
    if (!strcmp(argv[2], "load")) {
        docs = atoi(argv[3]);
        dim = atoi(argv[4]);
        const char *algo = argc > 5 ? argv[5] : "HNSW";
        make_centres();
        Conn c = dial();
        char q[512];
        int flat = !strcmp(algo, "FLAT");
        snprintf(q, sizeof q,
                 "FT.CREATE idx ON HASH PREFIX 1 d: SCHEMA kb TAG file TAG %s"
                 "v VECTOR %s %d TYPE FLOAT32 DIM %d DISTANCE_METRIC COSINE%s\r\n",
                 cache ? "t NUMERIC SORTABLE " : "", algo, flat ? 6 : 10, dim, flat ? "" : " M 16 EF_CONSTRUCTION 200");
        put(&c, q, strlen(q));
        reply(&c, NULL, NULL);
        double t = now();
        Worker w[8] = {0};
        for (int i = 0; i < 8; i++) w[i].n = i, pthread_create(&w[i].t, NULL, loader, &w[i]);
        for (int i = 0; i < 8; i++) pthread_join(w[i].t, NULL);
        while (info(&c, "hnsw_backlog") > 0) usleep(200000);
        printf("loaded %d x %d in %.1f s\n", docs, dim, now() - t);
        return 0;
    }
    if (!strcmp(argv[2], "recall")) {
        dim = atoi(argv[3]);
        docs = atoi(argv[4]);
        make_centres();
        Conn c = dial();
        char *b = malloc(4 * dim + 8192);
        float *v = malloc(4 * dim);
        const char *shapes[] = {"all", "kb"};
        for (int h = 0; h < 2; h++) {
            int same = 0;
            for (int i = 0; i < 200; i++) {
                char got[2][10][32];
                int n[2] = {0, 0};
                for (int exact = 0; exact < 2; exact++) {
                    uint64_t s = 5000 + i;
                    /* EF_RUNTIME as many as there are documents: exact in effect. */
                    char ef[40];
                    sprintf(ef, " EF_RUNTIME %d", exact ? 20000 : 64);
                    put(&c, b, knn(b, shapes[h], &s, v, ef));
                    reply(&c, got[exact], &n[exact]);
                }
                for (int x = 0; x < n[0]; x++)
                    for (int y = 0; y < n[1]; y++) same += !strcmp(got[0][x], got[1][y]);
            }
            printf("recall@10 %s %.4f\n", shapes[h], same / 2000.0);
        }
        return 0;
    }
    if (argc < 9) return fprintf(stderr, "see the top of the file\n"), 1;
    const char *shape = argv[3];
    int n = atoi(argv[4]);
    write_rate = atof(argv[5]);
    double seconds = atof(argv[6]);
    dim = atoi(argv[7]);
    docs = atoi(argv[8]);
    if (argc > 9) write_kind = argv[9];
    cache = !strcmp(write_kind, "cache");
    make_centres();
    begin_at = now() + 1;
    end_at = begin_at + seconds;
    int writers = getenv("WRITERS") ? atoi(getenv("WRITERS")) : 1;
    if (write_rate <= 0) writers = 0;
    Worker *w = calloc(n + writers + 1, sizeof *w), all = {0};
    for (int i = 0; i < n; i++) {
        w[i].n = i, w[i].shape = shape;
        pthread_create(&w[i].t, NULL, searcher, &w[i]);
    }
    for (int i = n; i < n + writers; i++) {
        w[i].n = i;
        pthread_create(&w[i].t, NULL, writer, &w[i]);
    }
    for (int i = 0; i < n + writers; i++) pthread_join(w[i].t, NULL);
    for (int i = n + 1; i < n + writers; i++) { /* the writers' as one's */
        w[n].ms = realloc(w[n].ms, sizeof(double) * (w[n].count + w[i].count + 1));
        memcpy(w[n].ms + w[n].count, w[i].ms, sizeof(double) * w[i].count);
        w[n].count += w[i].count;
    }
    for (int i = 0; i < n; i++) all.count += w[i].count;
    all.ms = malloc(sizeof(double) * (all.count + 1));
    long k = 0;
    for (int i = 0; i < n; i++)
        for (long j = 0; j < w[i].count; j++) all.ms[k++] = w[i].ms[j];
    qsort(all.ms, all.count, sizeof(double), by_value);
    qsort(w[n].ms, w[n].count, sizeof(double), by_value);
    printf("%-5s %-6s writers %-2d searchers %-3d offered %-5.0f | searches/s %8.0f p50 %7.2f p99 %7.2f | "
           "writes/s %6.0f p50 %7.2f p99 %7.2f\n",
           shape, write_kind, writers, n, write_rate, all.count / seconds, at(&all, .5), at(&all, .99),
           w[n].count / seconds, at(&w[n], .5), at(&w[n], .99));
    return 0;
}
