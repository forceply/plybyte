#!/usr/bin/env python3
"""Run the real native database against unchanged independent plan digests.

The retired cross-engine matrix remains separately reported. This is native
semantic qualification, not a substitution for statistical performance gates.
"""
import hashlib
import json
import pathlib
import subprocess
import sys

def digest(value):
    return hashlib.sha256(json.dumps(value,sort_keys=True,separators=(",",":"),allow_nan=False).encode()).hexdigest()

def verify_events(lines,plan,report):
    expected={(c["id"],metric):sha for c in plan["cases"] for metric,sha in c["timed_result_sha256"].items()}
    if len({c["id"] for c in plan["cases"]}) != len(plan["cases"]) or not expected:
        raise ValueError("empty or duplicate oracle plan")
    seen=set()
    for line in lines:
        event=json.loads(line)
        key=(event["id"],event["metric"])
        if key==("","setup"):
            if "setup" in report or seen:
                raise ValueError("duplicate or late setup")
            report["setup"]=event["result"]
            if report["setup"]["records"]!=plan["record_count"] or report["setup"]["runtime"]!=[1,0,3]:
                raise ValueError("native runtime/count mismatch")
            continue
        if "setup" not in report or key in seen or key not in expected:
            raise ValueError(f"unexpected/duplicate result {key}")
        seen.add(key)
        actual=digest(event["result"])
        report["cells"].append({"case":key[0],"metric":key[1],"expected_sha256":expected[key],"actual_sha256":actual,"equal":actual==expected[key]})
    report["missing"]=[list(k) for k in sorted(expected.keys()-seen)]
    report["complete"]=not report["missing"] and "setup" in report
    report["passed"]=report["complete"] and all(c["equal"] for c in report["cells"])
    return report["passed"]

def main():
    exe,corpus,plan_path,scratch,out=sys.argv[1:]
    plan=json.loads(pathlib.Path(plan_path).read_text())
    with open(corpus,"rb") as f:
        corpus_sha=hashlib.file_digest(f,"sha256").hexdigest()
    if corpus_sha!=plan["canonical_sha256"]:
        raise SystemExit("canonical corpus identity mismatch")
    report={"corpus_sha256":corpus_sha,"plan_sha256":hashlib.sha256(pathlib.Path(plan_path).read_bytes()).hexdigest(),"cells":[],"complete":False,"passed":False}
    with subprocess.Popen([exe,corpus,plan_path,scratch],stdout=subprocess.PIPE,text=True,encoding="utf-8") as proc:
        try:
            verify_events(proc.stdout,plan,report)
            rc=proc.wait()
            report["process_exit"]=rc
            if rc:
                report["passed"]=False
        except BaseException:
            proc.kill()
            proc.wait()
            report["passed"]=False
            raise
        finally:
            pathlib.Path(out).write_text(json.dumps(report,indent=2)+"\n")
    if not report["passed"]:
        raise SystemExit("native oracle gate failed; report preserved")

if __name__=="__main__":
    main()
