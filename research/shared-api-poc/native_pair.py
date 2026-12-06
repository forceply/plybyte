#!/usr/bin/env python3
"""Official native PlyByte paired A/B, same file and independently verified input."""
import argparse,hashlib,json,pathlib,statistics,struct,subprocess
p=argparse.ArgumentParser()
for k in ("before","after","database","canonical","mapping","oracle","out"):p.add_argument("--"+k,type=pathlib.Path,required=True)
p.add_argument("--workers",type=int,choices=(1,4),required=True)
p.add_argument("--focus",action="store_true",help="repeat only previously regressing and control cases")
p.add_argument("--reps",type=int,default=7)
a=p.parse_args()
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
ref=json.loads(a.oracle.read_text());assert ref["passed"] and ref["workers"]==a.workers
assert sha(a.canonical)==ref["canonical_sha256"] and sha(a.mapping)==ref["mapping_sha256"]
cases=json.loads((pathlib.Path(__file__).resolve().parents[2]/"benchmarks/cbvault-advanced/cases.json").read_text())
if a.focus:
    wanted={"rare","analysis-only","metadata-selective","metadata-result","exclude-only","variation","initial","mirror-horizontal"}
    cases=[q for q in cases if q["id"] in wanted]
    assert len(cases)==len(wanted)
assert 7<=a.reps<=51
rows={x["id"]:x for x in ref["rows"] if x["operation"]=="full_ids"}
occ={x["id"]:x["ranges"] for x in ref["occurrence_oracle"] if x["arm"]=="direct"}
a.out.mkdir(parents=True,exist_ok=True)
req=a.out/"request.json"
report={"complete":False,"workers":a.workers,"canonical_sha256":sha(a.canonical),"mapping_sha256":sha(a.mapping),"database_sha256":sha(a.database),"oracle_sha256":sha(a.oracle),"rows":[]}
def save():(a.out/"native-pair.json").write_text(json.dumps(report,indent=2)+"\n")
def run(arm,q,limit,all_hits=False,profiled=False):
    req.write_text(json.dumps({"query":q,"limit":limit,"exact_total":True,"profile":"sparse-early32-terminal","plan":"auto","workers":a.workers,"shared_query":arm=="after","profiled":profiled,"occurrences":"all" if all_hits else "first"}))
    r=json.loads(subprocess.check_output([str(a.before if arm=="before" else a.after),"query",str(a.database),str(req)],text=True))
    assert r["native_version"]=="1.0.3" and r["complete"] and r["failed"]==0 and r["workers"]==a.workers
    assert r["matches"]==rows[q["id"]]["matches"] and len(r["ids"])==(r["matches"] if not limit else min(limit,r["matches"]))
    assert r["ids"]==sorted(set(r["ids"]))
    if not limit:
        digest=hashlib.sha256(b"".join(struct.pack("<Q",x) for x in r["ids"])).hexdigest()
        assert digest==rows[q["id"]]["ids_sha256"],(q["id"],arm,"membership")
    if all_hits:assert r["occurrence_ranges"]==occ[q["id"]],(q["id"],arm,"occurrence")
    return r
for q in cases:
    # Independent full membership/occurrence gates (prior Python oracle tied
    # to exact canonical and mapping SHA); verify page identities too.
    for arm in ("before","after"):run(arm,q,0,True)
    for limit in (0,25):
        b,c=(run(arm,q,limit) for arm in ("before","after"))
        assert b["ids"]==c["ids"] and b["matches"]==c["matches"]
        samples={"before":[],"after":[]}
        counters=("candidates","replayed","positions","moves","summary_reads")
        assert all(b[k]==c[k] for k in counters),(q["id"],"work changed")
        for i in range(a.reps):
            for arm in (("before","after") if i%2==0 else ("after","before")):
                x=run(arm,q,limit)
                assert x["ids"]==b["ids"] and all(x[k]==b[k] for k in counters)
                samples[arm].append(x["query_ns"])
        profile={}
        if not limit and q["id"] in ("strict-last-1","mirror-horizontal","variation-length","mirror-both-or-exclude-length","ending-plus-position"):
            for arm in ("before","after"):
                profile[arm]=[run(arm,q,limit,profiled=True)["stage_ns"] for _ in range(3)]
        report["rows"].append({"profiled_stage_ns":profile,"id":q["id"],"limit":limit,"matches":b["matches"],"counters":{k:b[k] for k in counters},"empty_scope_proof":c.get("empty_scope_proof",False),"samples_ns":samples,"median_ns":{k:statistics.median(v) for k,v in samples.items()}})
        save()
    print(q["id"],rows[q["id"]]["matches"],flush=True)
assert sha(a.database)==report["database_sha256"],"read-only query modified data file"
report["complete"]=True;save()
