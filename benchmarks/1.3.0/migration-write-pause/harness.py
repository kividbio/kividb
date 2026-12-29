#!/usr/bin/env python3
"""Client write pause of an atomic slot migration (CLUSTER MIGRATION IMPORT).

Two nodes on one host. One slot is loaded with about 1 GB through a hash tag,
then moved from the first node to the second while a client sends SETs to an
unrelated key on the first node and records the slowest one. Printed as one
line of key=value pairs.

  harness.py pause --bin PATH --type hash|set|zset|plist|list|string [--mb 1024]

plist: packed lists (elements of 1000 bytes); list: plain lists (2 KB elements).
  harness.py check --bin PATH --seed N [--keys 3000]
  harness.py storm --bin PATH [--lists 256 --elements 1000 --element 1024 --rate 10000]

`pause` measures. `check` writes to keys inside the migrating slot from several
clients during the move (SET, HSET, DEL, EXPIRE, LPUSH, LPOP), keeps a model of
every acknowledged write, and compares every key on the destination with it.
`storm` moves a slot of large lists while clients LMOVE elements between them
at --rate a second, and checks that the destination holds every element once.
"""
import argparse
import os
import random
import tempfile
import signal
import subprocess
import sys
import threading
import time

import redis

TAG = "{mig}"
FIELD_BYTES = 2048


def slot_of(key):
    # CRC16 (XMODEM) of the hash tag, as Redis Cluster computes it.
    s = key.find("{")
    if s != -1:
        e = key.find("}", s + 1)
        if e > s + 1:
            key = key[s + 1:e]
    crc = 0
    for b in key.encode():
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else crc << 1
            crc &= 0xFFFF
    return crc % 16384


SLOT = slot_of(TAG)


class Node:
    def __init__(self, bin_path, port, base, extra):
        self.port = port
        self.dir = os.path.join(base, str(port))
        os.makedirs(self.dir)
        with open(os.path.join(self.dir, "kividb.conf"), "w") as f:
            f.write('save ""\nappendonly no\n')
        args = [bin_path, "--port", str(port), "--cluster-enabled", "yes",
                "--cluster-config-file", "nodes.conf", "--dir", self.dir,
                "--configfile", "kividb.conf", "--logfile", "node.log"] + extra
        self.proc = subprocess.Popen(args, cwd=self.dir, stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL)
        deadline = time.time() + 30
        while True:
            try:
                self.conn().ping()
                break
            except Exception:
                if time.time() > deadline:
                    raise
                time.sleep(0.1)

    def conn(self, **kw):
        return redis.Redis(port=self.port, socket_timeout=120, **kw)

    def rss_kb(self):
        if self.proc.poll() is not None:
            return 0
        with open(f"/proc/{self.proc.pid}/status") as f:
            for line in f:
                if line.startswith("VmRSS:"):
                    return int(line.split()[1])
        return 0

    def stop(self):
        self.proc.send_signal(signal.SIGKILL)
        self.proc.wait()


def form(bin_path, base, extra):
    # A directory of its own for each run's nodes.
    os.makedirs(base, exist_ok=True)
    base = tempfile.mkdtemp(dir=base)
    a = Node(bin_path, 7101, base, extra)
    b = Node(bin_path, 7102, base, extra)
    a.conn().execute_command("CLUSTER", "ADDSLOTSRANGE", "0", "16383")
    a.conn().execute_command("CLUSTER", "MEET", "127.0.0.1", str(b.port))
    deadline = time.time() + 60
    while time.time() < deadline:
        ok = all(n.conn().execute_command("CLUSTER", "INFO").decode().find("cluster_state:ok") != -1
                 and len(n.conn().execute_command("CLUSTER", "NODES").decode().strip().splitlines()) == 2
                 for n in (a, b))
        if ok:
            return a, b
        time.sleep(0.2)
    raise SystemExit("the cluster did not form")


