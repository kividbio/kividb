"""Patch a source tree so that a build of it reads, from the environment,
what tune.sh varies: the deleted nodes a search walks through
(EXP_HOPS_PER_EF, EXP_HOPS_MIN; EXP_FILTERED_MIN for a filtered search),
whether a filtered walk charges deleted nodes to its budget
(EXP_CHARGE_DELETED=1) and whether the compaction worker looks for graphs
past the threshold (EXP_NO_SWEEP=1 turns that off). For measurement only.

usage: python3 tune_patch.py src/vector/mod.rs
"""
import sys

p = sys.argv[1] if len(sys.argv) > 1 else "src/vector/mod.rs"
s = open(p).read()


def sub(old, new):
    global s
    n = s.count(old)
    if n != 1:
        sys.exit("pattern found %d times: %r" % (n, old[:80]))
    s = s.replace(old, new)


sub(
    """fn deleted_hops(ef: usize) -> usize {
    ef.saturating_mul(DELETED_HOPS_PER_EF).max(DELETED_HOPS_MIN)
}""",
    """fn deleted_hops(ef: usize) -> usize {
    static K: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    let (per, min) = *K.get_or_init(|| {
        let get = |n: &str, d: usize| {
            std::env::var(n)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
        };
        (
            get("EXP_HOPS_PER_EF", DELETED_HOPS_PER_EF),
            get("EXP_HOPS_MIN", DELETED_HOPS_MIN),
        )
    });
    ef.saturating_mul(per).max(min)
}

fn exp_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

fn exp_charge_deleted() -> bool {
    static C: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *C.get_or_init(|| exp_flag("EXP_CHARGE_DELETED"))
}""",
)

sub(
    """fn filtered_deleted_hops(ef: usize) -> usize {
    ef.max(FILTERED_DELETED_HOPS_MIN)
}""",
    """fn filtered_deleted_hops(ef: usize) -> usize {
    let min = std::env::var("EXP_FILTERED_MIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(FILTERED_DELETED_HOPS_MIN);
    ef.max(min)
}""",
)

sub(
    """    let mut spent = 0usize;
    let mut deleted_left = filtered_deleted_hops(ef);""",
    """    let mut spent = 0usize;
    let mut deleted_left = if exp_charge_deleted() {
        usize::MAX
    } else {
        filtered_deleted_hops(ef)
    };""",
)

sub(
    """            let live = slots.is_live(nb as usize);
            if live {
                spent += 1;""",
    """            let live = slots.is_live(nb as usize);
            if live || exp_charge_deleted() {
                spent += 1;""",
)

sub(
    """fn past_threshold(index_store: &IndexStore) -> Vec<CompactionRequest> {
    if indexing_deferred() || index_store.none() {""",
    """fn past_threshold(index_store: &IndexStore) -> Vec<CompactionRequest> {
    if exp_flag("EXP_NO_SWEEP") || indexing_deferred() || index_store.none() {""",
)

open(p, "w").write(s)
print("exp patch applied")
