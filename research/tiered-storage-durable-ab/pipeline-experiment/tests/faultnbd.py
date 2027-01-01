"""A small NBD server with a volatile write cache and fault injection, for research only.

Writes land in a volatile cache (512-byte blocks) and reach the durable image only on
FLUSH or a FUA write. Faults are armed through a control socket:

  {"cmd": "fail_write", "start": B, "end": B, "count": N}   next N writes overlapping [start, end) fail with EIO
  {"cmd": "fail_read", "start": B, "end": B, "count": N}    next N reads overlapping [start, end) fail with EIO
  {"cmd": "fail_flush", "count": N, "lose": bool, "delay": S}  next N flushes fail after S seconds; lose drops the cache
  {"cmd": "power_loss", "path": P}                          writes the durable image only (cache lost) to P
  {"cmd": "image_all", "path": P}                           writes durable + cache to P
  {"cmd": "drop_cache"}                                     the device loses its cache now (no error)
  {"cmd": "disarm"}                                         clears every armed fault
  {"cmd": "stats"}

Usage: python3 -I faultnbd.py SIZE_MIB PORT CONTROL_SOCKET LOGFILE
"""
import json
import os
import socket
import socketserver
import struct
import sys
import threading
import time

BS = 512
NBDMAGIC = 0x4E42444D41474943
IHAVEOPT = 0x49484156454F5054
REPLY_MAGIC = 0x3E889045565A9
REQ_MAGIC = 0x25609513
SIMPLE_REPLY = 0x67446698
FLAG_FIXED_NEWSTYLE, FLAG_NO_ZEROES = 1, 2
TF_HAS_FLAGS, TF_SEND_FLUSH, TF_SEND_FUA = 1, 4, 8
CMD_READ, CMD_WRITE, CMD_DISC, CMD_FLUSH = 0, 1, 2, 3
CMDF_FUA = 1
OPT_EXPORT_NAME, OPT_ABORT, OPT_INFO, OPT_GO = 1, 2, 6, 7
REP_ACK, REP_INFO, REP_ERR_UNSUP = 1, 3, 0x80000001
EIO = 5


