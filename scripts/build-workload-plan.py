#!/usr/bin/env python3
"""Build a compact exact-result workload plan; never retain full oracle output."""
import hashlib,json,pathlib,subprocess,sys

def digest(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()

def result_digest(value):
    return hashlib.sha256(json.dumps(value,sort_keys=True,separators=(",",":"),allow_nan=False).encode()).hexdigest()

def main():
    exe,corpus_dir,dest=sys.argv[1:]
    root=pathlib.Path(corpus_dir)
    identity=json.loads((root/"identity.json").read_text())
    source=root/"games.jsonl"
    if digest(source)!=identity["canonical_sha256"]:
        raise SystemExit("canonical hash mismatch")
    cases=[]
    with subprocess.Popen([exe,str(source)],stdout=subprocess.PIPE,text=True,encoding="utf-8") as proc:
        for line in proc.stdout:
            case=json.loads(line)
            result=case.pop("result")
            case["expected_result_sha256"]=result_digest(result)
            timed={}
            if case["kind"]=="retrieval":
                timed["retrieval"]=result_digest(result)
            else:
                rows=result["rows"];total=result["exact_total"]
                timed["full-query"]=result_digest(result)
                timed["first-page"]=result_digest({"rows":rows[:50],"has_next":total>50})
                timed["first-page-total"]=result_digest({"rows":rows[:50],"has_next":total>50,"exact_total":total})
                offset=case.get("deep_offset")
                if offset is not None:
                    timed["deep-page"]=result_digest({"rows":rows[offset:offset+50],"has_next":offset+50<total})
                if result["opening"] is not None:
                    timed["aggregate"]=result_digest(result["opening"])
            case["timed_result_sha256"]=timed
            cases.append(case)
        if proc.wait():raise SystemExit("oracle plan generation failed")
    if len(cases)<15 or len({c["id"] for c in cases})!=len(cases):
        raise SystemExit("incomplete or duplicate workload plan")
    plan={"version":1,"contract_version":1,"seed":20261203,"canonical_sha256":identity["canonical_sha256"],
          "projection":identity["projection"],"record_count":identity["record_count"],"cases":cases}
    pathlib.Path(dest).write_text(json.dumps(plan,indent=2,ensure_ascii=True)+"\n")
if __name__=="__main__":main()
