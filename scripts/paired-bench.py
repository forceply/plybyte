#!/usr/bin/env python3
"""Pair release executables emitting samples_ns and canonical JSON result."""
import argparse, hashlib, json, os, pathlib, platform, statistics, subprocess
p=argparse.ArgumentParser()
p.add_argument("--baseline",required=True);p.add_argument("--candidate",required=True)
p.add_argument("--corpus-sha256",required=True);p.add_argument("--workload",required=True)
p.add_argument("--output",required=True);p.add_argument("--runs",type=int,default=5)
a=p.parse_args()
if a.runs<5: raise SystemExit("at least five paired runs")
records=[]
digests=set()
revision=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()
env={"os":platform.platform(),"arch":platform.machine(),"cpu":platform.processor() or platform.machine(),"threads":1,"cache_state":"warm"}
for i in range(a.runs):
    pair=[("baseline",a.baseline),("candidate",a.candidate)]
    if i%2:pair.reverse()
    for name,exe in pair:
        r=json.loads(subprocess.check_output([exe],text=True,timeout=300))
        samples=r["samples_ns"]
        if len(samples)<30 or any(type(x) is not int or x<0 for x in samples):raise ValueError("invalid samples")
        digest=hashlib.sha256(json.dumps(r["result"],sort_keys=True,separators=(",",":")).encode()).hexdigest()
        digests.add(digest)
        s=sorted(samples)
        records.append({"schema_version":1,"contract_version":1,"revision":revision,"backend":name,"workload":a.workload,"corpus_sha256":a.corpus_sha256,"profile":"release","environment":env,"samples_ns":samples,"result_digest":digest,"status":"ok","pair":i,"executable_sha256":hashlib.sha256(pathlib.Path(exe).read_bytes()).hexdigest(),"median_ns":statistics.median(s),"p95_ns":s[(95*len(s)+99)//100-1],"p99_ns":s[(99*len(s)+99)//100-1] if len(s)>=100 else None})
if len(digests)!=1:raise SystemExit("semantic mismatch; comparison rejected")
pathlib.Path(a.output).write_text(json.dumps(records,indent=2)+"\n")
