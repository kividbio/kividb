# Suite 46, `near-2k`: 1.3.3 beside 1.3.2

`worst_overhead_pct` of `46-values-near-slab-limits/near-2k` was over its limit
of 3 in two runs of 1.3.3 (3.57 in `release-1.3.3-6231a6f3-b-d8s_v5`, 3.62 in
the run in this directory's parent). Here both builds load the same keys 20
times each, in turn, on that machine (`Standard_D8s_v5`), with the `SET` trials
cut to one of 0.1 s.

| | 1.3.2 | 1.3.3 |
|---|---:|---:|
| mean | 2.93 | 3.01 |
| highest | 3.45 | 3.56 |
| loads over 3 | 11 of 20 | 9 of 20 |

`used_memory` is the same in both, and the resident memory summed over the
sizes is within 0.1 %. One load varies by more than the distance to the limit,
in either build. The suite, unchanged, was run once more after this:
`release-1.3.3-6231a6f3-b3-d8s_v5`, within the limit.

`logs.tar.gz` has the output of each load, `near-2k-ab.py` is suite 46 with
the `SET` trials cut short, `run.sh` runs it and `summarize.py` prints the figures.
