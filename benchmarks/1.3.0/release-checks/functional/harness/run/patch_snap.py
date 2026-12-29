import sys
p = sys.argv[1]
s = open(p).read()
a = '''    return "real"


def diff(a, b):'''
b = '''    if ka and kb and ka.get("type") == kb.get("type") == "vectorset" and ka["pexpiretime"] == kb["pexpiretime"] \
            and ka.get("dim") == kb.get("dim") and len(ka["v"]) == len(kb["v"]):
        # 1.3.0 prints a stored float32 with all its digits (0.20000000298023224), 1.2.2 as its shortest form (0.2):
        # the same float32 value. Counted apart; anything else about the element still has to be equal.
        import struct
        f32 = lambda x: struct.unpack("f", struct.pack("f", float(x[2:])))[0]
        ok = True
        for ea, eb in zip(ka["v"], kb["v"]):
            if ea[0] != eb[0] or ea[2] != eb[2] or len(ea[1]) != len(eb[1]) \
                    or any(f32(x) != f32(y) for x, y in zip(ea[1], eb[1])):
                ok = False
        if ok:
            return "vemb_text"
    return "real"


def diff(a, b):'''
assert s.count(a) == 1
s = s.replace(a, b)
a = '''{"real": 0, "ts_label_order": 0, "field_ttl_1ms": 0}'''
assert s.count(a) == 1
s = s.replace(a, '''{"real": 0, "ts_label_order": 0, "field_ttl_1ms": 0, "vemb_text": 0}''')
a = '''real differences %d; ts_label_order %d; field_ttl_1ms %d keys "
          "(field deadline deltas ms: %s)" % (a, b, nkeys, cls["real"], cls["ts_label_order"], cls["field_ttl_1ms"],'''
assert s.count(a) == 1
s = s.replace(a, '''real differences %d; ts_label_order %d; vemb_text %d; field_ttl_1ms %d keys "
          "(field deadline deltas ms: %s)" % (a, b, nkeys, cls["real"], cls["ts_label_order"], cls["vemb_text"], cls["field_ttl_1ms"],''')
open(p, "w").write(s)
print("patched")
