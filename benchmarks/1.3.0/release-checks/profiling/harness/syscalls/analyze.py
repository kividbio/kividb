"""analyze.py DIR: medians and ranges per build and load from DIR/rows.csv and the stat2 files."""
import csv, os, re, statistics, sys

d = sys.argv[1]
rows = list(csv.DictReader(open(os.path.join(d, 'rows.csv'))))
BUILDS = ['1.2.2', '957b0f11', 'cb78c223']
LOADS = ['c512p1', 'c64p1', 'c1p1', 'c128p16']


def stat2(b, r, l):
    p = os.path.join(d, b, 'r' + r, l + '.stat2')
    out = {}
    if not os.path.exists(p):
        return out
    for line in open(p):
        m = re.match(r'\s*([\d,]+)\s+(\S+)', line)
        if m:
            out[m.group(2).replace('syscalls:sys_enter_', '')] = int(m.group(1).replace(',', ''))
    return out


def fmt(vals, f='%.3f'):
    vals = sorted(vals)
    return (f % statistics.median(vals)) + ' (' + (f % vals[0]) + '-' + (f % vals[-1]) + ')'


cols = [('ops/s (window)', 'ops_window', '%.0f'), ('ops/s (memtier)', 'ops_memtier', '%.0f'),
        ('CPU us/req', 'us_per_op', '%.2f'), ('syscalls/req', 'syscalls_per_op', '%.3f'),
        ('ctx sw/req', 'ctxsw_per_op', '%.4f'), ('voluntary/req', 'vol_per_op', '%.4f'),
        ('involuntary/req', 'invol_per_op', '%.4f'), ('client busy %', 'client_busy', '%.1f')]
out = []
for l in LOADS:
    out.append('\n### ' + l + '\n')
    out.append('| build | n | ' + ' | '.join(c[0] for c in cols) +
               ' | io_uring_enter/req (w2) | epoll_pwait/req (w2) | futex/req (w2) | other/req (w2) | turns per req (w2) |')
    out.append('|---|---|' + '---|' * (len(cols) + 5))
    for b in BUILDS:
        rs = [r for r in rows if r['build'] == b and r['load'] == l]
        if not rs:
            continue
        cells = [fmt([float(r[k]) for r in rs], f) for _, k, f in cols]
        ue, ep, fx, ot, turns = [], [], [], [], []
        for r in rs:
            s = stat2(b, r['round'], l)
            if not s:
                continue
            # ops in window 2: io_uring_enter count / io_uring_enter per op recorded in rows
            uepo = float(r['uring_enter_per_op'])
            if uepo <= 0:
                continue
            n2 = s.get('io_uring_enter', 0) / uepo
            ue.append(s.get('io_uring_enter', 0) / n2)
            ep.append(s.get('epoll_pwait', 0) / n2)
            fx.append(s.get('futex', 0) / n2)
            known = sum(v for k, v in s.items() if k != 'raw_syscalls:sys_enter' and k in (
                'io_uring_enter', 'epoll_pwait', 'futex'))
            ot.append((s.get('raw_syscalls:sys_enter', 0) - known) / n2)
            turns.append(s.get('epoll_pwait', 0) / n2)
        extra = [fmt(x, '%.4f') if x else '' for x in (ue, ep, fx, ot, turns)]
        out.append('| ' + b + ' | ' + str(len(rs)) + ' | ' + ' | '.join(cells + extra) + ' |')
print('\n'.join(out))
