#!/usr/bin/env python3
"""P0 acceptance harness for the future P3/P0 unified native adapter.

No substitute engine. If adapter is not available, no paired result is emitted.
Inputs: verified native directory, baseline executable and full oracle report,
prebuilt unified candidate and its immutable identity manifest.
"""
import argparse, hashlib, json, pathlib, statistics, subprocess, tempfile, time
from compare import CASES, PIN, ROOT, id_sha, native, sha_file

def validate_candidate(r,identity,request,expected_ids,total):
    for k in ("source_archive_sha256","mapping_sha256","source_revision","native_version","snapshot"):
        if r.get(k)!=identity[k]:raise ValueError("candidate identity mismatch: "+k)
    if r.get("query_id")!=request["query"]["id"] or r.get("workers")!=request["workers"]:
        raise ValueError("candidate operation/worker mismatch")
    if r.get("complete") is not True or r.get("failed")!=0:
        raise ValueError("candidate incomplete")
    if r.get("matches")!=total or r.get("ids")!=expected_ids:
        raise ValueError("candidate membership/page mismatch")
    if not isinstance(r.get("query_ns"),int) or r["query_ns"]<0:
        raise ValueError("candidate missing internal timer")
    return r["query_ns"]

def invoke(exe,db,request_file,request):
    request_file.write_text(json.dumps(request),encoding="utf-8")
    t=time.perf_counter_ns()
    p=subprocess.run([str(exe),"--database",str(db),"--request",str(request_file)],capture_output=True,encoding="utf-8",check=True)
    wall=time.perf_counter_ns()-t
    return json.loads(p.stdout),wall

def main():
    p=argparse.ArgumentParser()
    for x in ("baseline-cli","baseline-report","native","candidate","candidate-db","candidate-identity","out"):
        p.add_argument("--"+x,type=pathlib.Path,required=True)
    p.add_argument("--workers",type=int,choices=(1,4),default=1)
    p.add_argument("--mode",choices=("mapped","positioned"),default="mapped")
    p.add_argument("--format",choices=("cbh","2cbh"),default="2cbh")
    p.add_argument("--reps",type=int,default=5)
    a=p.parse_args()
    if a.reps<5:p.error("five paired measured repetitions required")
    b=json.loads(a.baseline_report.read_text(encoding="utf-8"))
    i=json.loads(a.candidate_identity.read_text(encoding="utf-8"))
    if b["baseline"]!=PIN or not b.get("passed") or not b["oracle"].startswith("complete independent"):
        raise ValueError("baseline has no complete independent oracle")
    if b["case_registry_sha256"]!=sha_file(pathlib.Path(__file__).with_name("cases.json")):
        raise ValueError("case registry mismatch")
    if b["baseline_executable_sha256"]!=sha_file(a.baseline_cli):
        raise ValueError("different baseline binary")
    m=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][b["tier"]]
    if i["source_archive_sha256"]!=m["sha256"] or i["games"]!=b["games"] or i["source_format"]!=a.format:
        raise ValueError("different candidate corpus")
    if i["source_archive_sha256"]!=b["source_archive_sha256"] or i["native_version"]!="1.0.3":
        raise ValueError("native/source provenance mismatch")
    for k in ("mapping_sha256","source_revision"):
        if not isinstance(i[k],str) or len(i[k]) not in (40,64):raise ValueError("missing provenance "+k)
    if i.get("build_ns",0)<=0 or i.get("physical_bytes",0)<=0:raise ValueError("missing build and size evidence")
    for name,v in m["members"].items():
        f=a.native/name
        if f.stat().st_size!=v["bytes"] or sha_file(f)!=v["sha256"]:raise ValueError("member mismatch "+name)
    db=a.native/(m["stem"]+"."+a.format)
    a.out.mkdir(parents=True,exist_ok=False)
    rows=[];report={"baseline":b["baseline"],"candidate":i,"tier":b["tier"],"case_registry_sha256":b["case_registry_sha256"],"oracle_report_sha256":sha_file(a.baseline_report),"workers":a.workers,"baseline_mode":a.mode,"baseline_format":a.format,"repetitions":a.reps,"rows":rows}
    cases={q["id"]:q for q in CASES}
    with tempfile.TemporaryDirectory(prefix="plybyte-paired-") as temp:
        reqfile=pathlib.Path(temp)/"request.json"
        for reference in b["cases"]:
            q=cases[reference["id"]]
            expected,bs=native(a.baseline_cli,db,q,a.workers,a.mode)
            if len(expected)!=reference["matches"] or id_sha(expected)!=reference["ids_sha256_u64le"]:
                raise ValueError("baseline replay differs from independent oracle")
            for limit in (0,25):
                req={"query":q,"limit":limit,"exact_total":True,"workers":a.workers,"id_space":"native_source_u64"}
                want=expected if not limit else expected[:limit]
                measured=[]
                for rep in range(-1,a.reps):
                    times={}
                    for side in (("baseline","candidate") if rep%2 else ("candidate","baseline")):
                        if side=="baseline":
                            ids,r=native(a.baseline_cli,db,q,a.workers,a.mode,limit)
                            if ids!=want or r["matches"]!=len(expected):raise ValueError("baseline changed")
                            times["baseline"]={"wall_ns":r["wall_ns"],"internal_ns":round(r["seconds"]*1e9),"replayed":r["replayed"]}
                        else:
                            r,wall=invoke(a.candidate,a.candidate_db,reqfile,req)
                            ns=validate_candidate(r,i,req,want,len(expected))
                            times["candidate"]={"wall_ns":wall,"internal_ns":ns,"candidates":r.get("candidates"),"replayed":r.get("replayed")}
                    if rep>=0:measured.append(times)
                rows.append({"id":q["id"],"operation":"full_ids" if limit==0 else "counted_first_page","matches":len(expected),"ids_sha256_u64le":reference["ids_sha256_u64le"],"samples":measured,"paired_wall_speedup_median":statistics.median(x["baseline"]["wall_ns"]/max(1,x["candidate"]["wall_ns"]) for x in measured)})
                (a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    report["passed"]=True
    (a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
if __name__=="__main__":main()
