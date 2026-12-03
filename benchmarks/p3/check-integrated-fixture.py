#!/usr/bin/env python3
"""Run actual isolated index arms against P0's full and timed-result digests.
Original rich fixture repeated to exercise deep pagination. Not a performance ranking.
Run from repository root after building integrated_screen and oracle_plan in release.
"""
import hashlib
import json
import pathlib
import statistics
import subprocess
import tempfile

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def digest(value):
    return hashlib.sha256(json.dumps(value,sort_keys=True,separators=(",",":"),allow_nan=False).encode()).hexdigest()

def main():
    executable="target/release/examples/integrated_screen"
    with tempfile.TemporaryDirectory(prefix="p3-fixture-") as scratch:
        root=pathlib.Path(scratch)
        base=[json.loads(s) for s in subprocess.check_output([executable,"--emit-fixture"],text=True).splitlines()]
        corpus=root/"games.jsonl"
        with corpus.open("w",encoding="utf-8") as out:
            for i,g in enumerate(base*12,1):
                g["header"]["id"]=i
                out.write(json.dumps(g,ensure_ascii=False,separators=(",",":"))+"\n")
        ch=sha(corpus)
        (root/"identity.json").write_text(json.dumps(dict(canonical_sha256=ch,projection="original rich fixture repeated 12 times",record_count=len(base)*12)))
        plan_path=root/"plan.json"
        subprocess.run(["python3","scripts/build-workload-plan.py","target/release/examples/oracle_plan",str(root),str(plan_path)],check=True)
        ph=sha(plan_path)
        plan=json.loads(plan_path.read_text())
        checks=[]
        for mode in ["Adaptive","Hybrid"]:
            for case in plan["cases"]:
                for metric,want in case["timed_result_sha256"].items():
                    v=json.loads(subprocess.check_output([executable,mode,str(corpus),str(plan_path),case["id"],metric,ch,ph]))
                    assert v["identity"]==dict(corpus_sha256=ch,plan_sha256=ph,case_id=case["id"],metric=metric)
                    assert digest(v["result"])==case["expected_result_sha256"],(mode,case["id"],metric,"full")
                    assert digest(v["timed_result"])==want,(mode,case["id"],metric,"timed")
                    assert len(v["samples_ns"])>=30
                    checks.append(dict(mode=mode,case=case["id"],metric=metric,samples=len(v["samples_ns"]),median_ns=statistics.median(v["samples_ns"]),full_digest_ok=True,timed_digest_ok=True))
        print(json.dumps(dict(corpus_sha256=ch,plan_sha256=ph,fixture=plan["projection"],records=plan["record_count"],checks=checks),indent=2))
if __name__=="__main__":
    main()
