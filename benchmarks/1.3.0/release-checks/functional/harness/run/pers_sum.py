import re, sys, glob, os
root = sys.argv[1]
print("dir | pass/fail | always16 acked/lost | everysec16 acked/lost | rewrite-always acked/lost | rewrite-everysec acked/lost | bgsave before/missing")
for d in sorted(glob.glob(root + "/*-*")):
    if not os.path.exists(d + "/console.log"): continue
    t = open(d + "/console.log", errors="replace").read()
    p = len(re.findall(r"^PASS", t, re.M)); f = len(re.findall(r"^FAIL", t, re.M))
    def sm(pat):
        a = l = 0
        for m in re.finditer(pat, t):
            a += int(m.group(1)); l += int(m.group(2))
        return "%d / %d" % (a, l)
    al = sm(r"appendfsync always, 16 writers, kill -9 round \d+: (\d+) acked writes, (\d+) lost")
    ev = sm(r"appendfsync everysec, 16 writers, kill -9 round \d+: (\d+) acked writes, (\d+) lost")
    ra = sm(r"\(always\), kill -9[^:]*round \d+: (\d+) acked, (\d+) lost")
    re_ = sm(r"\(everysec\), kill -9[^:]*round \d+: (\d+) acked, (\d+) lost")
    bg = sm(r"BGSAVE under writes: every write acked before BGSAVE present after kill -9: (\d+) acked before BGSAVE, (\d+) missing")
    print(os.path.basename(d), "|", "%d/%d" % (p, f), "|", al, "|", ev, "|", ra, "|", re_, "|", bg)
