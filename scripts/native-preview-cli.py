#!/usr/bin/env python3
"""Exercise the installed CLI as an application, without internal APIs."""
import json, pathlib, subprocess, sys, tempfile
exe = str(pathlib.Path(sys.argv[1]).resolve())
def run(*args):
    p = subprocess.run([exe, *map(str,args)], text=True, capture_output=True, check=True)
    return p.stdout
def js(*args): return json.loads(run(*args))
assert "native LMDB 1.0.3" in run("contract")
with tempfile.TemporaryDirectory(prefix="plybyte-preview-") as d:
    root=pathlib.Path(d); db=root/"games.pb"; copy=root/"compacted.pb"; restored=root/"restored.pb"
    pgn=root/"sample.pgn"; query=root/"query.json"; exported=root/"export.jsonl"
    pgn.write_text('[Event "Test"]\n[White "Alpha"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 {main comment} (1. d4 d5 {variation comment}) e5 2. Nf3 Nc6 *\n\n[Event "Other"]\n[White "Gamma"]\n[Black "Beta"]\n[Result "*"]\n\n1. d4 d5 2. c4 *\n', encoding="utf-8")
    query.write_text(json.dumps({"filter":"All","position":{"position":{"Exact":"Standard"},"scope":"AllVariations","occurrences":"All"},"sort":"Id"}))
    js("create",db,"compact"); js("import",db,pgn)
    baseline=js("search",db,query,10); assert baseline["exact_total"]==2
    fragment=js("fragment",db,"Pd4",1,40,10)
    opening=js("opening",db); record=js("get",db,1)
    assert "variation comment" in json.dumps(record)
    for profile in ("personal","reference","compact","metadata","exact","advanced"):
        js("indexes",db,profile)
        assert js("search",db,query,10)["rows"]==baseline["rows"]
        assert js("fragment",db,"Pd4",1,40,10)["rows"]==fragment["rows"]
        assert js("opening",db)==opening
        assert js("get",db,1)==record
    starts=root/"starts.json"; starts.write_text('["Standard"]')
    assert js("opening-cache",db,starts)["positions"]==1
    assert js("opening",db)==opening
    js("indexes",db,"reference"); js("rebuild-indexes",db)
    record["game"]["header"]["white"]["name"]="Edited"
    edit=root/"edit.json"; edit.write_text(json.dumps(record),encoding="utf-8")
    js("replace",db,edit); assert js("get",db,1)["game"]["header"]["white"]["name"]=="Edited"
    js("delete",db,2); assert js("stats",db)["records"]==1
    run("reclaim-names",db); js("verify",db)
    cached=js("opening",db)
    assert js("opening-cache",db,"clear")["positions"]==0
    assert js("opening",db)==cached
    run("export",db,exported); js("compact",db,copy)
    assert js("get",copy,1)==js("get",db,1)
    js("create",restored,"personal"); js("import",restored,exported)
    assert js("get",restored,1)==js("get",db,1)
    assert js("stats",restored)["records"]==1
    print(json.dumps({"runtime":run("contract").strip(),"profiles":6,"reopen":True,"edit_delete":True,"canonical_roundtrip":True,"compaction":True,"verification":True}))