def load(node, kind, mb):
    r = node.conn()
    blob = os.urandom(FIELD_BYTES // 2).hex().encode()
    total = mb * 1024 * 1024
    members = 100
    pipe = r.pipeline(transaction=False)
    n = 0
    if kind == "string":
        keys = total // FIELD_BYTES
        for i in range(keys):
            pipe.set(f"{TAG}:s:{i}", blob)
            if i % 1000 == 999:
                pipe.execute()
        pipe.execute()
        return keys
    if kind == "plist":
        # A packed list holds elements of up to 1024 bytes.
        blob = os.urandom(500).hex().encode()
        members = 200
    keys = total // (len(blob) * members)
    for i in range(keys):
        key = f"{TAG}:{kind}:{i}"
        if kind == "hash":
            pipe.hset(key, mapping={f"f{j}": blob for j in range(members)})
        elif kind == "set":
            pipe.sadd(key, *[b"%d:" % j + blob for j in range(members)])
        elif kind == "zset":
            pipe.zadd(key, {b"%d:" % j + blob: j for j in range(members)})
        elif kind in ("list", "plist"):
            pipe.rpush(key, *[blob] * members)
        n += 1
        if n % 20 == 0:
            pipe.execute()
    pipe.execute()
    return keys


def as_fields(task):
    # One task of CLUSTER MIGRATION STATUS: a map (RESP3) or a flat list.
    if isinstance(task, dict):
        return {k.decode(): v for k, v in task.items()}
    return {task[i].decode(): task[i + 1] for i in range(0, len(task), 2)}


def migrate(src, dst, slot):
    task = dst.conn().execute_command("CLUSTER", "MIGRATION", "IMPORT", str(slot), str(slot)).decode()
    while True:
        status = dst.conn().execute_command("CLUSTER", "MIGRATION", "STATUS", "ID", task)
        fields = as_fields(status[0])
        state = fields["state"].decode()
        if state == "completed":
            break
        if state not in ("in_progress",):
            raise SystemExit(f"migration ended {state}: {fields.get('last_error')}")
        time.sleep(0.05)
    deadline = time.time() + 60
    while time.time() < deadline:
        on_src = src.conn().execute_command("CLUSTER", "MIGRATION", "STATUS", "ALL")
        for t in on_src:
            f = as_fields(t)
            if f["id"].decode() == task and f["state"].decode() == "completed":
                return f
        time.sleep(0.1)
    raise SystemExit("the source did not record the task")


def unrelated_key():
    # A key on the source in another slot.
    i = 0
    while slot_of(f"other{i}") == SLOT:
        i += 1
    return f"other{i}"


def pause(args):
    base = args.dir
    extra = ["--threads", str(args.threads)] if args.threads else []
    src, dst = form(args.bin, base, extra)
    try:
        t0 = time.time()
        keys = load(src, args.type, args.mb)
        load_s = time.time() - t0
        rss_before = src.rss_kb()
        stop = threading.Event()
        worst = [0.0, 0]
        key = unrelated_key()

        def writer():
            r = src.conn()
            while not stop.is_set():
                t = time.perf_counter()
                r.set(key, "x")
                d = time.perf_counter() - t
                worst[1] += 1
                if d > worst[0]:
                    worst[0] = d

        peak = [rss_before]

        def sampler():
            while not stop.is_set():
                peak[0] = max(peak[0], src.rss_kb())
                time.sleep(0.01)

        threads = [threading.Thread(target=writer), threading.Thread(target=sampler)]
        for t in threads:
            t.start()
        time.sleep(1.0)
        worst[0] = 0.0
        t1 = time.time()
        task = migrate(src, dst, SLOT)
        total_s = time.time() - t1
        time.sleep(0.5)
        stop.set()
        for t in threads:
            t.join()
        encoding = dst.conn().object("encoding", f"{TAG}:{args.type}:0" if args.type != "string" else f"{TAG}:s:0")
        print(" ".join([
            f"type={args.type}", f"keys={keys}", f"mb={args.mb}",
            f"encoding={encoding.decode() if encoding else '-'}",
            f"capture_pause_ms={int(task['capture_pause_ms'])}",
            f"write_pause_ms={int(task['write_pause_ms'])}",
            f"worst_set_ms={worst[0] * 1000:.1f}", f"sets={worst[1]}",
            f"migration_s={total_s:.2f}", f"load_s={load_s:.1f}",
            f"rss_before_mb={rss_before // 1024}", f"rss_peak_mb={peak[0] // 1024}",
        ]), flush=True)
    finally:
        src.stop()
        dst.stop()


def check(args):
    """Writes inside the migrating slot during the move, checked against a model."""
    rng = random.Random(args.seed)
    base = args.dir
    src, dst = form(args.bin, base, ["--threads", "2"])
    try:
        r = src.conn()
        n = args.keys
        blob = lambda: os.urandom(rng.randint(8, 2000)).hex()
        model = {}
        pipe = r.pipeline(transaction=False)
        for i in range(n):
            k = f"{TAG}:k{i}"
            kind = i % 3
            if kind == 0:
                v = blob()
                pipe.set(k, v)
                model[k] = ("string", v)
            elif kind == 1:
                fields = {f"f{j}": blob() for j in range(40)}
                pipe.hset(k, mapping=fields)
                model[k] = ("hash", dict(fields))
            else:
                items = [blob() for _ in range(40)]
                pipe.rpush(k, *items)
                model[k] = ("list", list(items))
            if i % 200 == 199:
                pipe.execute()
        pipe.execute()
        # Each client owns a disjoint set of keys, so its model is exact.
        clients = args.clients
        stop = threading.Event()
        errors = []
        counts = [0] * clients

        def client(c):
            crng = random.Random(args.seed * 1000 + c)
            conns = {src.port: src.conn(), dst.port: dst.conn()}
            port = src.port
            mine = [f"{TAG}:k{i}" for i in range(c, n, clients)] + [f"{TAG}:new{c}:{i}" for i in range(200)]
            while not stop.is_set():
                k = crng.choice(mine)
                op = crng.random()
                kind = model.get(k, (None,))[0]
                try:
                    while True:
                        try:
                            if kind is not None and op > 0.95:
                                # Names two keys: one may be taken already
                                # and the other not yet.
                                to = crng.choice(mine)
                                conns[port].rename(k, to)
                                model[to] = model.pop(k)
                            elif kind is None or (op < 0.15):
                                if op < 0.05 and kind is not None:
                                    conns[port].delete(k)
                                    model.pop(k, None)
                                else:
                                    v = os.urandom(crng.randint(8, 300)).hex()
                                    conns[port].set(k, v)
                                    model[k] = ("string", v)
                            elif kind == "string":
                                if op < 0.6:
                                    v = os.urandom(crng.randint(8, 300)).hex()
                                    conns[port].set(k, v)
                                    model[k] = ("string", v)
                                else:
                                    # A TTL far away: it moves with the key.
                                    conns[port].expire(k, 100000)
                            elif kind == "hash":
                                f = f"f{crng.randint(0, 60)}"
                                v = os.urandom(crng.randint(8, 300)).hex()
                                conns[port].hset(k, f, v)
                                model[k][1][f] = v
                            elif kind == "list":
                                if op < 0.6 or not model[k][1]:
                                    v = os.urandom(crng.randint(8, 300)).hex()
                                    conns[port].lpush(k, v)
                                    model[k][1].insert(0, v)
                                else:
                                    got = conns[port].lpop(k)
                                    exp = model[k][1].pop(0)
                                    if got is None or got.decode() != exp:
                                        errors.append(f"LPOP {k}: {got} expected {exp}")
                                    if not model[k][1]:
                                        model.pop(k, None)
                            counts[c] += 1
                            break
                        except (redis.ResponseError, redis.exceptions.RedisError) as e:
                            # MOVED: the slot is on the destination now.
                            if type(e).__name__ == "MovedError" or str(e).startswith("MOVED"):
                                port = dst.port
                                continue
                            raise
                except Exception as e:  # noqa: BLE001
                    errors.append(f"{k}: {e!r}")
                    return

        threads = [threading.Thread(target=client, args=(c,)) for c in range(clients)]
        for t in threads:
            t.start()
        time.sleep(0.5)
        task = migrate(src, dst, SLOT)
        time.sleep(0.5)
        stop.set()
        for t in threads:
            t.join()
        d = dst.conn()
        mismatches = list(errors)
        for k, (kind, v) in model.items():
            if kind == "string":
                got = d.get(k)
                if got is None or got.decode() != v:
                    mismatches.append(f"{k}: {got!r} != {v!r}")
            elif kind == "hash":
                got = {a.decode(): b.decode() for a, b in d.hgetall(k).items()}
                if got != v:
                    mismatches.append(f"{k}: hash differs ({len(got)} vs {len(v)} fields)")
            elif kind == "list":
                got = [x.decode() for x in d.lrange(k, 0, -1)]
                if got != v:
                    mismatches.append(f"{k}: list differs ({len(got)} vs {len(v)})")
        on_dst = int(d.execute_command("CLUSTER", "COUNTKEYSINSLOT", SLOT))
        if on_dst != len(model):
            mismatches.append(f"the destination has {on_dst} keys, the model {len(model)}")
        print(" ".join([
            f"seed={args.seed}", f"keys={len(model)}", f"writes={sum(counts)}",
            f"capture_pause_ms={int(task['capture_pause_ms'])}",
            f"mismatches={len(mismatches)}",
        ]), flush=True)
        for m in mismatches[:20]:
            print("  " + m, flush=True)
        return 1 if mismatches else 0
    finally:
        src.stop()
        dst.stop()


def storm_client(port_a, port_b, lists, rate, seconds, seed, out):
    """LMOVEs between random lists, `rate` a second, in pipelines of 50."""
    rng = random.Random(seed)
    conns = {port_a: redis.Redis(port=port_a, socket_timeout=120),
             port_b: redis.Redis(port=port_b, socket_timeout=120)}
    port = port_a
    done = 0
    start = time.time()
    while time.time() - start < seconds:
        pipe = conns[port].pipeline(transaction=False)
        for _ in range(50):
            pipe.lmove(f"{TAG}:big:{rng.randrange(lists)}",
                       f"{TAG}:big:{rng.randrange(lists)}", "LEFT", "RIGHT")
        for reply in pipe.execute(raise_on_error=False):
            if isinstance(reply, Exception):
                if type(reply).__name__ == "MovedError" or str(reply).startswith("MOVED"):
                    port = port_b
                    continue
                raise reply
            done += 1
        ahead = done / rate - (time.time() - start)
        if ahead > 0:
            time.sleep(ahead)
    out.put(done)


def storm(args):
    """Large lists in the slot, and clients moving elements between them
    with LMOVE during the move: most writes name a list taken already and
    one not taken yet. Elements are unique, so the destination must hold
    each of them exactly once."""
    import multiprocessing
    base = args.dir
    src, dst = form(args.bin, base, ["--threads", "2"])
    try:
        r = src.conn()
        lists = args.lists
        pipe = r.pipeline(transaction=False)
        pad = "e" * (args.element - 16)
        for i in range(lists):
            pipe.rpush(f"{TAG}:big:{i}", *[f"{i}:{j}:{pad}" for j in range(args.elements)])
            if i % 10 == 9:
                pipe.execute()
        pipe.execute()
        out = multiprocessing.Queue()
        procs = [multiprocessing.Process(
            target=storm_client,
            args=(src.port, dst.port, lists, args.rate / args.clients, args.storm_s,
                  args.seed * 100 + c, out)) for c in range(args.clients)]
        for p in procs:
            p.start()
        time.sleep(1.0)
        t1 = time.time()
        task = migrate(src, dst, SLOT)
        total_s = time.time() - t1
        clients_s = time.time() - (t1 - 1.0)
        under_load = clients_s < args.storm_s
        moves = sum(out.get() for _ in procs)
        for p in procs:
            p.join()
        d = dst.conn()
        seen = {}
        for i in range(lists):
            for x in d.lrange(f"{TAG}:big:{i}", 0, -1):
                seen[x] = seen.get(x, 0) + 1
        expected = lists * args.elements
        twice = sum(1 for v in seen.values() if v > 1)
        mismatches = (expected - len(seen)) + twice
        with open(os.path.join(src.dir, "node.log"), errors="replace") as f:
            line = [l for l in f if "captured in" in l]
        captured = line[-1].split("Cluster: ", 1)[-1].strip() if line else "-"
        print(" ".join([
            f"lists={lists}", f"list_kb={lists and args.elements * args.element // 1024}",
            f"rate={args.rate}", f"moves={moves}",
            f"capture_pause_ms={int(task['capture_pause_ms'])}",
            f"write_pause_ms={int(task['write_pause_ms'])}",
            f"migration_s={total_s:.2f}",
            f"ended_under_load={'yes' if under_load else 'no'}",
            f"mismatches={mismatches}",
        ]), flush=True)
        print("  " + captured, flush=True)
        return 1 if mismatches else 0
    finally:
        src.stop()
        dst.stop()


def main():
    p = argparse.ArgumentParser()
    p.add_argument("mode", choices=["pause", "check", "storm"])
    p.add_argument("--bin", required=True)
    p.add_argument("--type", default="hash", choices=["hash", "set", "zset", "plist", "list", "string"])
    p.add_argument("--mb", type=int, default=1024)
    p.add_argument("--threads", type=int, default=0)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--keys", type=int, default=3000)
    p.add_argument("--clients", type=int, default=4)
    p.add_argument("--dir", default="/tmp/migpause")
    p.add_argument("--lists", type=int, default=256)
    p.add_argument("--elements", type=int, default=1000)
    p.add_argument("--element", type=int, default=1024)
    p.add_argument("--rate", type=int, default=10000)
    p.add_argument("--storm-s", type=int, default=60)
    args = p.parse_args()
    if args.mode == "pause":
        pause(args)
        return 0
    if args.mode == "storm":
        return storm(args)
    return check(args)


if __name__ == "__main__":
    sys.exit(main())
