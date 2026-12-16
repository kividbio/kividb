#!/usr/bin/env python3
"""Instructions per command, whole server, under callgrind.

The 1.3.0 notes quote what commands cost in instructions: the cost of
`key-access-tracking yes` (#21), every command a little cheaper (#867), a
write that feeds the replication stream a third cheaper (#894), the hash-tag
lock look of a Lua build (#889), and set, hash, sorted-set and list commands
by form and size (#764, #875), and the query clock of search (benchmarks/1.3.0/
search-clock). Wall-clock rates move with the host; instruction counts do not,
so these are gated tightly: a count more than 3 % over the recorded one fails
(1 % for the search rows, which are counted to the digit; 5 % where two runs of one
binary differ that much).

How: `scripts/perf/measure.sh` (the method of `scripts/perf/run.sh`, minus the
container) starts the engine's binary under `valgrind --tool=callgrind` with
instrumentation off, loads the keys, warms up, switches instrumentation on for
N pipelined commands (`redis-benchmark`, pipeline 16, one connection, or
`redis-cli --pipe` for the collections' commands) and off again. Instructions
over N is what the whole server spends a command: read, parse, execute,
reply, write. One worker thread on the Tokio loop; `CMP=plain` preloads a
memcmp whose cost does not depend on where its operands lie, so two builds of
the same code count the same. The binaries are the ones the other suites run
(v1.2.2's release binary and the candidate): the counts are of the shipped
code, not of a profiling build.

Configurations (each a fresh run of measure.sh; the label of a row is its name
in measure.sh, and a row is `ir_<label>`):
  core     GET and SET of 100 B and 1 KB, INCR, DEL, LPUSH, RPUSH, LPOP: what
           every command costs (#867); v1.2.2 beside
  stream   SET of 100 B with no backlog, with a kept backlog, with a replica
           and with the AOF (#894); v1.2.2 beside
  access   GET and SET of 100 B and 1 KB at pipeline 16, INCR, HGET, LPUSH,
           LPOP and a 16-key MGET with `key-access-tracking no` and `yes`
           (#21). Beside each pair `access_overhead_pct_<row>`: what `yes`
           adds, in percent, at most 3 (the notes say about
           1.5 for a GET; it was 9.9 before #21)
  tags     the hash-tag look of a Lua build: GET and SET of untagged and
           tagged keys, a 10-key MGET, a tagged and an alone EVALSHA, MULTI +
           2 SET + EXEC (#889; `lua=True`, the `lua,tls` builds); v1.2.2's
           `full` build beside
  sets     SADD, SISMEMBER, SMISMEMBER, SREM + SADD, SPOP + SADD on a set of
           128 strings (a block), 512 integers (an array) and 100,000
           strings (a table); SMEMBERS, SUNIONSTORE and SINTERSTORE of the
           100,000 (#764)
  hashes   HGET, HSET, HDEL + HSET, HINCRBY, HMGET, HGETALL on a hash of 10 and
           128 fields (a block) and of 100,000 (a table), HGETALL of the
           100,000 too (#764); v1.2.2 beside
  zsets    ZADD of a member there, ZINCRBY, ZSCORE, ZRANK, ZREVRANK, ZRANGE of
           10 from the start and from a random rank, ZRANGEBYSCORE, with a
           LIMIT offset, ZCOUNT, ZPOPMIN, ZADD + ZREMRANGEBYRANK,
           ZRANGEBYLEX and ZLEXCOUNT on equal scores, GEOSEARCH, on a sorted
           set of 128 (a block) and 100,000 members (#875); v1.2.2 beside
  search   `benchmarks/1.3.0/search-clock/run.sh`: FT.SEARCH and FT.AGGREGATE
           over 2,000 hashes, with and without a field TTL on each, per query

Gates: every row's count within 3 % of recorded (5 % for the rows with a 1 KB
value and for a sorted set of 100,000 members, which vary by that much between
two runs of one binary; the search rows 1 %, counted to the digit), the `access_overhead_pct_` rows as above. v1.2.2 runs beside
the candidate where the notes name a gain over it, so the gain is in the
recorded values (`recorded.v1_2_2` against `recorded.candidate`) and the
candidate's count cannot rise without failing. `valgrind` (and perl, for
`callgrind_annotate`), `cc`, and `redis-cli` and `redis-benchmark` (the 7.0.x
of Ubuntu's `redis-tools`, the version the notes were measured with) are
needed. A count depends on the compiler: a candidate built by another rustc
than the recorded one (`recorded.rustc`) may move a few percent without its
code changing, so build it with the version that is recorded.
"""
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, rel, bound  # noqa: E402
from nodes import free_port  # noqa: E402  (also makes SIGTERM stop what a suite started)

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", "..", "..", ".."))
PERF = os.path.join(REPO, "scripts", "perf", "measure.sh")
SEARCH_CLOCK = os.path.join(REPO, "benchmarks", "1.3.0", "search-clock", "run.sh")

