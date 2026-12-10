#!/usr/bin/env python3
"""#1167: short scripts from many clients on ONE key. The compare-and-delete
lock release (yii2-redis `Mutex`, Nextcloud's `cad`, redlock):

  if redis.call("GET",KEYS[1])==ARGV[1] then return redis.call("DEL",KEYS[1]) else return 0 end

sent by 32 connections, one call at a time each, all on the key `lock:hot`,
which holds a value no call's token matches (every reply is `:0`): by `EVAL`
with the script's text (`hot_eval`) and by `EVALSHA` (`hot_evalsha`). Scripts
on one key run one at a time on every engine. A script that finds the key's
turn held is queued for it, and whoever holds the turn runs the ones queued
(#1167; docs/SCRIPTS.md, "Scripts on one key"), rather than each waiting for
the turn asleep on its connection's thread and being woken for it in turn.

Guard rows, the cases that were ahead already: `keys`, `EVALSHA` of an
`INCRBY` + `EXPIRE` script on keys drawn per call from 100,000 (no hash
tag), and `tags`, the same on `{cnt:<n>}` (a hash tag a key).

The load is `lib/script_load.c` (one thread a connection, built once into
$REGRESS_CACHE; needs a C compiler). Before anything is measured, each case
runs 4 connections for half a second under MONITOR: every call must be the
case's script with one key in the KEYS position, on `lock:hot` for the hot
cases, and on many keys (1,000 distinct at least, or half the calls)
without (`keys`) and with (`tags`) a hash tag. A reply other than the case's (`:0`, an integer) fails the suite.

Configurations `uring4` (`--threads 4`, Redis `--io-threads 4`) and `uring2`
(`--threads 2`, `--io-threads 2`), the issue's two; the server's threads
pinned to the first half of the CPUs this process may use, the load to the
other half (`REGRESS_SERVER_CPUS` / `REGRESS_CLIENT_CPUS` choose others).
ROUNDS rounds of every case, interleaved, SECONDS each after a WARMUP; the
median: calls a second (`<case>_ops`), p50 and p99 of a call. The
candidate must run at least 90 % of the hot calls beside others (`INFO
stats`, kept in the raw data, with the share the holder of the key's turn
ran: `hot_by_holder_pct`), or the suite fails.

Gates in the same session (FLOORS, per configuration): the hot cases at
least 0.8x Redis's calls a second with `--threads 4` and 1.3x with
`--threads 2`, and at least V1_2_2_FLOOR times v1.2.2's; `keys` and `tags`
at least 1.1x and 1.4x Redis's; every rate within 10 % of recorded.
Latencies are shown. Needs the `lua,tls` builds (`--candidate-full`); `min_cpus=8`,
recorded on a `Standard_D8s_v5`.
"""
import json
import os
import re
import socket
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, THROUGHPUT, vs_redis, vs_v1_2_2, info, median  # noqa: E402
from nodes import Nodes  # noqa: E402

S = Suite("63-scripts-one-key", [
    Config("uring4", io="uring", threads=4, self_hosted=True, lua=True),
    Config("uring2", io="uring", threads=2, self_hosted=True, lua=True),
], min_cpus=8)

LIB = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib")
CONNS = 32
WARMUP = 1.0
SECONDS = 5.0
ROUNDS = 3
CASES = ("hot_eval", "hot_evalsha", "keys", "tags")
HOT = ("hot_eval", "hot_evalsha")
CAD = 'if redis.call("GET",KEYS[1])==ARGV[1] then return redis.call("DEL",KEYS[1]) else return 0 end'
INCR = ('local v=redis.call("INCRBY",KEYS[1],ARGV[1]) '
        'if v==tonumber(ARGV[1]) then redis.call("EXPIRE",KEYS[1],60) end return v')
# Per configuration: the hot cases' floor against Redis, and the floor of
# `keys` and `tags` against Redis (the recorded factor with room to spare).
FLOORS = {"uring4": (0.8, 1.1), "uring2": (1.3, 1.4)}
V1_2_2_FLOOR = 1.0


def gates(config):
    hot_floor, guard_floor = FLOORS[config]
    out = {}
    for case in CASES:
        if case in HOT:
            out[case + "_ops"] = [vs_redis(1 / hot_floor), vs_v1_2_2(1 / V1_2_2_FLOOR), THROUGHPUT]
        else:
            out[case + "_ops"] = [vs_redis(1 / guard_floor), THROUGHPUT]
    return out


