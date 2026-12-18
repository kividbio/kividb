#!/usr/bin/env python3
"""Measure writes across BGREWRITEAOF on disposable Linux servers.

Build with cargo build --release, then run scripts/bench_rewrite_probe.py
with Python 3.9 or later. Each JSON line describes a trial or the median
of the trials for one layout. All latency and phase times are microseconds
unless the field name says otherwise.
"""

import argparse
import json
import math
import os
import socket
import statistics
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
from pathlib import Path
from threading import Event

from bench_aof_vs_kdb_load import Client, vm

BINARY = Path(__file__).resolve().parents[1] / "target" / "release" / "kividb"
BACKGROUND = 131_072  # Above the single-worker threshold even with one collection.
WINDOW = 0.25
FIELDS = ("time_ms", "gate_us", "capture_us", "handoff_us", "workers",
          "worker_median_us", "worker_max_us")


def info(client, section):
    lines = client.cmd("INFO", section).splitlines()
    return dict(line.split(":", 1) for line in lines if ":" in line)


def connect(port, pid):
    client = Client(port)
    try:
        client.sock.settimeout(60)
        # The ephemeral port could have been taken between bind and exec.
        if info(client, "server").get("process_id") != str(pid):
            raise RuntimeError("unexpected server on the probe port")
        return client
    except BaseException:
        client.sock.close()
        raise


@contextmanager
def server(binary, databases=None):
    with tempfile.TemporaryDirectory() as directory:
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        config = Path(directory) / "probe.conf"
        settings = "auto-aof-rewrite-percentage 0\n"
        if databases is not None:
            settings += f"databases {databases}\n"
        config.write_text(settings)
        proc = subprocess.Popen(
            [binary, "--configfile", str(config), "--aof", "--update-check", "no",
             "--bind", "127.0.0.1", "--port", str(port)],
            cwd=directory, stdout=subprocess.DEVNULL,
        )
        try:
            deadline = time.monotonic() + 30
            while proc.poll() is None and time.monotonic() < deadline:
                try:
                    control = connect(port, proc.pid)
                    break
                except ConnectionRefusedError:
                    time.sleep(0.02)
            else:
                raise RuntimeError("server failed to start")
            with closing(control.sock):
                probe = connect(port, proc.pid)
                with closing(probe.sock):
                    yield control, probe, proc.pid
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


def chunk_key(chunk, bucket):
    """Two CPUs give 16 shards. Mirror store::shard_index_of_bytes."""
    for suffix in range(256):
        key = f"s{chunk}-c{bucket}-{suffix}"
        h = 0xcbf29ce484222325
        for byte in key.encode():
            h = ((h ^ byte) * 0x100000001b3) & 0xffffffffffffffff
        if (h & 15) // 8 == chunk:
            return key
    raise RuntimeError("could not place the collection")


def load(client, kind, members, buckets):
    for first in range(0, BACKGROUND, 512):
        pairs = [s for i in range(first, first + 512) for s in (f"k{i}", "v")]
        if client.cmd("MSET", *pairs) != "OK":
            raise RuntimeError("failed loading background keys")
    if buckets == "skew":
        # Four large keys on one shard worker. The other has the same
        # member count in 32 keys below the split threshold.
        collections(client, kind, members, 4, 0)
        collections(client, kind, members, 32, 1)
    elif buckets in ("first", "second"):
        # All ordinary collections start on one worker. Only the
        # background strings span both halves of the shard array.
        collections(client, kind, members, 32, int(buckets == "second"))
    else:
        collections(client, kind, members, buckets)