class Device:
    def __init__(self, size):
        self.size = size
        self.durable = bytearray(size)
        self.cache = {}
        self.lock = threading.Lock()
        self.fail_write = None
        self.fail_flush = None
        self.fail_read = None
        self.counts = {"reads": 0, "writes": 0, "flushes": 0, "fua": 0, "failed_writes": 0, "failed_flushes": 0}

    def read(self, off, n):
        with self.lock:
            fr = self.fail_read
            if fr and fr["count"] > 0 and off < fr["end"] and off + n > fr["start"]:
                fr["count"] -= 1
                return None
            out = bytearray(self.durable[off:off + n])
            if self.cache:
                for b in range(off // BS, (off + n + BS - 1) // BS):
                    c = self.cache.get(b)
                    if c is not None:
                        lo = max(off, b * BS)
                        hi = min(off + n, b * BS + BS)
                        out[lo - off:hi - off] = c[lo - b * BS:hi - b * BS]
            self.counts["reads"] += 1
            return bytes(out)

    def write(self, off, data, fua):
        with self.lock:
            fw = self.fail_write
            if fw and fw["count"] > 0 and off < fw["end"] and off + len(data) > fw["start"]:
                fw["count"] -= 1
                self.counts["failed_writes"] += 1
                return EIO
            self.counts["writes"] += 1
            for i in range(0, len(data), BS):
                b = (off + i) // BS
                cur = self.cache.get(b)
                if cur is None:
                    cur = bytearray(self.durable[b * BS:b * BS + BS])
                start = (off + i) - b * BS
                chunk = data[i:i + BS - start]
                cur[start:start + len(chunk)] = chunk
                if fua:
                    self.durable[b * BS:b * BS + BS] = cur
                    self.cache.pop(b, None)
                else:
                    self.cache[b] = cur
            if fua:
                self.counts["fua"] += 1
            return 0

    def flush(self):
        with self.lock:
            ff = self.fail_flush
            fail = bool(ff and ff["count"] > 0)
            if fail:
                ff["count"] -= 1
                delay = ff.get("delay", 0)
        if fail:
            # Hold the failing flush open so a second caller can arrive meanwhile.
            time.sleep(delay)
            with self.lock:
                self.counts["failed_flushes"] += 1
                if ff.get("lose"):
                    self.cache.clear()
            return EIO
        with self.lock:
            for b, c in self.cache.items():
                self.durable[b * BS:b * BS + BS] = c
            self.cache.clear()
            self.counts["flushes"] += 1
            return 0

    def control(self, req):
        with self.lock:
            cmd = req["cmd"]
            if cmd == "fail_write":
                self.fail_write = {"start": req["start"], "end": req["end"], "count": req.get("count", 1)}
            elif cmd == "fail_flush":
                self.fail_flush = {"count": req.get("count", 1), "lose": req.get("lose", False), "delay": req.get("delay", 0)}
            elif cmd == "fail_read":
                self.fail_read = {"start": req["start"], "end": req["end"], "count": req.get("count", 1)}
            elif cmd == "disarm":
                self.fail_write = self.fail_flush = self.fail_read = None
            elif cmd == "drop_cache":
                self.cache.clear()
            elif cmd in ("power_loss", "image_all"):
                img = bytearray(self.durable)
                if cmd == "image_all":
                    for b, c in self.cache.items():
                        img[b * BS:b * BS + BS] = c
                with open(req["path"], "wb") as f:
                    f.write(img)
            return {"ok": True, "cached_blocks": len(self.cache), **self.counts}


def recvn(sock, n):
    buf = b""
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise ConnectionError("eof")
        buf += chunk
    return buf


def opt_reply(sock, opt, rtype, data=b""):
    sock.sendall(struct.pack(">QIII", REPLY_MAGIC, opt, rtype, len(data)) + data)


def serve(sock, dev, log):
    sock.sendall(struct.pack(">QQH", NBDMAGIC, IHAVEOPT, FLAG_FIXED_NEWSTYLE | FLAG_NO_ZEROES))
    (cflags,) = struct.unpack(">I", recvn(sock, 4))
    tflags = TF_HAS_FLAGS | TF_SEND_FLUSH | TF_SEND_FUA
    while True:
        magic, opt, length = struct.unpack(">QII", recvn(sock, 16))
        data = recvn(sock, length) if length else b""
        if opt == OPT_EXPORT_NAME:
            sock.sendall(struct.pack(">QH", dev.size, tflags) + (b"" if cflags & FLAG_NO_ZEROES else b"\0" * 124))
            break
        if opt in (OPT_GO, OPT_INFO):
            opt_reply(sock, opt, REP_INFO, struct.pack(">HQH", 0, dev.size, tflags))
            opt_reply(sock, opt, REP_ACK)
            if opt == OPT_GO:
                break
            continue
        if opt == OPT_ABORT:
            opt_reply(sock, opt, REP_ACK)
            return
        opt_reply(sock, opt, REP_ERR_UNSUP)
    while True:
        magic, flags, typ, handle, off, length = struct.unpack(">IHHQQI", recvn(sock, 28))
        if typ == CMD_READ:
            data = dev.read(off, length)
            if data is None:
                sock.sendall(struct.pack(">IIQ", SIMPLE_REPLY, EIO, handle))
            else:
                sock.sendall(struct.pack(">IIQ", SIMPLE_REPLY, 0, handle) + data)
        elif typ == CMD_WRITE:
            payload = recvn(sock, length)
            err = dev.write(off, payload, flags & CMDF_FUA)
            if err:
                log.write(f"write failed off={off} len={length}\n")
                log.flush()
            sock.sendall(struct.pack(">IIQ", SIMPLE_REPLY, err, handle))
        elif typ == CMD_FLUSH:
            err = dev.flush()
            if err:
                log.write("flush failed\n")
                log.flush()
            sock.sendall(struct.pack(">IIQ", SIMPLE_REPLY, err, handle))
        elif typ == CMD_DISC:
            return
        else:
            sock.sendall(struct.pack(">IIQ", SIMPLE_REPLY, 22, handle))


def main():
    size = int(sys.argv[1]) << 20
    port = int(sys.argv[2])
    ctl = sys.argv[3]
    log = open(sys.argv[4], "a")
    dev = Device(size)

    class H(socketserver.BaseRequestHandler):
        def handle(self):
            self.request.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            try:
                serve(self.request, dev, log)
            except ConnectionError:
                pass

    class C(socketserver.StreamRequestHandler):
        def handle(self):
            for line in self.rfile:
                self.wfile.write((json.dumps(dev.control(json.loads(line))) + "\n").encode())

    socketserver.ThreadingTCPServer.allow_reuse_address = True
    tcp = socketserver.ThreadingTCPServer(("127.0.0.1", port), H)
    if os.path.exists(ctl):
        os.unlink(ctl)
    unix = socketserver.ThreadingUnixStreamServer(ctl, C)
    threading.Thread(target=unix.serve_forever, daemon=True).start()
    tcp.serve_forever()


if __name__ == "__main__":
    main()