BOTH = ("v1_2_2", "candidate")
CAND = ("candidate",)
S = Suite("60-instruction-counts", [
    Config("core", io="tokio", threads=1, engines=BOTH, self_hosted=True),
    Config("stream", io="tokio", threads=1, engines=BOTH, self_hosted=True),
    Config("access", io="tokio", threads=1, engines=CAND, self_hosted=True),
    Config("tags", io="tokio", threads=1, engines=BOTH, self_hosted=True, lua=True),
    Config("sets", io="tokio", threads=1, engines=CAND, self_hosted=True),
    Config("hashes", io="tokio", threads=1, engines=BOTH, self_hosted=True),
    Config("zsets", io="tokio", threads=1, engines=BOTH, self_hosted=True),
    Config("search", io="tokio", threads=1, engines=CAND, self_hosted=True),
])

PCT_ABS = 3.0        # a count 3 % over the recorded one fails
PCT_NOISY = 5.0      # rows whose count varies more between two runs of one binary
PCT_SEARCH = 1.0     # the search rows count to the digit
ACCESS_MAX_PCT = 3.0  # what `key-access-tracking yes` may add to a command (it added about 10 % before #21)

CORE = r"^(GET-100|SET-100|GET-1K|SET-1K|INCR|DEL|LPUSH|RPUSH|LPOP)$"
STREAM = r"^SET-100(-BACKLOG|-REPLICA|-AOF)?$"
ACCESS = r"(-p16-(no|yes)$)|^(INCR|HGET|LPUSH|LPOP|MGET16)-(no|yes)$"
SETS = r"^(SADD|SISMEMBER-HIT|SMISMEMBER|SREM-SADD|SPOP-SADD|SMEMBERS|SUNIONSTORE|SINTERSTORE)-(S128|I512|S100000)$"
HASHES = r"^(HGET-HIT|HSET|HDEL-HSET|HINCRBY|HMGET|HGETALL)-(H10|H128|H100000)$"
ZSETS = (r"^(ZADD-EXISTING|ZINCRBY|ZSCORE|ZRANK|ZRANGE-0-9|ZRANGE-DEEP|ZRANGEBYSCORE|ZPOPMIN-ZADD|"
         r"ZADD-ZREMRANGEBYRANK|GEOSEARCH|ZREVRANK|ZCOUNT|ZRANGEBYSCORE-OFFSET|ZRANGEBYLEX-EQ|ZLEXCOUNT-EQ)-(Z128|Z100000)$")
# What measure.sh is given per configuration: WORKLOADS, ONLY, SIZES and the
# counts N (commands a row), NBIG (the dear rows) and NDEEP.
GROUPS = {
    "core": dict(WORKLOADS="full", ONLY=CORE, N="20000"),
    "stream": dict(WORKLOADS="stream", ONLY=STREAM, N="20000"),
    "access": dict(WORKLOADS="access", ONLY=ACCESS, N="20000"),
    "tags": dict(WORKLOADS="tags", N="20000"),
    "sets": dict(WORKLOADS="sets", ONLY=SETS, SIZES="str:128 int:512 str:100000", N="20000", NBIG="20"),
    "hashes": dict(WORKLOADS="hashes", ONLY=HASHES, SIZES="10 128 100000", N="20000", NBIG="20"),
    "zsets": dict(WORKLOADS="zsets", ONLY=ZSETS, SIZES="128 100000", N="2000", NDEEP="600"),
}

# Two runs of one binary differ by under 1 % for most rows, and by up to 4.6 % for a
# 1 KB value (how many bytes each wake-up of the loop finds waiting) and for a sorted
# set of 100,000 members (the levels of its skiplist are drawn at random).
NOISY = re.compile(r"(_1K(_|$))|(_Z\d{4,}$)")


def tolerance(config, metric):
    """The percent over its recorded count a row may be."""
    if config == "search":
        return PCT_SEARCH
    return PCT_NOISY if NOISY.search(metric) else PCT_ABS


LINE = re.compile(r"^(\S+) (v1_2_2|candidate) (\d+)$")
ACCESS_PAIR = re.compile(r"^(?P<base>.+)-(?P<mode>no|yes)$")


def tool_path():
    """redis-cli and redis-benchmark: the 7.0.x of the system if there is one (the
    notes' counts were measured with it), else those next to $REGRESS_REDIS_SERVER."""
    dirs = []
    for d in ("/usr/bin",):
        if os.access(os.path.join(d, "redis-benchmark"), os.X_OK) and os.access(os.path.join(d, "redis-cli"), os.X_OK):
            dirs.append(d)
    srv = os.environ.get("REGRESS_REDIS_SERVER", "")
    if srv:
        dirs.append(os.path.dirname(srv))
    return os.pathsep.join(dirs + [os.environ.get("PATH", "")])


def need(*tools):
    for t in tools:
        if not shutil.which(t, path=tool_path()):
            raise RuntimeError("%s is needed on the PATH (apt: valgrind perl redis-tools)" % t)


def run_group(cmd, env, timeout):
    """Run cmd in a session of its own; on any exit (SIGTERM from the timeout included)
    stop every process it started."""
    p = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                         start_new_session=True, stdin=subprocess.DEVNULL)
    try:
        out, _ = p.communicate(timeout=timeout)
    finally:
        if p.poll() is None:
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except OSError:
                pass
            p.wait()
        else:
            try:
                os.killpg(p.pid, signal.SIGKILL)  # a valgrind or a server left behind
            except OSError:
                pass
    return p.returncode, out