def parse_cpus(text):
    out = set()
    for part in text.split(","):
        part = part.strip()
        if "-" in part:
            a, b = part.split("-")
            out.update(range(int(a), int(b) + 1))
        elif part:
            out.add(int(part))
    return out


def cpu_split():
    server, client = os.environ.get("REGRESS_SERVER_CPUS"), os.environ.get("REGRESS_CLIENT_CPUS")
    cpus = sorted(os.sched_getaffinity(0))
    half = len(cpus) // 2
    return (parse_cpus(server) if server else set(cpus[:half]),
            parse_cpus(client) if client else set(cpus[half:]))


def pin(pid, cpus):
    for tid in os.listdir("/proc/%d/task" % pid):
        try:
            os.sched_setaffinity(int(tid), cpus)
        except OSError:
            pass  # a thread that ended meanwhile


def cpu_seconds(pid):
    with open("/proc/%d/stat" % pid) as f:
        fields = f.read().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def load_bin():
    """lib/script_load.c, built once into $REGRESS_CACHE."""
    cache = os.environ.get("REGRESS_CACHE", os.path.expanduser("~/.cache/kividb-regress"))
    os.makedirs(cache, exist_ok=True)
    src = os.path.join(LIB, "script_load.c")
    out = os.path.join(cache, "script_load")
    if not os.path.exists(out) or os.path.getmtime(out) < os.path.getmtime(src):
        subprocess.run([os.environ.get("CC", "cc"), "-O2", "-pthread", "-o", out, src], check=True)
    return out


def run_load(load, port, conns, warmup, seconds, case, cpus):
    res = subprocess.run([load, str(port), str(conns), str(warmup), str(seconds), case], capture_output=True,
                         text=True, timeout=warmup + seconds + 120,
                         preexec_fn=lambda: os.sched_setaffinity(0, cpus))
    if res.returncode != 0:
        raise RuntimeError("script_load exited %d: %s" % (res.returncode, res.stderr[-2000:]))
    out = json.loads(res.stdout.strip().splitlines()[-1])
    if out["bad"]:
        raise RuntimeError("%s: %d replies were not what the case expects" % (case, out["bad"]))
    if not out["calls"]:
        raise RuntimeError("script_load did no work")
    return out


ARG = re.compile(r'"((?:[^"\\]|\\.)*)"')
MONITOR_LINE = re.compile(r'^[\d.]+ \[\d+ ([^\]]+)\] (.*)$')


def unescape(text):
    def one(m):
        c = m.group(1)
        if c[0] == "x" and len(c) == 3:
            return chr(int(c[1:], 16))
        return {"n": "\n", "r": "\r", "t": "\t"}.get(c, c)
    return re.sub(r"\\(x[0-9a-fA-F]{2}|.)", one, text)


