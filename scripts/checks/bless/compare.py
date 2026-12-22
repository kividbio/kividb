#!/usr/bin/env python3
"""compare.py <redis-port> <kividb-port>: one sequence of BLESS commands, and the
commands that carry, keep or drop the mark, sent to Redis 8.12 and to KiviDB, replies
compared. BLESS SCAN's order is each server's own, so a whole scan is compared as the
set of keys it gives. Keyspace events are compared in order. Prints every difference
and a summary line."""
import socket, sys, time

class C:
    def __init__(self, port):
        self.s = socket.create_connection(("127.0.0.1", port))
        self.f = self.s.makefile("rb")
    def send(self, *args):
        args = [a if isinstance(a, bytes) else str(a).encode() for a in args]
        out = b"*%d\r\n" % len(args) + b"".join(b"$%d\r\n%s\r\n" % (len(a), a) for a in args)
        self.s.sendall(out)
    def cmd(self, *args):
        self.send(*args)
        return self.read()
    def read(self):
        line = self.f.readline()
        t, rest = line[:1], line[1:-2]
        if t == b"+": return rest.decode()
        if t == b"-": return ("ERR", rest.decode())
        if t == b":": return int(rest)
        if t == b"_": return None
        if t == b"$":
            n = int(rest)
            return None if n < 0 else self.f.read(n + 2)[:-2]
        if t in (b"*", b"~", b">", b"%"):
            n = int(rest) * (2 if t == b"%" else 1)
            return None if n < 0 else [self.read() for _ in range(n)]
        raise RuntimeError(line)

RP, KP = int(sys.argv[1]), int(sys.argv[2])
r, k = C(RP), C(KP)
diffs, total = [], 0

def both(*args, kind="exact"):
    global total
    total += 1
    a, b = r.cmd(*args), k.cmd(*args)
    if kind == "exact":
        ok = a == b
    elif kind == "error":  # both an error
        ok = isinstance(a, tuple) and isinstance(b, tuple)
    if not ok:
        diffs.append((args, a, b))
    return a, b

def scan_all(c, count):
    cursor, seen = b"0", []
    for _ in range(100000):
        reply = c.cmd("BLESS", "SCAN", cursor, "NO-EVICT", "COUNT", count)
        if isinstance(reply, tuple):
            return reply
        cursor, keys = reply
        seen += keys
        if cursor == b"0":
            return sorted(seen)
    return "endless"

def scans(label):
    global total
    for count in (1, 5, 1000):
        total += 1
        a, b = scan_all(r, count), scan_all(k, count)
        if a != b:
            diffs.append((("BLESS SCAN all", label, "COUNT", count), a, b))

def flags(*keys):
    for key in keys:
        both("BLESS", "GET", key)

both("FLUSHALL")
both("CONFIG", "SET", "notify-keyspace-events", "KEg$")

# 1. Replies and errors.
both("BLESS", kind="error")
both("BLESS", "SET", kind="error")
both("BLESS", "SET", "nokey", "NO-EVICT")
both("BLESS", "GET", "nokey")
both("BLESS", "CLEAR", "nokey", "NO-EVICT")
both("SET", "a", "1")
both("BLESS", "GET", "a")
both("BLESS", "SET", "a", "NO-EVICT")
both("BLESS", "SET", "a", "NO-EVICT")
both("BLESS", "set", "a", "no-evict")
both("BLESS", "SET", "a", "FOO")
both("BLESS", "SET", "nokey", "FOO")
both("BLESS", "SET", "a", "NO-EVICT", "x")
both("BLESS", "SET", "a")
both("BLESS", "GET", "a", "b")
both("BLESS", "GET")
both("BLESS", "FOO")
both("BLESS", "HELP")
both("BLESS", "CLEAR", "a", "FOO")
both("BLESS", "CLEAR", "a", "NO-EVICT")
both("BLESS", "CLEAR", "a", "NO-EVICT")
both("BLESS", "SET", "a", "NO-EVICT")
for count in (0, -1, "x", "1.5", "9223372036854775808"):
    both("BLESS", "SCAN", 0, "NO-EVICT", "COUNT", count)
for args in (("COUNT",), ("MATCH", "*"), ("COUNT", 1, "x"), ("TYPE", "string")):
    both("BLESS", "SCAN", 0, "NO-EVICT", *args)
both("BLESS", "SCAN", 0, "FOO")
both("BLESS", "SCAN", 0)
both("BLESS", "SCAN")
for cursor in ("abc", "-1", "1.5"):
    both("BLESS", "SCAN", cursor, "NO-EVICT")
both("BLESS", "SCAN", 0, "no-evict", "count", 10)

# 2. Each type; the whole scan.
both("RPUSH", "l", "a", "b")
both("HSET", "h", "f", "v")
both("SADD", "s", "m")
both("ZADD", "z", 1, "m")
both("XADD", "x", "1-1", "f", "v")
both("PFADD", "hll", "a")
for key in ("l", "h", "s", "z", "x", "hll"):
    both("BLESS", "SET", key, "NO-EVICT")
    both("TYPE", key)
for i in range(300):
    both("SET", "k%d" % i, i)
    if i % 4 == 0:
        both("BLESS", "SET", "k%d" % i, "NO-EVICT")
scans("types and k*")

