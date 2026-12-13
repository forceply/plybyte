#!/usr/bin/env python3
"""Compare complete frozen smoke trees against independently read modern notes.

Uses no native annotation decoder. PGN-order paths are derived from the
normalized move topology, then populated directly from verified source
bytes. The original complete-tree equality gate remains separate.
"""
import collections
import importlib.util
import json
import pathlib
import sys

spec = importlib.util.spec_from_file_location(
    "source_audit", pathlib.Path(__file__).with_name("audit-smoke-annotation-source.py"))
raw = importlib.util.module_from_spec(spec)
spec.loader.exec_module(raw)

def nodes(line, path=()):
    for i, node in enumerate(line["moves"]):
        yield path+(i,), node
        for ordinal, alt in enumerate(node["alternatives"]):
            if alt["initial_comments"]:
                raise ValueError("unqualified initial variation comments")
            yield from nodes(alt, path+(i,ordinal))

def project(items, length):
    expected = [{"before": [], "after": [], "nags": []} for _ in range(length)]
    initial = []
    for pos, code, payload in items:
        if pos >= length:
            raise ValueError("annotation outside logical tree")
        if code in (2, 130):
            text = payload[8:].decode("utf-8")
            if pos == -1:
                initial.append(text)
            else:
                expected[pos]["before" if code == 130 else "after"].append(text)
        elif code == 3:
            if pos < 0:
                raise ValueError("record-level symbol not qualified")
            expected[pos]["nags"].extend(v for v in (payload[2],payload[0],payload[1]) if v)
    return expected, initial

def compare(stem, classic_path, modern_path):
    h = pathlib.Path(str(stem)+".2cbh").read_bytes()
    data = pathlib.Path(str(stem)+".2cba").read_bytes()
    counts = collections.Counter()
    mismatched = []
    with pathlib.Path(classic_path).open() as f, pathlib.Path(modern_path).open() as g:
        for a,b in zip(f,g,strict=True):
            a,b = json.loads(a),json.loads(b)
            gid = a[0]
            if gid != b[0] or a[1] != b[1]:
                raise ValueError(f"record identity/start mismatch: {gid}")
            classic_nodes = list(nodes(a[2]))
            modern_nodes = list(nodes(b[2]))
            if [(p,n["word"]) for p,n in classic_nodes] != [(p,n["word"]) for p,n in modern_nodes]:
                raise ValueError(f"move or variation topology mismatch: {gid}")
            row = h[gid*192:(gid+1)*192]
            items = raw.modern_items(data,raw.integer(row,16,8,"little"))
            proposed = project(items,len(classic_nodes))
            classic = ([n["annotation"] for _,n in classic_nodes],a[2]["initial_comments"])
            modern = ([n["annotation"] for _,n in modern_nodes],b[2]["initial_comments"])
            counts["records"] += 1
            counts["source_matches_classic"] += classic == proposed
            counts["source_matches_current_modern"] += modern == proposed
            counts["different"] += classic != modern
            counts["different_resolved_by_pgn_coordinate"] += classic != modern and classic == proposed and modern != proposed
            if classic != modern:
                mismatched.append(gid)
    if counts["records"] != 25000:
        raise ValueError("incomplete smoke record inventory")
    return {"counts":dict(counts),"mismatched_game_ids":mismatched}

if __name__ == "__main__":
    print(json.dumps(compare(*sys.argv[1:]),indent=2))
