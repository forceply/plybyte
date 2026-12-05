#!/usr/bin/env python3
"""Measure production opening-only cache and isolated indexing stages."""
import json,pathlib,subprocess,sys
tier,corpus,exe,scratch,out=sys.argv[1:]
corpus,exe,scratch,out=map(pathlib.Path,(corpus,exe,scratch,out))
scratch.mkdir();out.mkdir(parents=True,exist_ok=True)
registered=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())["tiers"][tier]
prior=json.loads(pathlib.Path("benchmarks/lmdb-qualification/evidence/7c2629f-preview/47346489870",f"preview-footprint-{tier}","results","report.json").read_text())
assert prior["complete"]
source=corpus/"native"/(registered["stem"]+".2cbh")
db=scratch/"profiles.pb"
baseline=prior["profiles"]["compact"]["measurement"]
report={"complete":False,"tier":tier,"games":registered["games"],"opening_selection":"standard + every legal first move + every legal reply to e4/d4/c4/Nf3 (101 positions); complete tree aggregates","profiles":{}}
def save(): (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
def run(label,preset,mode):
    dst=scratch/(label+".compact")
    with (out/(label+".json")).open("w") as f:
        subprocess.run(["/usr/bin/time","-v","-o",str(out/(label+".resources.txt")),str(exe),str(source),str(db),str(dst),preset,mode],stdout=f,check=True)
    row=json.loads((out/(label+".json")).read_text());m=row["measurement"]
    assert m["records"]==registered["games"]
    assert m["logical_sha256"]==baseline["logical_sha256"]
    assert {x["query_sha256"] for x in m["queries"].values()}=={x["query_sha256"] for x in baseline["queries"].values()}
    assert dst.stat().st_size==m["compacted_bytes"];dst.unlink()
    report["profiles"][label]=row;save()
run("compact","compact","fresh")
# The isolated stages precede opening-cache construction, so their
# table and build cost excludes the independent opening cache.
if tier=="smoke":
    run("metadata","metadata","transition")
    run("drop-metadata","compact","transition")
    run("summaries","summaries","transition")
    run("drop-summaries","compact","transition")
run("opening","opening","transition")
assert report["profiles"]["opening"]["opening_positions"]==101
if tier=="smoke":
    # Fresh and staged on this runner with the same corpus and executable.
    db=scratch/"staged.pb"
    run("paired-compact","compact","fresh")
    run("paired-reference","reference","transition")
    db=scratch/"fresh-reference.pb"
    run("paired-fresh-reference","reference","fresh")
    stages=report["profiles"]
    staged=stages["paired-compact"]["build_ms"]+stages["paired-reference"]["build_ms"]
    fresh=stages["paired-fresh-reference"]["build_ms"]
    report["paired"]={"staged_ms":staged,"fresh_ms":fresh,"speedup":fresh/staged,"caveat":"one paired trial; compact/export/query measurements between stages not included in build time"}
report["complete"]=True;save()
