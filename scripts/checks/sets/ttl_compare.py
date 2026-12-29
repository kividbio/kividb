#!/usr/bin/env python3
"""ttl_compare.py <redis-port> <kividb-port> [<kividb-replica-port>]: set member
TTLs (Redis 8.12) against a Redis 8.12 server and KiviDB.

One sequence of commands is sent to both and the replies compared: every
command and option, the errors, the conditions, SADDEX, the *STORE commands
and SMOVE with TTLs on either side, OBJECT ENCODING after each write, the
keyspace events, and the members both have removed once past their time.
Remaining TTLs are compared to within two seconds; deadlines given as
absolute times exactly.

With a third port, a KiviDB server is made a replica of the Redis server
(full sync: Redis 8.12's set-with-TTL types, then its write stream) and
every set's members and deadlines are compared with Redis's.

Prints each difference and a summary line; exits 1 if there is one."""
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
        if t == b"+":
            return rest.decode()
        if t == b"-":
            return ("ERR", rest.decode())
        if t == b":":
            return int(rest)
        if t == b"$":
            n = int(rest)
            return None if n < 0 else self.f.read(n + 2)[:-2]
        if t in (b"*", b"~", b">"):
            n = int(rest)
            return None if n < 0 else [self.read() for _ in range(n)]
        raise RuntimeError(line)


r, k = C(int(sys.argv[1])), C(int(sys.argv[2]))
diffs, total = [], 0
FAR = 4102444800000  # 2100-01-01


def close(a, b, slack):
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(close(x, y, slack) for x, y in zip(a, b))
    if isinstance(a, int) and isinstance(b, int):
        return a == b if a < 0 or b < 0 else abs(a - b) <= slack
    return a == b


def both(*args, kind="exact"):
    global total
    total += 1
    a, b = r.cmd(*args), k.cmd(*args)
    if kind == "exact":
        ok = a == b
    elif kind == "sorted":
        ok = sorted(a) == sorted(b) if isinstance(a, list) and isinstance(b, list) else a == b
    elif kind == "secs":
        ok = close(a, b, 2)
    elif kind == "ms":
        ok = close(a, b, 2000)
    if not ok:
        diffs.append((args, a, b))
    return a, b


def write(*args):
    """A write, its reply, and the key's encoding after it."""
    out = both(*args)
    if len(args) > 1 and isinstance(args[1], str):
        both("OBJECT", "ENCODING", args[1])
    return out


def view(key, *members):
    both("TYPE", key)
    both("SCARD", key)
    both("SMEMBERS", key, kind="sorted")
    if members:
        n = len(members)
        both("STTL", key, "MEMBERS", n, *members, kind="secs")
        both("SPTTL", key, "MEMBERS", n, *members, kind="ms")
        both("SEXPIRETIME", key, "MEMBERS", n, *members, kind="secs")
        both("SPEXPIRETIME", key, "MEMBERS", n, *members, kind="ms")
        both("SMISMEMBER", key, *members)


for c in (r, k):
    c.cmd("FLUSHALL")
    c.cmd("CONFIG", "SET", "notify-keyspace-events", "KEA")
subs = (C(int(sys.argv[1])), C(int(sys.argv[2])))
for c in subs:
    c.cmd("PSUBSCRIBE", "__keyevent@0__:*")

