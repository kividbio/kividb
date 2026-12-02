# Captures what a server writes for sparse HyperLogLogs, which src/commands/hll_sparse.rs
# compares with. Usage: hll_sparse_capture.py <port>
# redis_8_10_3_hll_sparse.tsv is what redis:8.10.3 wrote.
#
# stream lines: PFADDs of B elements each ("hll:0", "hll:1", ...) to a new key with
# hll-sparse-max-bytes T, until the key turns dense or 20000 elements were added.
# The checkpoints are a running FNV-1a 64 over each command's reply (1 or 0), the
# length of the value (u32, little-endian) and its bytes, taken every 64 commands
# and after the last one.
#
# case lines: one PFADD to a value SET beforehand, mostly ones Redis itself would not
# write. The result is the value's hex, or "dense:" and the FNV-1a 64 of its bytes.
#
# merge lines: one PFMERGE after a FLUSHALL. Each setup key is either SET to the hex
# after "=", or given elements "m:<first>".."m:<first + count - 1>" by one PFADD with
# hll-sparse-max-bytes <limit> ("key/limit/first/count"). What each setup key then
# holds is recorded as results are, and the destination's value after the PFMERGE too
# ("nil" when there is none); a sparse value over 1024 bytes as "sparse:" and its hash.
import socket, sys

MASK = (1 << 64) - 1
FNV_OFFSET, FNV_PRIME = 0xCBF29CE484222325, 0x100000001B3


def fnv(state, data):
    for byte in data:
        state = ((state ^ byte) * FNV_PRIME) & MASK
    return state


def murmur64a(data, seed=0xADC83B19):
    m, r = 0xC6A4A7935BD1E995, 47
    h = (seed ^ (len(data) * m)) & MASK
    n = len(data) // 8
    for i in range(n):
        k = int.from_bytes(data[8 * i : 8 * i + 8], "little")
        k = (k * m) & MASK
        k ^= k >> r
        k = (k * m) & MASK
        h = ((h ^ k) * m) & MASK
    tail = data[n * 8 :]
    for i, b in enumerate(tail):
        h ^= b << (8 * i)
    if tail:
        h = (h * m) & MASK
    h ^= h >> r
    h = (h * m) & MASK
    return h ^ (h >> r)


def position(element):
    h = murmur64a(element)
    rest = (h >> 14) | (1 << 50)
    return h & 16383, (rest & -rest).bit_length()


def find(want):
    n = 0
    while True:
        element = b"c:%d" % n
        if want(*position(element)):
            return element
        n += 1


def zero(n):
    if n == 0:
        return b""
    if n <= 64:
        return bytes([n - 1])
    return bytes([0x40 | (n - 1) >> 8, (n - 1) & 0xFF])


def val(v, n):
    return bytes([0x80 | (v - 1) << 2 | (n - 1)])


def sparse(body, header=bytes(11)):
    at, covered = 0, 0
    while at < len(body):
        op = body[at]
        if op & 0xC0 == 0x40:
            covered += ((op & 0x3F) << 8 | body[at + 1]) + 1
            at += 2
        else:
            covered += (op & 0x3F) + 1 if op & 0x80 == 0 else (op & 3) + 1
            at += 1
    assert covered == 16384, covered
    return b"HYLL\x01" + header + body


def recorded(value, long_sparse=False):
    if value is None:
        return "nil"
    if value[4] == 0:
        return "dense:%016x" % fnv(FNV_OFFSET, value)
    if long_sparse and len(value) > 1024:
        return "sparse:%016x" % fnv(FNV_OFFSET, value)
    return value.hex()


class Conn:
    def __init__(self, port):
        self.s = socket.create_connection(("127.0.0.1", port))
        self.f = self.s.makefile("rb")

    def send(self, commands):
        out = b""
        for args in commands:
            out += b"*%d\r\n" % len(args)
            for arg in args:
                arg = arg if isinstance(arg, bytes) else str(arg).encode()
                out += b"$%d\r\n%s\r\n" % (len(arg), arg)
        self.s.sendall(out)
        return [self.read() for _ in commands]

    def read(self):
        line = self.f.readline()
        if line[:1] == b"$":
            n = int(line[1:])
            return None if n < 0 else self.f.read(n + 2)[:-2]
        if line[:1] == b"-":
            raise RuntimeError(line)
        return line[:-2]


