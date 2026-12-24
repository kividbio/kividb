"""Crash and fault tests of the bench's B contracts on the fault-injecting NBD device (research only).

Every acknowledged batch is logged, with a 64-bit hash of its bytes, before its acknowledgement
goes out. After a simulated power loss (the device keeps only what a FLUSH or FUA made durable),
every logged batch in a segment the run hadn't reclaimed must read back with the same hash. The
negative controls stop themselves right after their first wrong acknowledgement (--fault-stop), so
the power cut lands where the fault matters; they must fail the check.

Run inside a privileged container with faultnbd.py serving NBD_DEV.
Usage: python3 -I crash.py FSTYPE NBD_DEV CONTROL_SOCKET BENCH OUT_DIR REPEATS
"""
import json
import os
import random
import signal
import socket
import subprocess
import sys
import time

FS, DEV, CTL, BENCH, OUT, REPEATS = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5], int(sys.argv[6])
MNT, VMNT, IMG = "/mnt/t", "/mnt/v", "/tmp/power-loss.img"
rng = random.Random(f"{FS}-crash")

# name, contract, prealloc, fault, expected outcome after a power loss
CASES = [
    ("bgroup", "bgroup", "yes", "none", "intact"),
    ("bgroup-recycle", "bgroup", "recycle", "none", "intact"),
    ("bpipe", "bpipe", "yes", "none", "intact"),
    ("bpipe-recycle", "bpipe", "recycle", "none", "intact"),
    ("bgroup-extend", "bgroup", "no", "none", "intact"),
    ("bpipe-extend", "bpipe", "no", "none", "intact"),
    ("bpipe-grow", "bpipe", "grow", "none", "intact"),
    ("bgroup-acknosync", "bgroup", "yes", "acknosync", "loses"),
    ("bpipe-acknosync", "bpipe", "yes", "acknosync", "loses"),
    ("bpipe-ackearly", "bpipe", "yes", "ackearly", "loses"),
    ("bpipe-skipfile", "bpipe", "yes", "skipfile", "loses"),
    ("bgroup-nosync", "bgroup", "yes", "nosync", "loses"),
    ("bpipe-nosync", "bpipe", "yes", "nosync", "loses"),
    # Reused files hold the previous life's records: a lost batch reads back as stale bytes.
    ("bpipe-nosync-recycle", "bpipe", "recycle", "nosync", "loses"),
    ("bgroup-acknosync-recycle", "bgroup", "recycle", "acknosync", "loses"),
]
# name, contract, prealloc, fault, device fault armed mid-run, expected outcome
FAULTS = [
    ("bpipe-flushfail", "bpipe", "recycle", "none", {"cmd": "fail_flush", "count": 1, "lose": False}, "intact"),
    ("bpipe-flushfail-lose", "bpipe", "recycle", "none", {"cmd": "fail_flush", "count": 1, "lose": True}, "intact"),
    ("bgroup-flushfail-lose", "bgroup", "recycle", "none", {"cmd": "fail_flush", "count": 1, "lose": True}, "intact"),
    # The failing flush is held open; batches written meanwhile sit in the cache it drops.
    ("bpipe-retrysync-lose", "bpipe", "recycle", "retrysync", {"cmd": "fail_flush", "count": 1, "lose": True, "delay": 0.3}, "loses"),
    ("bpipe-writefail", "bpipe", "recycle", "none", {"cmd": "fail_write", "start": 0, "end": 1 << 40, "count": 1}, "intact"),
]
# Its loss depends on timing: on XFS the sync's own flush often covers it.
EXTRA_REPEATS = {"bpipe-ackearly": 4}
ONLY = os.environ.get("CASES")
if ONLY:
    CASES = [c for c in CASES if c[0] in ONLY.split(",")]
    FAULTS = [c for c in FAULTS if c[0] in ONLY.split(",")]


def ctl(**req):
    s = socket.socket(socket.AF_UNIX)
    s.connect(CTL)
    s.sendall(json.dumps(req).encode() + b"\n")
    out = b""
    while not out.endswith(b"\n"):
        out += s.recv(65536)
    s.close()
    return json.loads(out)


def sh(cmd):
    return subprocess.run(cmd, shell=True, capture_output=True, text=True)


def fresh_fs():
    sh(f"umount {MNT} 2>/dev/null")
    ctl(cmd="disarm")
    mk = f"mkfs.ext4 -q -F -E lazy_itable_init=0,lazy_journal_init=0 {DEV}" if FS == "ext4" else f"mkfs.xfs -q -f {DEV}"
    assert sh(mk).returncode == 0
    os.makedirs(MNT, exist_ok=True)
    assert sh(f"mount -o noatime {DEV} {MNT}").returncode == 0
    os.makedirs(f"{MNT}/run")
    open(f"{MNT}/run/.ab-bench-run", "w").close()
    sh("sync")


def start(name, contract, prealloc, fault, acks, root_ms="1000", fault_stop=True, duration="30"):
    label = name if fault == "none" else f"neg-{name}"
    args = [BENCH, "run", "--dir", f"{MNT}/run", "--contract", contract, "--prealloc", prealloc, "--fault", fault,
            "--fault-stop", "yes" if fault != "none" and fault_stop else "no",
            "--value", "1024", "--producers", "8", "--depth", "32", "--group", "16", "--root-ms", root_ms,
            "--warmup", "0.2", "--duration", duration, "--io", "direct", "--segment-mib", "4", "--keep", "2",
            "--max-gib", "1", "--ack-log", acks, "--label", label]
    return subprocess.Popen(args, stdout=open(f"{OUT}/{name}.json", "a"), stderr=open(f"{OUT}/{name}.err", "a"))