def check_calls(load, port, case, shas, cpus):
    """4 connections for half a second under MONITOR -> what was seen. Raises
    unless the calls are the case's, as the docstring says."""
    sock = socket.create_connection(("127.0.0.1", port))
    sock.sendall(b"MONITOR\r\n")
    chunks, stop = [], threading.Event()

    def read():
        sock.settimeout(0.2)
        while not stop.is_set():
            try:
                data = sock.recv(1 << 16)
            except socket.timeout:
                continue
            if not data:
                return
            chunks.append(data)

    t = threading.Thread(target=read)
    t.start()
    time.sleep(0.3)
    run_load(load, port, 4, 0.1, 0.5, case, cpus)
    time.sleep(0.3)
    stop.set()
    t.join()
    sock.close()
    keys = []
    for raw in b"".join(chunks).decode("utf-8", "replace").split("\r\n"):
        m = MONITOR_LINE.match(raw.strip().lstrip("+"))
        if not m:
            continue
        args = [unescape(a) for a in ARG.findall(m.group(2))]
        if not args or args[0].upper() not in ("EVAL", "EVALSHA"):
            continue
        name = args[0].upper()
        want = {"hot_eval": ("EVAL", CAD), "hot_evalsha": ("EVALSHA", shas["cad"])}.get(
            case, ("EVALSHA", shas["incr"]))
        if len(args) != 5 or (name, args[1]) != want or args[2] != "1":
            raise RuntimeError("%s: a call not as the case sends it: %r" % (case, args[:4]))
        keys.append(args[3])
    if len(keys) < 100:
        raise RuntimeError("%s: MONITOR saw %d calls" % (case, len(keys)))
    distinct = len(set(keys)) / len(keys)
    few = len(set(keys)) < min(1000, len(keys) // 2)
    if case in HOT and set(keys) != {"lock:hot"}:
        raise RuntimeError("%s: calls on keys other than lock:hot: %r" % (case, sorted(set(keys))[:3]))
    if case == "keys" and (few or any("{" in k for k in keys)):
        raise RuntimeError("keys: %.2f distinct, or a key with a hash tag" % distinct)
    if case == "tags" and (few or not all(k.startswith("{cnt:") and k.endswith("}") for k in keys)):
        raise RuntimeError("tags: %.2f distinct, or a key not of the form {cnt:<n>}" % distinct)
    return {"calls": len(keys), "distinct": round(distinct, 3)}


def script_counts(c):
    stats = c.info("stats")
    return {k: v for k, v in stats.items() if k.startswith("scripts_")}


@S.run
def run(ctx):
    if not hasattr(os, "sched_getaffinity"):
        raise RuntimeError("Linux only: the suite pins CPUs")
    server_cpus, client_cpus = cpu_split()
    ctx.raw["server_cpus"], ctx.raw["client_cpus"] = sorted(server_cpus), sorted(client_cpus)
    load = load_bin()
    threads = ctx.config.threads
    args = ["--io-threads", str(threads)] if ctx.kind == "redis" else []
    with Nodes(ctx) as ns:
        node = ns.start(args=args)
        pin(node.pid, server_cpus)
        c = node.client()
        shas = {"cad": c.script_load(CAD), "incr": c.script_load(INCR)}
        c.set("lock:hot", "held-by-another-client")
        ctx.raw["monitor"] = {case: check_calls(load, node.port, case, shas, client_cpus) for case in CASES}
        rows = {case: [] for case in CASES}
        for _ in range(ROUNDS):
            for case in CASES:
                pin(node.pid, server_cpus)  # threads started since
                before = script_counts(c) if ctx.kind == "kividb" else {}
                s0, t0 = cpu_seconds(node.pid), time.perf_counter()
                r = run_load(load, node.port, CONNS, WARMUP, SECONDS, case, client_cpus)
                r["server_cpus"] = (cpu_seconds(node.pid) - s0) / (time.perf_counter() - t0)
                if ctx.kind == "kividb":
                    after = script_counts(c)
                    moved = {k: after.get(k, 0) - before.get(k, 0) for k in after}
                    ran = sum(v for k, v in moved.items()
                              if k.startswith("scripts_run_") and k != "scripts_run_by_turn_holder")
                    r["beside_pct"] = 100.0 * moved.get("scripts_run_beside_others", 0) / max(1, ran)
                    r["by_holder_pct"] = 100.0 * moved.get("scripts_run_by_turn_holder", 0) / max(1, ran)
                    r["script_counts"] = moved
                rows[case].append(r)
        ctx.raw["rows"] = rows
    case_gates = gates(ctx.config.name)
    for case in CASES:
        got = rows[case]
        for metric, key, unit, better in (("ops", "ops", "calls/s", "higher"),
                                          ("p50_us", "p50", "us", "lower"),
                                          ("p99_us", "p99", "us", "lower")):
            values = [r[key] for r in got]
            name = "%s_%s" % (case, metric)
            ctx.emit(name, median(values), unit, better, gate=case_gates.get(name, info()), samples=values)
    if ctx.engine == "candidate":
        hot = [r for case in HOT for r in rows[case]]
        beside = median([r["beside_pct"] for r in hot])
        by_holder = median([r["by_holder_pct"] for r in hot])
        ctx.raw["hot_beside_others_pct"] = beside
        ctx.raw["hot_by_holder_pct"] = by_holder
        if beside < 90:
            raise RuntimeError("only %.1f %% of the hot calls ran beside others" % beside)


if __name__ == "__main__":
    sys.exit(S.main())
