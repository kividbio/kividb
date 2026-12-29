#!/usr/bin/env python3
"""Every Markdown table of tables.md as JSON: {section heading: [ {column: cell, ...}, ... ]}.

    python3 tables2json.py tables.md > summary.json
"""
import json
import sys

out = {}
head = ""
cols = None
for line in open(sys.argv[1], encoding="utf-8"):
    line = line.rstrip("\n")
    if line.startswith("#"):
        head = line.lstrip("# ").strip()
        cols = None
        continue
    if line.startswith("|"):
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if cols is None:
            cols = cells
        elif all(set(c) <= set("-: ") for c in cells):
            continue
        else:
            out.setdefault(head, []).append(dict(zip(cols, cells)))
    elif not line.strip():
        pass
    else:
        cols = None
json.dump(out, sys.stdout, indent=1)
