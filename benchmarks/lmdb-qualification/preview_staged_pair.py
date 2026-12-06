#!/usr/bin/env python3
"""Paired public API stage timing; identical compact source for each arm."""
import json,pathlib,shutil,subprocess,sys
tier=sys.argv[1]
corpus,baseline,candidate,scratch,out=map(lambda x:pathlib.Path(x).resolve(),sys.argv[2:])
manifest=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())["tiers"][tier]
source=corpus/"native"/(manifest["stem"]+".2cbh")
scratch.mkdir();out.mkdir(parents=True,exist_ok=True)
def run(exe,db,compact,preset,mode,label):
    with (out/(label+".json")).open("w") as f:
        subprocess.run(["/usr/bin/time","-v","-o",str(out/(label+".resources.txt")),str(exe),str(source),str(db),str(compact),preset,mode],stdout=f,check=True)
    return json.loads((out/(label+".json")).read_text())
def identity(row):
    m=row["measurement"]
    assert m["records"]==manifest["games"]
    return m["logical_sha256"],sorted({r["query_sha256"] for r in m["queries"].values()})
original=scratch/"original.pb"
seed=scratch/"seed.pb"
base=run(baseline,original,seed,"compact","fresh","seed")
report={"tier":tier,"games":manifest["games"],"complete":False,"results":{}}
for i,preset in enumerate(("summary-only","exact-only","metadata-only","reference")):
    rows={}
    # Alternate run order to reduce systematic cache/warmup bias.
    arms=(("baseline",baseline),("candidate",candidate))
    for label,exe in (arms if i%2==0 else reversed(arms)):
        db=scratch/"work.pb"; compact=scratch/"output.pb"
        shutil.copyfile(seed,db)
        try:
            row=run(exe,db,compact,preset,"transition",preset+"-"+label)
            assert identity(row)==identity(base),(preset,label)
            rows[label]=row
        finally:
            for path in (db,compact,pathlib.Path(str(db)+"-lock"),pathlib.Path(str(compact)+"-lock")):
                path.unlink(missing_ok=True)
    report["results"][preset]={"baseline_ms":rows["baseline"]["build_ms"],"candidate_ms":rows["candidate"]["build_ms"],"speedup":rows["baseline"]["build_ms"]/max(1,rows["candidate"]["build_ms"]),"baseline_bytes":rows["baseline"]["measurement"]["compacted_bytes"],"candidate_bytes":rows["candidate"]["measurement"]["compacted_bytes"]}
    (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
report["complete"]=True
(out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
