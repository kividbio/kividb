#!/usr/bin/env python3
"""RESP SET stream for keys [start, end): gen_range.py <start> <end> <key_bytes> <value_bytes>
Keys are 'k' + zero-padded index, exactly key_bytes long; values are exactly value_bytes."""
import sys
start, end, kb, vb = (int(x) for x in sys.argv[1:5])
w = sys.stdout.buffer.write
digits = kb - 1
assert 10 ** digits >= end
pre = b"*3\r\n$3\r\nSET\r\n$%d\r\nk" % kb
post = b"\r\n$%d\r\n" % vb + b"v" * vb + b"\r\n"
step = 20000
for lo in range(start, end, step):
    hi = min(lo + step, end)
    w(b"".join(pre + str(i).zfill(digits).encode() + post for i in range(lo, hi)))