# Setters, conditions, readers.
write("SADD", "s", "a", "b", "c", "d")
for unit, n in (("SEXPIRE", 100), ("SPEXPIRE", 100000)):
    write(unit, "s", n, "MEMBERS", 3, "a", "b", "zz")
    write(unit, "s", n * 2, "NX", "MEMBERS", 2, "a", "c")
    write(unit, "s", n * 2, "XX", "MEMBERS", 2, "a", "d")
    write(unit, "s", n // 2, "GT", "MEMBERS", 2, "a", "d")
    write(unit, "s", n // 2, "LT", "MEMBERS", 2, "a", "d")
    write(unit, "s", n * 3, "GT", "MEMBERS", 2, "a", "d")
    write(unit, "s", n, "MEMBERS", 1, "b", "LT")
    view("s", "a", "b", "c", "d", "zz")
write("SEXPIREAT", "s", FAR // 1000, "MEMBERS", 2, "a", "b")
write("SPEXPIREAT", "s", FAR + 5, "MEMBERS", 2, "c", "zz")
write("SPEXPIREAT", "s", FAR + 7, "GT", "MEMBERS", 2, "c", "d")
view("s", "a", "b", "c", "d", "zz")
write("SPERSIST", "s", "MEMBERS", 3, "a", "d", "zz")
write("SPERSIST", "s", "MEMBERS", 1, "a")
view("s", "a", "b", "c", "d")
write("SEXPIRE", "s", 0, "MEMBERS", 2, "a", "zz")
write("SPEXPIREAT", "s", 1, "MEMBERS", 1, "b")
view("s", "a", "b", "c", "d")
write("SEXPIRE", "s", 10, "MEMBERS", 2, "c", "c")
write("SPERSIST", "s", "MEMBERS", 2, "c", "c")
write("SEXPIRE", "nokey", 10, "MEMBERS", 1, "a")
both("STTL", "nokey", "MEMBERS", 1, "a")
both("SPERSIST", "nokey", "MEMBERS", 1, "a")
write("SADD", "ints", 1, 2, 3)
write("SPEXPIREAT", "ints", FAR, "MEMBERS", 1, 2)
view("ints", "1", "2", "3")
big = ["m%d" % i for i in range(200)]
write("SADD", "big", *big)
write("SPEXPIREAT", "big", FAR, "MEMBERS", 3, "m1", "m2", "m3")
view("big", "m1", "m2", "m4")
write("SPERSIST", "big", "MEMBERS", 3, "m1", "m2", "m3")
view("big", "m1")

# SADDEX.
for args in [
    ("MEMBERS", 1, "a"), ("MEMBERS", 1, "a"), ("KEEPTTL", "MEMBERS", 1, "a"),
    ("EX", 100, "MEMBERS", 1, "a"), ("EX", 100, "MEMBERS", 1, "a"),
    ("KEEPTTL", "MEMBERS", 2, "a", "k"), ("MNX", "MEMBERS", 1, "b"),
    ("MNX", "MEMBERS", 2, "b", "n"), ("MXX", "MEMBERS", 2, "a", "b"),
    ("MXX", "MEMBERS", 2, "a", "zz"), ("MXX", "EX", 5, "MEMBERS", 2, "a", "b"),
    ("PX", 100000, "MEMBERS", 2, "a", "a"), ("EXAT", FAR // 1000, "MEMBERS", 1, "g"),
    ("PXAT", FAR, "MEMBERS", 1, "h"), ("PXAT", 1, "MEMBERS", 2, "a", "zz"),
    ("EX", 0, "MEMBERS", 1, "q"), ("EXAT", 0, "MEMBERS", 1, "newm"),
    ("ex", 5, "mnx", "members", 1, "q"), ("MEMBERS", 1, "q", "EX", 5),
    ("MEMBERS", 2, "1", "2"),
]:
    write("SADDEX", "x", *args)
    view("x", "a", "b", "g", "h", "k", "n", "q")
write("SADDEX", "nokey", "MXX", "EX", 10, "MEMBERS", 1, "a")
both("EXISTS", "nokey")
write("SADDEX", "y", "MEMBERS", 2, 1, 2)
write("SADDEX", "y", "EX", 100, "MEMBERS", 1, 3)
write("SADDEX", "y", "MEMBERS", 1, 3)

# Errors.
write("SET", "str", "v")
for args in [
    ("SEXPIRE", "s", 10, "NX", "NX", "NX"), ("SEXPIRE", "s", 10, "NX", "MEMBERS", 1),
    ("SEXPIRE", "s", "abc", "MEMBERS", 1, "a"), ("SEXPIRE", "s", "10.5", "MEMBERS", 1, "a"),
    ("SEXPIRE", "s", "+10", "MEMBERS", 1, "a"), ("SEXPIRE", "s", -5, "MEMBERS", 1, "a"),
    ("SEXPIREAT", "s", -1, "MEMBERS", 1, "a"), ("SPEXPIREAT", "s", -1, "MEMBERS", 1, "a"),
    ("SEXPIRE", "s", 10, "MEMBERS", 1, "a", "NX", "XX"),
    ("SEXPIRE", "s", 10, "MEMBERS", 1, "a", "MEMBERS", 1, "b"),
    ("SEXPIRE", "s", 10, "NX", "XX", "YY"), ("SEXPIRE", "s", 10, "MEMBERS", "01", "a"),
    ("SEXPIRE", "s", 10, "MEMBERS", 0, "a"), ("SEXPIRE", "s", 10, "MEMBERS", 2, "a"),
    ("SEXPIRE", "s", 10, "MEMBERS", 1, "a", "b"), ("SEXPIRE", "s", 10, "MEMBERS", 1),
    ("SEXPIRE", "s", 10, "MEMBERS"), ("SPEXPIREAT", "s", 70368744177664, "MEMBERS", 1, "a"),
    ("SEXPIRE", "s", 68571304884, "MEMBERS", 1, "a"),
    ("SEXPIRE", "str", 10, "MEMBERS", 1, "a"),
    ("STTL", "s", "MEMBERS", 0, "a"), ("SPERSIST", "s", "MEMBERS", -1, "a"),
    ("STTL", "s", "MEMBERS", "x", "a"), ("STTL", "s", "MEMBERS", "01", "a"),
    ("STTL", "s", "MEMBERS", 1, "a", "b"), ("SPERSIST", "s", "MEMBERS", 3, "a", "b"),
    ("STTL", "s", "NX", "MEMBERS", 1, "a"), ("STTL", "s", "MEMBERS", 1), ("STTL", "s", "MEMBERS"),
    ("STTL", "str", "MEMBERS", 1, "a"), ("SPERSIST", "str", "MEMBERS", 1, "a"),
    ("SADDEX", "x", "EX", 5, "KEEPTTL", "MEMBERS", 1, "a"), ("SADDEX", "x", "EX", 5, "EX", 6, "MEMBERS", 1, "a"),
    ("SADDEX", "x", "MNX", "MXX", "MEMBERS", 1, "a"), ("SADDEX", "x", "MNX", "MNX", "MEMBERS", 1, "a"),
    ("SADDEX", "x", "EX", 5, "NX"), ("SADDEX", "x", "FOO", "MEMBERS", 1, "a"),
    ("SADDEX", "x", "MEMBERS", 1, "a", "MEMBERS", 1, "b"), ("SADDEX", "x", "MEMBERS", 0, "a"),
    ("SADDEX", "x", "MEMBERS", -1, "a"), ("SADDEX", "x", "MEMBERS", 1, "a", "b"),
    ("SADDEX", "x", "MEMBERS", 3, "a", "b"), ("SADDEX", "x", "EX"), ("SADDEX", "x", "EX", 5),
    ("SADDEX", "x", "EX", 5, "MEMBERS"), ("SADDEX", "x", "EX", "abc", "MEMBERS", 1, "a"),
    ("SADDEX", "x", "EX", 99999999999999, "MEMBERS", 1, "a"), ("SADDEX", "x", "EX", -1, "MEMBERS", 1, "a"),
    ("SADDEX", "x", "EXAT", -1, "MEMBERS", 1, "a"), ("SADDEX", "str", "MEMBERS", 1, "a"),
]:
    both(*args)

# The *STORE commands and SMOVE, TTLs on either side.
for c in (r, k):
    c.cmd("DEL", "p", "q")
write("SADD", "p", "a", "b", "c", "d", "e")
write("SADD", "q", "a", "b", "c", "d", "f")
write("SPEXPIREAT", "p", FAR + 10, "MEMBERS", 3, "a", "b", "e")
write("SPEXPIREAT", "q", FAR + 20, "MEMBERS", 2, "a", "c")
write("SPEXPIREAT", "q", FAR + 5, "MEMBERS", 1, "b")
every = ("a", "b", "c", "d", "e", "f")
for cmd in ("SUNIONSTORE", "SINTERSTORE", "SDIFFSTORE"):
    for order in (("p", "q"), ("q", "p")):
        write(cmd, "dst", *order)
        view("dst", *every)
        both("SUNION" if cmd == "SUNIONSTORE" else cmd[:-5], *order, kind="sorted")
write("SUNIONSTORE", "dst", "p", "ints")
view("dst", "a", "b", "1", "2")
write("SADD", "m1", "a", "b")
write("SPEXPIREAT", "m1", FAR + 30, "MEMBERS", 1, "a")
write("SADD", "m2", "a", "z")
write("SPEXPIREAT", "m2", FAR + 40, "MEMBERS", 1, "a")
write("SMOVE", "m1", "m2", "a")
view("m2", "a", "z")
write("SMOVE", "m1", "m2", "b")
view("m2", "a", "b", "z")
both("EXISTS", "m1")
write("SADD", "m3", "a")
write("SMOVE", "m2", "m3", "a")
view("m3", "a")
write("SMOVE", "m3", "m4", "a")
view("m4", "a")
write("SMOVE", "m2", "m2", "b")
write("COPY", "p", "pc")
view("pc", *every)
write("RENAME", "pc", "pr")
view("pr", *every)
write("SINTERCARD", 2, "p", "q")
both("SORT", "p", "ALPHA")
write("SPOP", "big", 0)
write("SREM", "p", "a", "zz")
view("p", *every)

# Members past their time: gone on both once Redis's sweep has run.
write("SADD", "due", "a", "b", "c")
write("SPEXPIRE", "due", 200, "MEMBERS", 2, "a", "b")
write("SADDEX", "alldue", "PX", 200, "MEMBERS", 2, "a", "b")
deadline = time.time() + 20
while time.time() < deadline and (r.cmd("EXISTS", "alldue") or r.cmd("SCARD", "due") != 1):
    time.sleep(0.2)
view("due", "a", "b", "c")
both("EXISTS", "alldue")

# The keyspace events each sent, in order.
for c in (r, k):
    c.cmd("SET", "events-end", 1)


def events(c):
    out = []
    while True:
        m = c.read()
        out.append((m[2].decode().split(":", 1)[1], m[3].decode()))
        if m[3] == b"events-end":
            return out


ev_r, ev_k = events(subs[0]), events(subs[1])
total += 1
if ev_r != ev_k:
    diffs.append((("keyspace events",), ev_r, ev_k))
# Expiry events: the sweep's order across keys is its own.
for name in ("sexpired", "del"):
    total += 1
    a = sorted(e for e in ev_r if e[0] == name)
    b = sorted(e for e in ev_k if e[0] == name)
    if a != b:
        diffs.append((("events " + name,), a, b))

# A KiviDB replica of the Redis server: what it read, and what it applied.
if len(sys.argv) > 3:
    rep = C(int(sys.argv[3]))
    rep.cmd("REPLICAOF", "NO", "ONE")
    rep.cmd("FLUSHALL")
    write("SADDEX", "before", "PXAT", FAR, "MEMBERS", 2, "a", "b")
    write("SADD", "before", *big)
    rep.cmd("REPLICAOF", "127.0.0.1", sys.argv[1])
    deadline = time.time() + 30
    while time.time() < deadline and b"master_link_status:up" not in rep.cmd("INFO", "replication"):
        time.sleep(0.2)
    write("SPEXPIRE", "p", 600000, "MEMBERS", 2, "b", "c")
    write("SADDEX", "after", "EX", 600, "MEMBERS", 2, "a", "b")
    write("SADDEX", "after", "KEEPTTL", "MEMBERS", 2, "a", "c")
    write("SPERSIST", "q", "MEMBERS", 1, "a")
    write("SPEXPIRE", "q", 0, "MEMBERS", 1, "d")
    write("SADDEX", "x", "MEMBERS", 1, "g")
    write("SET", "repl-end", 1)
    deadline = time.time() + 30
    while time.time() < deadline and rep.cmd("EXISTS", "repl-end") != 1:
        time.sleep(0.1)
    for key in sorted(r.cmd("KEYS", "*")):
        total += 1
        if r.cmd("TYPE", key) != "set":
            continue
        members = sorted(r.cmd("SMEMBERS", key))
        want = (members, r.cmd("SPEXPIRETIME", key, "MEMBERS", len(members), *members))
        members_k = sorted(rep.cmd("SMEMBERS", key))
        got = (members_k, rep.cmd("SPEXPIRETIME", key, "MEMBERS", len(members_k), *members_k) if members_k else [])
        if want != got:
            diffs.append((("replica of Redis", key), want, got))
    rep.cmd("REPLICAOF", "NO", "ONE")

for args, a, b in diffs:
    print("DIFF", args, "\n  redis :", a, "\n  kividb:", b)
print("%d checks, %d differences" % (total, len(diffs)))
sys.exit(1 if diffs else 0)