def streams(c):
    for limit in [0, 100, 300, 3000, 12303, 16000]:
        for batch in [1, 10, 100]:
            c.send([["CONFIG", "SET", "hll-sparse-max-bytes", limit], ["DEL", "k"]])
            state, checkpoints, command, promoted = FNV_OFFSET, [], 0, 0
            while not promoted and command * batch < 20000:
                pending = []
                for _ in range(64):
                    first = len(pending) // 2 + command
                    elements = [b"hll:%d" % n for n in range(first * batch, (first + 1) * batch)]
                    pending += [["PFADD", "k", *elements], ["GET", "k"]]
                replies = c.send(pending)
                for i in range(0, len(replies), 2):
                    command += 1
                    reply, value = replies[i], replies[i + 1]
                    state = fnv(state, [int(reply[1:])])
                    state = fnv(state, len(value).to_bytes(4, "little"))
                    state = fnv(state, value)
                    if value[4] == 0:
                        promoted = command
                    if command % 64 == 0 or promoted or command * batch >= 20000:
                        checkpoints.append("%016x" % state)
                    if promoted or command * batch >= 20000:
                        break
            print(f"stream\t{limit}\t{batch}\t{command}\t{promoted}\t{','.join(checkpoints)}")


def cases():
    rank_35 = bytes.fromhex("687207795d2b0600000000")
    inside = find(lambda i, r: 70 <= i <= 16000 and 2 <= r <= 32)
    i, r = position(inside)
    cached = bytes([1, 2, 3]) + (42).to_bytes(8, "little")
    split = sparse(zero(i - 1) + val(r, 1) + val(r - 1, 2) + zero(16382 - i))
    alternating = b"".join(val(1 + n % 2, 1) for n in range(2000)) + zero(14384)
    low = find(lambda i, r: i < 2000 and 3 <= r <= 32)
    high = find(lambda i, r: 2001 <= i <= 16382)

    yield "limit_before_merge_promotes", len(split), split, [inside]
    yield "limit_before_merge_fits", len(split) + 1, split, [inside]
    yield "merge_window", 3000, sparse(zero(i) + val(1, 1) * 10 + zero(16374 - i)), [inside]
    others = b"".join(val(v, 1) for v in [v for v in range(2, 33) if v != r][:3])
    yield "merge_window_sixth", 3000, sparse(zero(i) + val(1, 1) + others + val(1, 1) * 2 + zero(16378 - i)), [inside]
    yield "xzero_of_one", 3000, sparse(zero(i) + b"\x40\x00" + zero(16383 - i)), [inside]
    yield "value_run_split", 3000, sparse(zero(i - 1) + val(1, 4) + zero(16381 - i)), [inside]
    yield "header_kept", 3000, sparse(zero(16384), cached), [inside]
    yield "header_kept_promoted", 3000, sparse(zero(16384), cached), [rank_35]
    yield "noop", 3000, sparse(zero(i) + val(32, 1) + zero(16383 - i)), [inside]
    yield "imported_longer_same_size", 1000, sparse(alternating), [low]
    yield "imported_longer_grows", 1000, sparse(alternating), [high]
    yield "batch_with_repeats", 300, sparse(zero(16384)), [inside, low, inside, high, rank_35, low]


def zero_runs():
    inside = find(lambda i, r: 70 <= i <= 16000 and 2 <= r <= 32)
    i, _ = position(inside)
    for left in [63, 64, 65]:
        yield f"zero_before_{left}", sparse(zero(i - left - 1) + val(1, 1) + zero(16384 - i + left)), inside
    for right in [63, 64, 65]:
        yield f"zero_after_{right}", sparse(zero(i + right + 1) + val(1, 1) + zero(16382 - i - right)), inside


