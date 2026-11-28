#!/usr/bin/env python3
"""Report the tests not-compared.txt lists as skipped, with its reason, in a JUnit file.

usage: not_compared.py NOT-COMPARED.txt IN.xml OUT.xml

NOT-COMPARED.txt lists one check a line, classname::name as compare.py names it, under a
`# reason` comment line; the reason holds for the lines under it until a blank line. A listed
test whose result was a pass, a fail or a skip becomes a <skipped> with the reason, on both
servers, so compare.py does not compare it. A listed test that IN.xml does not have (renamed
or gone after a version bump) is printed, so the list does not quietly go stale.
"""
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
    seen = set()
    for tc in tree.getroot().iter("testcase"):
        key = f"{tc.get('classname', '')}::{tc.get('name', '')}"
        if key not in reasons:
            continue
        seen.add(key)
        for child in list(tc):
            if child.tag in ("failure", "error", "skipped"):
                tc.remove(child)
        ET.SubElement(tc, "skipped", message=f"not compared: {reasons[key]}")
    tree.write(out_path, encoding="utf-8", xml_declaration=True)
    print(f"not compared: {len(seen)} of the {len(reasons)} tests not-compared.txt lists")
    for key in reasons:
        if key not in seen:
            print(f"  not in this run: {key}")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:])
