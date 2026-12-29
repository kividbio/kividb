#!/usr/bin/env python3
"""offpoll.py <events-file> <out.csv> host:port...
Polls INFO replication of every node as fast as the connection allows (no sleep). Samples before the kill are kept
in a 3 s ring buffer; when a line containing 'kill -9' appears in the events file the buffer is written and every
sample is written until 12 s after that line. Columns: wall time, node, role, master_repl_offset, slave_repl_offset, error."""
import sys, time, collections, redis
evf, out = sys.argv[1], sys.argv[2]
nodes = sys.argv[3:]
cs = {}
for n in nodes:
    h, p = n.rsplit(":", 1)
    cs[n] = redis.Redis(host=h, port=int(p), socket_timeout=0.3, socket_connect_timeout=0.3)
fh = open(out, "w")
fh.write("ts,node,role,master_repl_offset,slave_repl_offset,error\n")
buf = collections.deque()
killt = None
last_scan = 0.0
def sample(n):
    t = time.time()
    try:
        i = cs[n].info("replication")
        return t, "%.6f,%s,%s,%s,%s,\n" % (t, n, i.get("role"), i.get("master_repl_offset"), i.get("slave_repl_offset", ""))
    except Exception as e:
        time.sleep(0.002)
        return t, "%.6f,%s,,,,%s\n" % (t, n, type(e).__name__)
while True:
    now = time.time()
    if killt is None and now - last_scan > 0.1:
        last_scan = now
        try:
            for line in open(evf):
                if "kill -9" in line:
                    killt = float(line.split()[0]); break
        except Exception:
            pass
        if killt is not None:
            for _, l in buf: fh.write(l)
            buf.clear()
    if killt is not None and now > killt + 12:
        break
    for n in nodes:
        t, l = sample(n)
        if killt is None:
            buf.append((t, l))
            while buf and buf[0][0] < t - 3.0: buf.popleft()
        else:
            fh.write(l)
fh.close()