def merge_cases():
    cached = sparse(zero(16384), bytes([1, 2, 3]) + (42).to_bytes(8, "little"))
    corrupt = sparse(zero(100) + val(3, 1) + zero(16283))[:-1]
    d, s1, s2, dense = ("d", 3000, 0, 30), ("s1", 3000, 20, 60), ("s2", 3000, 70, 50), ("x", 3000, 100, 3000)

    yield "new_from_sparse", 3000, [s1, s2], ["d", "s1", "s2"]
    yield "new_without_sources", 3000, [], ["d"]
    yield "new_from_missing_sources", 3000, [], ["d", "a", "b"]
    yield "new_without_sources_limit_0", 0, [], ["d"]
    yield "new_from_sparse_limit_0", 0, [s1], ["d", "s1"]
    yield "sparse_destination", 3000, [d, s1], ["d", "s1"]
    yield "sparse_destination_raised_nothing", 3000, [("d", 3000, 0, 100), ("s1", 3000, 10, 20)], ["d", "s1"]
    yield "sparse_destination_alone", 3000, [d], ["d"]
    yield "dense_destination", 3000, [("d", 3000, 0, 3000), s1], ["d", "s1"]
    yield "dense_destination_raised_nothing", 3000, [("d", 3000, 0, 3000), ("s1", 3000, 10, 20)], ["d", "s1"]
    yield "mixed_sources_new", 3000, [s1, dense, s2], ["d", "s1", "x", "s2"]
    yield "mixed_sources_sparse_destination", 3000, [d, dense], ["d", "x"]
    yield "destination_as_first_source", 3000, [d, s1], ["d", "d", "s1"]
    yield "destination_as_last_source", 3000, [d, s1], ["d", "s1", "d"]
    yield "repeated_sources", 3000, [d, s1, s2], ["d", "s1", "s1", "s2", "s1"]
    yield "missing_sources_between", 3000, [d, s1, s2], ["d", "a", "s1", "b", "s2"]
    yield "promotes_midway", 300, [("d", 3000, 0, 40), ("s1", 3000, 40, 360)], ["d", "s1"]
    yield "promotes_midway_new", 300, [("s1", 3000, 0, 200), ("s2", 3000, 200, 200)], ["d", "s1", "s2"]
    yield "large_limit", 16000, [("d", 16000, 0, 6000), ("s1", 16000, 6000, 3000)], ["d", "s1"]
    yield "cached_header", 3000, [("d", cached), s1], ["d", "s1"]
    yield "cached_header_raised_nothing", 3000, [("d", cached)], ["d", "missing"]
    yield "corrupt_source", 3000, [d, s1, ("s2", corrupt)], ["d", "s1", "s2"]
    yield "corrupt_destination", 3000, [("d", corrupt), s1], ["d", "s1"]
    yield "not_an_hll_source", 3000, [d, ("s1", b"not an hll")], ["d", "s1"]


def merges(c):
    for name, limit, setup, keys in merge_cases():
        c.send([["FLUSHALL"]])
        specs, results = [], []
        for item in setup:
            if len(item) == 2:
                key, value = item
                c.send([["SET", key, value]])
                specs.append(f"{key}={value.hex()}")
            else:
                key, setup_limit, first, count = item
                elements = [b"m:%d" % n for n in range(first, first + count)]
                c.send([["CONFIG", "SET", "hll-sparse-max-bytes", setup_limit], ["PFADD", key, *elements]])
                specs.append(f"{key}/{setup_limit}/{first}/{count}")
            results.append(recorded(c.send([["GET", key]])[0], True))
        c.send([["CONFIG", "SET", "hll-sparse-max-bytes", limit]])
        try:
            reply = c.send([["PFMERGE", *keys]])[0].decode().lstrip("+")
        except RuntimeError as error:
            reply = error.args[0][1:-2].decode()
        result = recorded(c.send([["GET", keys[0]]])[0], True)
        print(f"merge\t{name}\t{limit}\t{','.join(specs)}\t{','.join(results)}\t{','.join(keys)}\t{reply}\t{result}")


def main():
    c = Conn(int(sys.argv[1]))
    print("# What redis:8.10.3 wrote for the streams and cases of hll_sparse_capture.py.")
    print("# stream<TAB>T<TAB>B<TAB>commands<TAB>promoted at (0: never)<TAB>checkpoints")
    print("# case<TAB>name<TAB>T<TAB>value<TAB>elements<TAB>reply<TAB>result")
    print("# merge<TAB>name<TAB>T<TAB>setup<TAB>setup values<TAB>keys<TAB>reply<TAB>result")
    streams(c)
    all_cases = list(cases())
    all_cases += [(name, 3000, value, [element]) for name, value, element in zero_runs()]
    for name, limit, value, elements in all_cases:
        assert len(value) < 12304
        replies = c.send(
            [
                ["CONFIG", "SET", "hll-sparse-max-bytes", limit],
                ["SET", "k", value],
                ["PFADD", "k", *elements],
                ["GET", "k"],
            ]
        )
        reply, result = replies[2][1:].decode(), replies[3]
        elements = ",".join(element.hex() for element in elements)
        print(f"case\t{name}\t{limit}\t{value.hex()}\t{elements}\t{reply}\t{recorded(result)}")
    merges(c)


main()
