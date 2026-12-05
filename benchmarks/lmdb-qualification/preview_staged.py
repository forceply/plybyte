#!/usr/bin/env python3
"""Staged full indexing at scale: same canonical and query hashes as fresh."""
import json,pathlib,subprocess,sys
tier,corpus,exe,scratch,out=sys.argv[1:]
corpus,exe,scratch,out=map(pathlib.Path,(corpus,exe,scratch,out))
scratch.mkdir();out.mkdir(parents=True,exist_ok=True)
registered=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())["tiers"][tier]
prior=json.loads(pathlib.Path("benchmarks/lmdb-qualification/evidence/7c2629f-preview/47346489870",f"preview-footprint-{tier}","results","report.json").read_text())
assert prior["complete"]
source=corpus/"native"/(registered["stem"]+".2cbh")
db=scratch/"stage.pb"
report={"complete":False,"tier":tier,"games":registered["games"],"fresh_reference_ms":prior["profiles"]["reference"]["build_ms"],"stages":{}}
def save(): (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
for preset,mode in (("compact","fresh"),("reference","transition")):
    dst=scratch/(preset+".compact")
    with (out/(preset+".json")).open("w") as f:
        subprocess.run(["/usr/bin/time","-v","-o",str(out/(preset+".resources.txt")),str(exe),str(source),str(db),str(dst),preset,mode],stdout=f,check=True)
    row=json.loads((out/(preset+".json")).read_text());m=row["measurement"];expected=prior["profiles"][preset]["measurement"]
    assert m["records"]==registered["games"] and m["logical_sha256"]==expected["logical_sha256"]
    assert {x["query_sha256"] for x in m["queries"].values()}=={x["query_sha256"] for x in expected["queries"].values()}
    assert dst.stat().st_size==m["compacted_bytes"];dst.unlink()
    report["stages"][preset]=row;save()
report["total_build_ms"]=sum(r["build_ms"] for r in report["stages"].values())
report["speedup_vs_previous_fresh_reference"]=report["fresh_reference_ms"]/report["total_build_ms"]
report["complete"]=True;save()