# 3. Writes keep the mark.
for args in (("SET", "a", "new"), ("APPEND", "a", "x"), ("SETEX", "a", 100, "z"),
             ("PERSIST", "a"), ("EXPIRE", "a", 100), ("GETSET", "a", "w"),
             ("MSET", "a", 1), ("INCR", "a"), ("SET", "a", "q", "NX"),
             ("SET", "a", "str", "KEEPTTL"), ("SET", "l", "now a string"),
             ("SUNIONSTORE", "h", "s", "s")):
    both(*args)
    flags("a", "l", "h")

# 4. RENAME, RENAMENX, COPY, MOVE, SWAPDB.
both("SET", "r1", "v"); both("BLESS", "SET", "r1", "NO-EVICT")
both("RENAME", "r1", "r2"); flags("r1", "r2")
both("SET", "plain", "v"); both("RENAME", "plain", "r2"); flags("r2")
both("SET", "r3", "v"); both("BLESS", "SET", "r3", "NO-EVICT")
both("RENAMENX", "r3", "r4"); flags("r4")
both("SET", "c1", "v"); both("BLESS", "SET", "c1", "NO-EVICT")
both("COPY", "c1", "c2"); flags("c1", "c2")
both("SET", "c3", "plain"); both("COPY", "c3", "c2", "REPLACE"); flags("c2")
both("COPY", "c1", "c3", "REPLACE"); flags("c3")
both("COPY", "c1", "c1db", "DB", 2)
both("SET", "m", "v"); both("BLESS", "SET", "m", "NO-EVICT")
both("MOVE", "m", 3)
both("SELECT", 3); flags("m"); scans("db 3")
both("SELECT", 2); flags("c1db")
both("SWAPDB", 2, 3)
flags("m", "c1db"); scans("db 2 swapped")
both("SELECT", 0)

# 5. DUMP and RESTORE: within each server.
both("SET", "d1", "v"); both("BLESS", "SET", "d1", "NO-EVICT")
for c in (r, k):
    payload = c.cmd("DUMP", "d1")
    c.cmd("RESTORE", "d2", 0, payload)
    c.cmd("RESTORE", "d1", 0, payload, "REPLACE")
flags("d1", "d2")

# 6. Gone, and made again.
for key, gone in (("g1", ("DEL", "g1")), ("g2", ("UNLINK", "g2")), ("g3", ("GETDEL", "g3"))):
    both("SET", key, "v"); both("BLESS", "SET", key, "NO-EVICT")
    both(*gone); flags(key)
    both("SET", key, "again"); flags(key)
both("RPUSH", "g4", "only"); both("BLESS", "SET", "g4", "NO-EVICT")
both("LPOP", "g4"); flags("g4")
both("SET", "g5", "v"); both("BLESS", "SET", "g5", "NO-EVICT")
both("PEXPIRE", "g5", 1)
time.sleep(0.05)
flags("g5")
both("BLESS", "SET", "g5", "NO-EVICT")
scans("after deletes")

# 7. In a transaction.
both("MULTI"); both("SET", "t", "v"); both("BLESS", "SET", "t", "NO-EVICT")
both("BLESS", "GET", "t"); both("BLESS", "SET", "t", "FOO"); both("EXEC")

# 8. Keyspace events: a subscriber on each, the same steps, events in order.
subs = []
for port in (RP, KP):
    s = C(port)
    s.cmd("PSUBSCRIBE", "__key*__:*")
    subs.append(s)
both("SET", "e", "v")
both("BLESS", "SET", "e", "NO-EVICT")
both("BLESS", "SET", "e", "NO-EVICT")
both("BLESS", "CLEAR", "e", "NO-EVICT")
both("BLESS", "CLEAR", "e", "NO-EVICT")
both("SET", "end-of-events", "v")
seen = []
for s in subs:
    events = []
    for _ in range(50):
        msg = s.read()
        events.append((msg[2].decode(), msg[3].decode()))
        if msg[3] == b"end-of-events" and msg[2].startswith(b"__keyevent"):
            break
    seen.append(events)
total += 1
if seen[0] != seen[1]:
    diffs.append((("keyspace events",), seen[0], seen[1]))

# 9. INFO and the command's description.
def info_field(c, field):
    text = c.cmd("INFO", "stats").decode()
    return [l for l in text.split("\r\n") if l.startswith(field + ":")]
total += 1
a, b = info_field(r, "blessed_keys"), info_field(k, "blessed_keys")
if a != b:
    diffs.append((("INFO blessed_keys",), a, b))
both("COMMAND", "GETKEYS", "BLESS", "CLEAR", "a", "NO-EVICT")
both("COMMAND", "GETKEYS", "BLESS", "GET", "a")
both("COMMAND", "GETKEYS", "BLESS", "SCAN", "0", "NO-EVICT", kind="error")
for cat in ("dangerous", "write", "keyspace", "fast", "slow", "read"):
    total += 1
    a = sorted(x for x in r.cmd("ACL", "CAT", cat) if x.lower().startswith(b"bless"))
    b = sorted(x for x in k.cmd("ACL", "CAT", cat) if x.lower().startswith(b"bless"))
    if a != b:
        diffs.append((("ACL CAT", cat, "bless*"), a, b))

for args, a, b in diffs:
    print("DIFF", [x if isinstance(x, (int, float)) else (x.decode("latin1") if isinstance(x, bytes) else x) for x in args][:10])
    print("   redis :", repr(a)[:400])
    print("   kividb:", repr(b)[:400])
print(f"COMPARED {total} commands, {len(diffs)} reply differences")
