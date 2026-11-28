# Captures, over RESP3, the replies to FT._LIST, FT.TAGVALS and FT.SYNDUMP
# that tests/search_resp3_shape.rs compares with, and FT._LIST's over RESP2
# (`list_resp2`): one line per case,
# "name<TAB>hex of the reply's bytes". Usage: search_sets_capture.py <port>
# redis_8_10_3_search_sets.hex is what redis:8.10.3 answered.
import socket, sys

SETUP = [
    ["FLUSHALL"],
    ["FT.CREATE", "idx", "ON", "HASH", "PREFIX", "1", "d:", "SCHEMA", "title", "TEXT", "t", "TAG"],
    ["FT.CREATE", "empty", "ON", "HASH", "PREFIX", "1", "none:", "SCHEMA", "t", "TAG"],
    ["HSET", "d:1", "title", "hello world", "t", "a,b"],
    ["HSET", "d:2", "title", "hello there", "t", "b"],
    ["HSET", "d:3", "title", "world peace", "t", "c"],
    ["FT.SYNUPDATE", "idx", "g1", "hello", "hi"],
    ["FT.SYNUPDATE", "idx", "g2", "world", "earth"],
]

CASES = [
    ("list", ["FT._LIST"]),
    ("tagvals", ["FT.TAGVALS", "idx", "t"]),
    ("tagvals_empty", ["FT.TAGVALS", "empty", "t"]),
    ("syndump", ["FT.SYNDUMP", "idx"]),
    ("syndump_empty", ["FT.SYNDUMP", "empty"]),
]


def reply(s, buf):
    def line():
        while b"\r\n" not in buf[0]:
            buf[0] += s.recv(65536)
        i = buf[0].index(b"\r\n") + 2
        head, buf[0] = buf[0][:i], buf[0][i:]
        return head

    head = line()
    kind, n = head[:1], head[1:-2]
    if kind == b"$" and n != b"-1":
        while len(buf[0]) < int(n) + 2:
            buf[0] += s.recv(65536)
        data, buf[0] = buf[0][: int(n) + 2], buf[0][int(n) + 2 :]
        return head + data
    if kind in b"*~":
        return head + b"".join(reply(s, buf) for _ in range(max(int(n), 0)))
    if kind == b"%":
        return head + b"".join(reply(s, buf) for _ in range(2 * int(n)))
    return head


def call(s, buf, args):
    s.sendall(b"*%d\r\n" % len(args) + b"".join(b"$%d\r\n%s\r\n" % (len(a), a.encode()) for a in args))
    return reply(s, buf)


s = socket.create_connection(("127.0.0.1", int(sys.argv[1])))
buf = [b""]
call(s, buf, ["HELLO", "3"])
for args in SETUP:
    call(s, buf, args)
print("# What redis:8.10.3 answered over RESP3 to the cases of search_sets_capture.py,")
print("# and over RESP2 to FT._LIST (list_resp2).")
print("# One line per case: name, a tab, the hex of the reply's bytes.")
for name, args in CASES:
    print(f"{name}\t{call(s, buf, args).hex()}")
call(s, buf, ["HELLO", "2"])
print(f"list_resp2\t{call(s, buf, ['FT._LIST']).hex()}")
