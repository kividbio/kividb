#!/usr/bin/env python3
"""No write is refused with OOM while there are keys to evict (#520, #824).

Under an `allkeys-*` policy Redis refuses a write only when nothing is left to
evict, and so does the candidate. `benchmarks/1.3.0/eviction-soak/soak.sh` is
the shape of the report on one machine: a master with the AOF on (`everysec`)
and a replica with the AOF, 512 MB of `maxmemory` set at run time once the
dataset is past it, then ten minutes of memtier `SET`/`GET` (1:2) pipelined
and not, `HSET` + `HEXPIRE` traffic and `redis-benchmark` pushes and adds to
lists, sets, hashes and sorted sets, all at once. `errorstat_OOM` and
`oom_refused_queues_behind` are read at the end (the counters are reset just
before the limit is set, so a write refused as it is set counts too).

One configuration a policy, `allkeys-lfu` and `allkeys-lru`, the candidate
only (v1.2.2 and Redis are not run: the claim is the candidate's). `--threads
2`, the count the soak was recorded with on a `Standard_D4s_v5` (half of its
CPUs, the default worker count); the load generators share the VM.

Gates: `oom_other` exactly 0 (the notes' claim: the OOM replies less those
refused while more was on its way to the AOF and the replicas than its cap,
`oom_refused_queues_behind`, which eviction cannot bring down); `evicted` at
least 1 (eviction ran) and `writes` at least 1,000,000 (the load ran). Shown:
`oom` (all OOM replies), `oom_queues_behind` (those counted in
`oom_refused_queues_behind`: the disk or replication behind, not eviction),
`fruitless_logs` (the eviction guard's "did not go down" lines),
`peak_over_held` (the most `used_memory` less what is not counted for eviction
was over the limit for 100 ms or more, in bytes) and the OOM replies a million
writes. Needs memtier_benchmark, redis-cli and redis-benchmark on the PATH; a
run is about 13 minutes a policy.
"""
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, bound, info  # noqa: E402
from nodes import free_port, _port_free  # noqa: E402  (also makes SIGTERM stop what a suite started)

HERE = os.path.dirname(os.path.abspath(__file__))
SOAK = os.path.normpath(os.path.join(HERE, "..", "..", "eviction-soak", "soak.sh"))

S = Suite("61-eviction-soak", [
    Config("allkeys-lfu", threads=2, engines=("candidate",), self_hosted=True),
    Config("allkeys-lru", threads=2, engines=("candidate",), self_hosted=True),
])
DURATION = 600
MAXMEMORY = "512mb"


def tool_path():
    dirs = []
    if os.access("/usr/bin/redis-benchmark", os.X_OK) and os.access("/usr/bin/redis-cli", os.X_OK):
        dirs.append("/usr/bin")
    srv = os.environ.get("REGRESS_REDIS_SERVER", "")
    if srv:
        dirs.append(os.path.dirname(srv))
    return os.pathsep.join(dirs + [os.environ.get("PATH", "")])


@S.run
def run(ctx):
    for t in ("memtier_benchmark", "redis-cli", "redis-benchmark"):
        if not shutil.which(t, path=tool_path()):
            raise RuntimeError("%s is needed on the PATH" % t)
    smoke = float(os.environ.get("SCALE", "1") or 1) != 1
    port = free_port()
    while not _port_free(port + 1):  # the replica takes port + 1
        port = free_port()
    out = tempfile.mkdtemp(prefix="kividb-soak.")
    env = dict(os.environ, PATH=tool_path(), DURATION="20" if smoke else str(DURATION), MAXMEMORY=MAXMEMORY,
               POLICY=ctx.config.name, REPLICA="1", PORT=str(port), THREADS=str(ctx.config.threads),
               OUT=os.path.join(out, "soak"), KIVIDB_NO_UPDATE_CHECK="1")
    p = subprocess.Popen(["bash", SOAK, os.path.abspath(ctx.bin), ctx.config.name], env=env, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True, start_new_session=True, stdin=subprocess.DEVNULL)
    finished = False
    try:
        text, _ = p.communicate(timeout=1700)
        finished = True
    finally:
        try:
            os.killpg(p.pid, signal.SIGKILL)  # memtier, redis-benchmark and servers it left behind
        except OSError:
            pass
        p.wait()
        if not finished:
            shutil.rmtree(out, ignore_errors=True)  # a timeout leaves no soak directory behind
    ctx.raw["soak_output"] = text[-20000:]
    raw = os.path.join(out, "soak")
    for name in ("samples.txt", "peak_over.txt", "peak_over_held.txt", "result.txt"):
        try:
            with open(os.path.join(raw, name)) as f:
                ctx.raw[name] = f.read()[-20000:]
        except OSError:
            pass
    for name in ("master", "replica"):
        try:
            with open(os.path.join(raw, name, "server.log")) as f:
                ctx.raw["%s_log" % name] = f.read()[-8000:]
        except OSError:
            pass
    shutil.rmtree(out, ignore_errors=True)
    if p.returncode != 0:
        raise RuntimeError("soak.sh exited %d: %s" % (p.returncode, text[-1500:]))
    m = None
    for line in text.splitlines():
        if line.startswith(ctx.config.name + " oom="):
            m = line
    if not m:
        raise RuntimeError("soak.sh printed no result line: %s" % text[-1500:])
    kv = dict(re.findall(r"(\w+)=([\d.]+)", m))
    oom = float(kv["oom"])
    queues = float(kv.get("oom_queues_behind", 0))
    ctx.emit("oom_other", max(oom - queues, 0.0), "replies", "lower", gate=bound(max=0))
    ctx.emit("oom", oom, "replies", "lower", gate=info())
    ctx.emit("oom_queues_behind", queues, "replies", "lower", gate=info())
    ctx.emit("evicted", float(kv["evicted"]), "keys", "higher", gate=bound(min=1))
    ctx.emit("writes", float(kv["writes"]), "writes", "higher", gate=bound(min=1_000_000 if not smoke else 1))
    ctx.emit("fruitless_logs", float(kv["fruitless_logs"]), "lines", "lower", gate=info())
    ctx.emit("oom_per_million", float(kv["oom_per_million"]), "replies", "lower", gate=info())
    ctx.emit("peak_over_held", float(kv["peak_over_held"]), "bytes", "lower", gate=info())


if __name__ == "__main__":
    sys.exit(S.main())
