#!/usr/bin/env python3
"""Prepare the JUnit vitest wrote for compare.py: number repeated names, apply not-compared.txt.

usage: postprocess.py NOT-COMPARED.txt IN.xml OUT.xml

compare.py keys a check by classname::name and keeps the last result for a key, so a test whose
name BullMQ repeats (a test copied within a describe, or vitest's "unhandled errors" entries)
could hide a failure behind a later pass. The second and later testcases with a name get " (2)",
" (3)" and so on, in the order vitest ran them, which is fixed (no file parallelism, tests in
sequence).

NOT-COMPARED.txt lists one check a line, classname::name, under a `# reason` comment line; the
reason holds for the lines under it until a blank line. A listed test whose result was a pass, a
fail or a skip becomes a <skipped> with the reason, on both servers, so compare.py does not
compare it. A listed test that IN.xml does not have (renamed or gone after a version bump) is
printed, so the list does not quietly go stale.
"""
import collections
import sys
import xml.etree.ElementTree as ET


def listed(path):
    """{check: reason}, in the file's order."""
    out, reason = {}, None
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                reason = None
            elif line.startswith("#"):
                reason = line.lstrip("#").strip()
            elif reason:
                out[line] = reason
            else:
                sys.exit(f"{path}: no reason above {line!r}")
    return out


def main(list_path, in_path, out_path):
    reasons = listed(list_path)
    tree = ET.parse(in_path)
    seen = collections.Counter()
    renamed = 0
    marked = set()
    for tc in tree.getroot().iter("testcase"):
        key = f"{tc.get('classname', '')}::{tc.get('name', '')}"
        seen[key] += 1
        if seen[key] > 1:
            tc.set("name", f"{tc.get('name', '')} ({seen[key]})")
            key = f"{tc.get('classname', '')}::{tc.get('name')}"
            renamed += 1
        if key not in reasons:
            continue
        marked.add(key)
        for child in list(tc):
            if child.tag in ("failure", "error", "skipped"):
                tc.remove(child)
        ET.SubElement(tc, "skipped", message=f"not compared: {reasons[key]}")
    tree.write(out_path, encoding="utf-8", xml_declaration=True)
    print(f"{renamed} repeated test names numbered; "
          f"not compared: {len(marked)} of the {len(reasons)} tests not-compared.txt lists")
    for key in reasons:
        if key not in marked:
            print(f"  not in this run: {key}")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:])