def scale_n(ctx, env):
    f = float(os.environ.get("SCALE", "1") or 1)
    if f != 1:  # a smoke run: a few hundred commands a row, the code paths only
        for k in ("N", "NBIG", "NDEEP"):
            if k in env:
                env[k] = str(max(200 if k == "N" else 5, int(int(env[k]) * f)))
    return env


def measure(ctx):
    need("valgrind", "callgrind_annotate", "callgrind_control", "redis-cli", "redis-benchmark", "perl", "cc")
    g = dict(GROUPS[ctx.config.name])
    tmp = tempfile.mkdtemp(prefix="kividb-ir.")
    try:
        bindir = os.path.join(tmp, "bin", "perf-%s" % ctx.engine, "release")
        os.makedirs(bindir)
        os.symlink(os.path.abspath(ctx.bin), os.path.join(bindir, "kividb"))
        out = os.path.join(tmp, "out")
        env = dict(os.environ, PATH=tool_path(), BINROOT=os.path.join(tmp, "bin"), OUTDIR=out, MODEL="tokio",
                   CMP="plain", PORT=str(free_port()), KIVIDB_NO_UPDATE_CHECK="1")
        env.update(scale_n(ctx, g))
        for k in ("ONLY", "SIZES", "NBIG", "NDEEP", "PRELOAD", "SETUP", "SEED", "SERVER_EXTRA", "PIPE", "EXEC"):
            if k not in g:
                env.pop(k, None)
        rc, text = run_group(["bash", PERF, ctx.engine], env, timeout=1700)
        ctx.raw["measure_output"] = text[-60000:]
        rows, bad = {}, []
        for line in text.splitlines():
            m = LINE.match(line.strip())
            if m and m.group(2) == ctx.engine:
                rows[m.group(1)] = int(m.group(3))
            elif re.match(r"^\S+ (v1_2_2|candidate) (FAILED-TO-START|NO-BACKLOG|NO-REPLICA)", line):
                bad.append(line.strip())
        if rc != 0:
            bad.append("measure.sh exited %d" % rc)
        return rows, bad
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def search_clock(ctx):
    need("valgrind", "callgrind_annotate", "callgrind_control", "redis-cli", "python3")
    env = dict(os.environ, PATH=tool_path(), MODEL="tokio", DOCS="2000", Q="300", PORT=str(free_port()),
               KIVIDB_NO_UPDATE_CHECK="1")
    if float(os.environ.get("SCALE", "1") or 1) != 1:
        env.update(DOCS="200", Q="30", KINDS="search-knn aggregate-knn", TTLS="0 1")
    rc, text = run_group(["bash", SEARCH_CLOCK, "%s=%s" % (ctx.engine, os.path.abspath(ctx.bin))], env, timeout=1700)
    ctx.raw["measure_output"] = text[-60000:]
    rows, bad = {}, []
    for line in text.splitlines():
        parts = line.split()
        if len(parts) == 4 and parts[1].startswith("ttl=") and parts[2] == ctx.engine and parts[3].isdigit():
            rows["%s_ttl%s" % (parts[0].replace("-", "_"), parts[1][4:])] = int(parts[3])
        elif len(parts) >= 3 and parts[-1].endswith("FAILED"):
            bad.append(line.strip())
    if rc != 0:
        bad.append("run.sh exited %d" % rc)
    return rows, bad


@S.run
def run(ctx):
    name = ctx.config.name
    rows, bad = search_clock(ctx) if name == "search" else measure(ctx)
    if bad and ctx.engine == "candidate":
        raise RuntimeError("%s %s: %s" % (name, ctx.engine, "; ".join(bad)))
    if bad:  # v1.2.2 is the reference: a row it cannot run is left out, and said so
        ctx.raw["reference_rows_left_out"] = bad
        ctx.log("left out: %s" % "; ".join(bad))
    if not rows:
        raise RuntimeError("%s %s: no counts came out (see raw.measure_output)" % (name, ctx.engine))
    for label, ir in sorted(rows.items()):
        if ir <= 0:
            raise RuntimeError("%s %s: callgrind counted nothing" % (label, ctx.engine))
        metric = ("ir_%s" % label) if name == "search" else "ir_%s" % label.replace("-", "_")
        ctx.emit(metric, ir, "instr", "lower", gate=rel(tolerance(name, metric)))
    if name == "access":
        for label, ir in sorted(rows.items()):
            m = ACCESS_PAIR.match(label)
            if not m or m.group("mode") != "yes" or "%s-no" % m.group("base") not in rows:
                continue
            no = rows["%s-no" % m.group("base")]
            over = (ir - no) * 100.0 / no
            ctx.emit("access_overhead_pct_%s" % m.group("base").replace("-", "_"), over, "%", "lower",
                     gate=bound(max=ACCESS_MAX_PCT))


if __name__ == "__main__":
    sys.exit(S.main())