def collections(client, kind, members, buckets, chunk=None):
    command = {"hash": "HSET", "zset": "ZADD", "list": "RPUSH"}[kind]
    for bucket in range(buckets):
        key = f"c{bucket}" if chunk is None else chunk_key(chunk, bucket)
        start, end = (members * i // buckets for i in (bucket, bucket + 1))
        for first in range(start, end, 512):
            if kind == "list":
                stop = min(first + 512, end)
                items = [f"{i:064x}" for i in range(first, stop)]
                if int(client.cmd(command, key, *items)) != stop - start:
                    raise RuntimeError("incomplete RPUSH")
                continue
            args = []
            for i in range(first, min(first + 512, end)):
                name = f"m{i:016x}"
                args.extend((name, "v" * 64) if kind == "hash" else (str(i // 8), name))
            if int(client.cmd(command, key, *args)) != len(args) // 2:
                raise RuntimeError(f"incomplete {command}")


def measure(probe, ready, stop):
    samples = []
    try:
        while not stop.is_set():
            start = time.perf_counter_ns()
            reply = probe.cmd("INCR", "probe")
            end = time.perf_counter_ns()
            if int(reply) != len(samples) + 1:
                raise RuntimeError("unexpected INCR result")
            samples.append((start, end))
            ready.set()
        return samples
    finally:
        ready.set()


def observe(control, rewrite):
    start = time.perf_counter_ns()
    if rewrite:
        reply = control.cmd("BGREWRITEAOF")
        if "started" not in reply.lower():
            raise RuntimeError(reply)
    deadline = time.monotonic() + (60 if rewrite else WINDOW)
    while True:
        state = info(control, "persistence")
        if rewrite and state["aof_rewrite_in_progress"] == "0":
            if state["aof_last_bgrewrite_status"] != "ok":
                raise RuntimeError("rewrite failed")
            if int(state["aof_last_rewrite_time_ms"]) >= 0:
                break
        if time.monotonic() >= deadline:
            if rewrite:
                raise TimeoutError("rewrite did not finish")
            if state["aof_last_rewrite_time_ms"] != "-1":
                raise RuntimeError("unexpected rewrite in control")
            break
        time.sleep(0.002)
    return start, time.perf_counter_ns(), state


def trial(binary, kind, members, buckets, databases=None):
    with server(binary, databases) as (control, probe, pid):
        load(control, kind, members, buckets)
        ready, stop = Event(), Event()
        # INFO can itself block. Keep timing writes on a separate connection
        # without a gap around the request that starts the rewrite.
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(measure, probe, ready, stop)
            try:
                ready.wait()
                if future.done():
                    future.result()
                baseline, before, _ = observe(control, False)
                time.sleep(WINDOW)
                during, after, state = observe(control, True)
                time.sleep(WINDOW)
            finally:
                stop.set()
            samples = future.result()
        peak = vm(pid, "VmHWM")
        if not peak:
            raise RuntimeError("VmHWM unavailable")
        row = {"peak_rss_bytes": peak}
        for field in FIELDS:
            key = "aof_last_rewrite_" + field
            if key not in state or int(state[key]) < 0:
                raise RuntimeError(f"missing measurement for {key}")
            row[field] = int(state[key])

    # Include a request already in flight at the start of the rewrite.
    # Count it exactly once, even when it completes after the last poll.
    phases = {key: [] for key in ("control", "before", "during", "after")}
    for start, end in samples:
        if start < baseline:
            continue
        if start < after and end >= during:
            phase = "during"
        elif start >= after:
            phase = "after"
        else:
            phase = "control" if start < before else "before"
        phases[phase].append((end - start) / 1000)
    for phase, values in phases.items():
        if not values:
            raise RuntimeError(f"no samples for {phase}")
        values.sort()
        row[phase + "_count"] = len(values)
        for label, p in (("p50", 0.50), ("p99", 0.99), ("max", 1)):
            row[f"{phase}_{label}_us"] = values[math.ceil(len(values) * p) - 1]
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--cores", type=int, choices=(2, 3, 4, 8), default=4)
    parser.add_argument("--kind", choices=("hash", "zset", "list"),
                        help="run one collection type (default: hash and zset)")
    layout = parser.add_mutually_exclusive_group()
    layout.add_argument("--skew", action="store_true",
                        help="four large keys opposite 32 smaller keys on two CPUs")
    layout.add_argument("--one-sided", action="store_true",
                        help="32 ordinary keys on one half of the shards, then the other")
    parser.add_argument("--databases", type=int, help="database count (default: server setting)")
    parser.add_argument("--members", type=int, help="members per layout (default: 262144)")
    parser.add_argument("--buckets", type=int, help="keys in the spread layout (default: 256)")
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.databases is not None and args.databases < 1:
        parser.error("--databases must be positive")
    if args.skew or args.one_sided:
        if args.cores != 2:
            parser.error("the selected layout requires --cores 2")
        if args.members is not None or args.buckets is not None:
            parser.error("the selected layout has fixed sizes, omit --members and --buckets")
    if args.members is None:
        args.members = 262_144
    if args.buckets is None:
        args.buckets = 256
    if not 1 < args.buckets <= args.members or args.runs < 1:
        parser.error("require 1 < buckets <= members and at least one run")
    allowed = sorted(os.sched_getaffinity(0))
    if len(allowed) < args.cores:
        parser.error("not enough available CPUs")
    os.sched_setaffinity(0, allowed[:args.cores])
    binary = str(args.binary.resolve(strict=True))
    layouts = (1, args.buckets)
    if args.skew:
        layouts = ("skew",)
    elif args.one_sided:
        layouts = ("first", "second")
    kinds = (args.kind,) if args.kind else ("hash", "zset")
    for kind in kinds:
        for buckets in layouts:
            members = args.members
            if args.skew:
                members = 4 * (65_536 if kind == "hash" else 131_072)
            case = dict(kind=kind, buckets=buckets, members=members, cores=args.cores)
            if args.skew:
                case.update(keys_per_chunk=[4, 32], members_per_chunk=members, members=2 * members)
            if args.one_sided:
                case.update(keys_per_chunk=[32, 0] if buckets == "first" else [0, 32])
            if args.databases is not None:
                case["databases"] = args.databases
            rows = []
            for run in range(1, args.runs + 1):
                row = trial(binary, kind, members, buckets, args.databases)
                if (args.skew or args.one_sided) and row["workers"] != 2:
                    raise RuntimeError("the selected layout requires two capture workers")
                rows.append(row)
                print(json.dumps(dict(case, run=run, **row)), flush=True)
            summary = {k: statistics.median(row[k] for row in rows) for k in rows[0]}
            print(json.dumps(dict(case, run="median", **summary)), flush=True)


if __name__ == "__main__":
    main()
