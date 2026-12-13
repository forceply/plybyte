#!/usr/bin/env python3
"""Fail closed on either source inventory, attachments or full tree mismatch."""
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
def load(name):
    return json.loads((root / name).read_text())

source = load("annotation-source-inventory.json")
reports = {ext: load(f"native-annotated-{ext}.json") for ext in ("cbh", "2cbh")}
for ext, r in reports.items():
    raw = source[ext]
    coverage = r["coverage"]
    assert raw["games"] == r["games"] == 25000, ext
    assert raw["items"] == coverage["source_items"], ext
    unsupported = {k: v for k, v in raw["codes"].items() if k not in ("2", "130", "3")}
    assert unsupported == coverage["unsupported_codes"], ext
    assert sum(unsupported.values()) == coverage["unrepresented_items"], ext
    assert coverage["unresolved_attachments"] == 0, ext
    assert coverage["text_items"] == raw["codes"].get("2", 0) + raw["codes"].get("130", 0), ext
    assert coverage["symbol_items"] == raw["codes"].get("3", 0), ext

a, b = reports["cbh"], reports["2cbh"]
assert a["normalized_tree_sha256"] == b["normalized_tree_sha256"], (a, b)
c = load("annotation-source-attachment.json")["counts"]
assert c["records"] == c["source_matches_classic"] == c["source_matches_current_modern"] == 25000, c
assert c.get("different", 0) == 0, c
