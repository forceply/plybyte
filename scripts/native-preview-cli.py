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
    root=pathlib.Path(d); db=root/"games.pbyte"; copy=root/"compacted.pbyte"; restored=root/"restored.pbyte"
    pgn=root/"sample.pgn"; cursor=root/"cursor.json"; exported=root/"export.jsonl"
    pgn.write_text('[Event "Test"]\n[White "Alpha"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 {main comment} (1. d4 d5 {variation comment}) e5 2. Nf3 Nc6 *\n\n[Event "Other"]\n[White "Gamma"]\n[Black "Beta"]\n[Result "*"]\n\n1. d4 d5 2. c4 *\n', encoding="utf-8")
    # Verify default profile is balanced, and obsolete names/extensions are rejected
    default_db=root/"default.pbyte"
    js("create",default_db)
    assert js("profile",default_db)["profile"]=="balanced"
    assert subprocess.run([exe,"create",str(root/"bad.pb")],capture_output=True).returncode!=0
    assert subprocess.run([exe,"create",str(root/"bad.pbyte"),"adaptive"],capture_output=True).returncode!=0
    assert subprocess.run([exe,"create",str(root/"bad.pbyte"),"personal"],capture_output=True).returncode!=0
    assert subprocess.run([exe,"create",str(root/"bad.pbyte"),"reference"],capture_output=True).returncode!=0
    js("create",db,"compact"); js("import",db,pgn)
    baseline=js("search",db,"--limit",10,"--count"); assert baseline["exact_total"]==2
    first=js("search",db,"--limit",1); assert first["ids"]==[1]
    cursor.write_text(json.dumps(first["next"]))
    assert js("search",db,"--limit",1,"--cursor",cursor)["ids"]==[2]
    fragment=js("fragment",db,"Pd4",1,40,10)
    def opening_stats():
        result=js("opening",db); result.pop("snapshot"); return result
    opening=opening_stats(); record=js("get",db,1)
    assert "variation comment" in json.dumps(record)
    for profile in ("balanced","extended","compact"):
        js("profile",db,profile)
        assert js("search",db,"--limit",10)["ids"]==baseline["ids"]
        assert js("fragment",db,"Pd4",1,40,10)["ids"]==fragment["ids"]
        assert opening_stats()==opening
        assert js("get",db,1)==record
    starts=root/"starts.json"; starts.write_text('["Standard"]')
    assert js("opening-cache",db,starts)["positions"]==1
    assert opening_stats()==opening
    js("profile",db,"extended","--material-bounds"); js("rebuild-profile",db)
    record["game"]["header"]["white"]["name"]="Edited"
    edit=root/"edit.json"; edit.write_text(json.dumps(record),encoding="utf-8")
    js("replace",db,edit); assert js("get",db,1)["game"]["header"]["white"]["name"]=="Edited"
    js("delete",db,2); assert js("stats",db)["records"]==1
    run("reclaim-names",db); js("verify",db)
    cached=opening_stats()
    assert js("opening-cache",db,"clear")["positions"]==0
    assert opening_stats()==cached
    run("export",db,exported); js("compact",db,copy)
    prep_copy=root/"prepared-compact.pbyte"
    js("prepare-profile-copy",db,prep_copy,"compact")
    assert js("profile",prep_copy)["profile"]=="compact"
    assert js("get",prep_copy,1)==js("get",db,1)
    assert js("get",copy,1)==js("get",db,1)
    js("create",restored,"balanced"); js("import",restored,exported)
    assert js("get",restored,1)==js("get",db,1)
    assert js("stats",restored)["records"]==1
    print(json.dumps({"runtime":run("contract").strip(),"profiles":3,"reopen":True,"edit_delete":True,"canonical_roundtrip":True,"compaction":True,"verification":True}))