def state(p):
    try:
        return open(f"/proc/{p.pid}/stat").read().split(")")[1].split()[0]
    except OSError:
        return "gone"


def wait_stopped_or_exited(p, timeout):
    end = time.time() + timeout
    while time.time() < end:
        if p.poll() is not None or state(p) == "T":
            return
        time.sleep(0.01)


def verify(acks):
    img_dev = sh(f"losetup -f --show {IMG}").stdout.strip()
    os.makedirs(VMNT, exist_ok=True)
    m = sh(f"mount {img_dev} {VMNT}")
    if m.returncode != 0:
        sh(f"losetup -d {img_dev}")
        return {"mount_failed": m.stderr.strip()}
    v = sh(f"{BENCH} verify --dir {VMNT}/run --ack-log {acks}")
    sh(f"umount {VMNT}")
    sh(f"losetup -d {img_dev}")
    try:
        return json.loads(v.stdout)
    except ValueError:
        return {"verify_output": (v.stdout + v.stderr)[:300]}


def stop(p):
    if p.poll() is None:
        p.kill()
    p.wait()
    sh(f"umount {MNT} 2>/dev/null || umount -l {MNT}")


def lines(path):
    return sum(1 for _ in open(path)) if os.path.exists(path) else 0


def last_json(path):
    try:
        return json.loads(open(path).read().strip().splitlines()[-1])
    except (OSError, ValueError, IndexError):
        return {}


def check(r, acks, kind, stopped=True):
    r.update(verify(acks))
    os.remove(IMG)
    if r.get("checked_batches", 0) == 0:
        r["outcome"] = "inconclusive"
    elif r.get("bad_batches") == 0:
        r["outcome"] = "intact"
    else:
        r["outcome"] = "lost acked data"
    want = {"intact": "intact", "loses": "lost acked data"}[r["expect"]]
    r["as_expected"] = r["outcome"] == want and stopped
    results[kind].append(r)
    print(json.dumps(r), flush=True)


results = {"fs": FS, "kernel": os.uname().release, "crash": [], "faults": []}
for name, contract, prealloc, fault, expect in CASES:
    for rep in range(REPEATS * EXTRA_REPEATS.get(name, 1)):
        fresh_fs()
        acks = f"{OUT}/{name}-{rep}.acks"
        p = start(name, contract, prealloc, fault, acks)
        if fault == "none":
            wait = rng.uniform(1.0, 3.0)
            time.sleep(wait)
        else:
            t = time.time()
            wait_stopped_or_exited(p, 20)
            wait = time.time() - t
        stopped_by_fault = state(p) == "T"
        if p.poll() is None:
            os.kill(p.pid, signal.SIGSTOP)
        ctl(cmd="power_loss", path=IMG)
        r = {"case": name, "rep": rep, "expect": expect, "cut_after_s": round(wait, 2),
             "stopped_by_fault": stopped_by_fault, "acked_batches_logged": lines(acks)}
        stop(p)
        check(r, acks, "crash")
for name, contract, prealloc, fault, arm, expect in FAULTS:
    fresh_fs()
    acks = f"{OUT}/{name}.acks"
    # No checkpoint in the window: the armed fault lands on a segment write or sync.
    p = start(name, contract, prealloc, fault, acks, root_ms="60000")
    time.sleep(1.0)
    ctl(**arm)
    wait_stopped_or_exited(p, 40)
    if p.poll() is None:
        os.kill(p.pid, signal.SIGSTOP)
    ctl(cmd="power_loss", path=IMG)
    r = {"case": name, "expect": expect, "exit": p.poll(), "acked_batches_logged": lines(acks)}
    stop(p)
    r["failure"] = last_json(f"{OUT}/{name}.json").get("failure")
    cause = {"fail_flush": "sync", "fail_write": "write"}[arm["cmd"]]
    r["stopped_on_failure"] = r["exit"] == 4 and (r["failure"] or "").split(":")[0] == cause
    check(r, acks, "faults", stopped=expect != "intact" or r["stopped_on_failure"])
# The checker's view of the retry mistake: run to the end, read its count.
if not ONLY or "retrysync-checker" in ONLY:
    fresh_fs()
    p = start("bpipe-retrysync-checker", "bpipe", "recycle", "retrysync", f"{OUT}/bpipe-retrysync-checker.acks",
              root_ms="60000", fault_stop=False, duration="4")
    time.sleep(1.0)
    ctl(cmd="fail_flush", count=1, lose=True, delay=0.3)
    p.wait(timeout=60)
    j = last_json(f"{OUT}/bpipe-retrysync-checker.json")
    r = {"case": "bpipe-retrysync-checker", "exit": p.returncode, "acks_before_durable": j.get("acks_before_durable"),
         "acks_checked_batches": j.get("acks_checked_batches"), "flagged": bool(j.get("acks_before_durable"))}
    results["faults"].append(r)
    print(json.dumps(r), flush=True)
    sh(f"umount {MNT} 2>/dev/null || umount -l {MNT}")
json.dump(results, open(f"{OUT}/{FS}-results.json", "w"), indent=1)
