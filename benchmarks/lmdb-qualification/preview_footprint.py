#!/usr/bin/env python3
"""Measure actual files and public API import/queries, preserving evidence."""
import argparse,json,pathlib,subprocess
p=argparse.ArgumentParser()
p.add_argument("--tier",required=True)
p.add_argument("--corpus",type=pathlib.Path,required=True)
p.add_argument("--exe",type=pathlib.Path,required=True)
p.add_argument("--annotated-check",type=pathlib.Path,required=True)
p.add_argument("--scratch",type=pathlib.Path,required=True)
p.add_argument("--out",type=pathlib.Path,required=True)
a=p.parse_args(); a.out.mkdir(parents=True,exist_ok=True); a.scratch.mkdir()
manifest=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
stem=manifest["stem"]; source=a.corpus/"native"; report={"tier":a.tier,"games":manifest["games"],"source_formats":{},"profiles":{},"transitions":{}}
def write():
    (a.out/"report.json").write_text(json.dumps(report,indent=2))
def timed(label,cmd):
    with (a.out/(label+".json")).open("w") as f:
        subprocess.run(["/usr/bin/time","-v","-o",str(a.out/(label+".resources.txt")),*map(str,cmd)],stdout=f,check=True)
    return json.loads((a.out/(label+".json")).read_text())
for format in ("cbh","2cbh"):
    files={n:(source/n).stat().st_size for n in manifest["members"] if n.startswith(stem+".") and (n[len(stem)+1:].startswith("2"))==(format=="2cbh")}
    for n,b in files.items(): assert b==manifest["members"][n]["bytes"]
    decoded=timed(format,[a.annotated_check,source/(stem+"."+format),manifest["games"],manifest["mainline_plies"],manifest["all_plies"]])
    report["source_formats"][format]={"file_bytes":sum(files.values()),"files":files,"decoded":decoded,"canonical_pgn_sha256":manifest["export_sha256"][format]}
    write()
assert report["source_formats"]["cbh"]["decoded"]["normalized_tree_sha256"]==report["source_formats"]["2cbh"]["decoded"]["normalized_tree_sha256"]
assert manifest["export_sha256"]["cbh"]==manifest["export_sha256"]["2cbh"]
logical=None; query=None
def check(r):
    global logical,query
    m=r["measurement"]
    assert m["records"]==manifest["games"]
    assert len({x["query_sha256"] for x in m["queries"].values()})==1
    q=m["queries"]["0"]["query_sha256"]
    if logical is None:logical,query=m["logical_sha256"],q
    assert (m["logical_sha256"],q)==(logical,query)
def run(label,preset,mode,db):
    dst=a.scratch/(label+".compact")
    r=timed(label,[a.exe,source/(stem+".2cbh"),db,dst,preset,mode]); check(r)
    assert dst.stat().st_size==r["measurement"]["compacted_bytes"]
    dst.unlink()
    return r
def remove(db):
    db.unlink()
    for lock in db.parent.glob(db.name+"-lock"):lock.unlink()
for preset in ("compact","personal","reference"):
    db=a.scratch/(preset+".db")
    report["profiles"][preset]=run(preset,preset,"fresh",db);write()
    if preset=="compact" and a.tier=="smoke":
        for target in ("personal","reference","compact"):
            label="transition-"+target
            report["transitions"][target]=run(label,target,"transition",db);write()
    remove(db)
report["complete"]=True;write()
