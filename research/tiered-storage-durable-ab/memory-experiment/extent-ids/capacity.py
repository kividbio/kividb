"""Capacity of a 4-byte extent id, computed from the parameters below. Nothing here is measured.

Usage: python3 -I capacity.py
"""
IDS = 2**32 - 1          # id 0 is kept for "no extent"
RECORD_OVERHEAD = 32     # bytes per record on disk: the design's 1,056 B per 1 KiB value
COMPACTION_TARGET = 2    # disk use at most 2x live bytes (tier-compaction-target default)
KEY_BYTES = (52, 60)     # memory per cold 16-byte key, compact form: measured range, 1M-60M keys
SIZES = [(100, "100 B"), (512, "512 B"), (1024, "1 KiB"), (4096, "4 KiB"), (16384, "16 KiB"), (65536, "64 KiB"), (2**20, "1 MiB")]
BUDGETS = [(8, "8 GiB"), (32, "32 GiB"), (64, "64 GiB"), (256, "256 GiB")]


def size(n):
    for unit, step in (("EiB", 2**60), ("PiB", 2**50), ("TiB", 2**40), ("GiB", 2**30), ("MiB", 2**20)):
        if n >= step:
            return f"{n / step:,.1f} {unit}"
    return f"{n:,.0f} B"


print(f"Usable ids: {IDS:,}. Extent table at that count: {size(IDS * 8)} (8 B slots).")
lo, hi = (IDS * k for k in KEY_BYTES)
print(f"Memory for that many cold 16-byte keys: {size(lo)} to {size(hi)}.\n")
print("| Value | Live payload at the id limit | Live bytes on disk | Disk at the compaction target |")
print("|---|---|---|---|")
for v, name in SIZES:
    print(f"| {name} | {size(IDS * v)} | {size(IDS * (v + RECORD_OVERHEAD))} | {size(IDS * (v + RECORD_OVERHEAD) * COMPACTION_TARGET)} |")
print("\n| Memory for keys | Cold 16-byte keys | " + " | ".join(f"{name} values" for _, name in SIZES[:5]) + " |")
print("|---|---|" + "---|" * 5)
for gib, name in BUDGETS:
    keys = [min(IDS, gib * 2**30 // k) for k in reversed(KEY_BYTES)]
    bound = " (id limit)" if keys[1] == IDS else ""
    cells = [f"{size(keys[0] * v)}-{size(keys[1] * v)}" for v, _ in SIZES[:5]]
    print(f"| {name} | {keys[0] / 1e6:,.0f}M-{keys[1] / 1e6:,.0f}M{bound} | " + " | ".join(cells) + " |")
