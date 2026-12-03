#!/usr/bin/env python3
"""Alternating fresh-process traces, exact full-state parity, absolute latency."""
import argparse,hashlib,json,pathlib,statistics,subprocess,shutil
p=argparse.ArgumentParser()
p.add_argument("binary",type=pathlib.Path)
p.add_argument("corpus",type=pathlib.Path)
p.add_argument("identity",type=pathlib.Path)
p.add_argument("out",type=pathlib.Path)
p.add_argument("scratch",type=pathlib.Path)
p.add_argument("--pairs",type=int,default=5)
p.add_argument("--steps",type=int,default=400)
a=p.parse_args()
assert a.pairs>=5 and a.steps>=100 and a.steps%100==0
identity=json.loads(a.identity.read_text());sha=identity["canonical_sha256"]
a.out.mkdir(parents=True,exist_ok=False);a.scratch.mkdir(parents=True,exist_ok=False)
engines=["lmdb+idx","sqlite-optimized+idx","sqlite-native"]
all_runs={k:[] for k in engines}
def summary(v):
    v=sorted(v);n=len(v)
    if not n:return None
    pct=lambda p:v[(n*p+99)//100-1]/1e6
    return {"n":n,"mean_ms":statistics.mean(v)/1e6,"p50_ms":statistics.median(v)/1e6,
            "p95_ms":pct(95) if n>=30 else None,"p99_ms":pct(99) if n>=100 else None,
            "max_ms":v[-1]/1e6,"total_ms":sum(v)/1e6,
            "over_16_7ms":sum(x>16700000 for x in v),"over_100ms":sum(x>100000000 for x in v)}
def signature(v):
    return (v["initial_digest"],v["final_digest"],tuple((r["profile"],r["read_count"],r["write_count"],r["trace_sha256"],r["final_digest"]) for r in v["profiles"]+[v["readonly_reference"]]))
expected=None
for i in range(a.pairs):
    order=engines[i%len(engines):]+engines[:i%len(engines)]
    if i%2:order=order[::-1]
    for engine in order:
        base=a.scratch/f"pair-{i}-{engine}"
        path=a.out/f"pair-{i}-{engine}.json"
        with path.open("w") as out,(a.out/f"pair-{i}-{engine}.stderr").open("w") as err:
            proc=subprocess.run([str(a.binary.resolve()),engine,str(a.corpus.resolve()),sha,str(identity["record_count"]),str(base.resolve()),str(a.steps)],stdout=out,stderr=err,timeout=1800)
        if proc.returncode:raise SystemExit(f"{engine} failed: {proc.returncode}; evidence retained")
        v=json.loads(path.read_text())
        if v["engine"]!=engine or v["corpus_sha256"]!=sha or v["record_count"]!=identity["record_count"]:raise ValueError("identity")
        if expected is None:expected=signature(v)
        if signature(v)!=expected:raise ValueError("paired trace or final digest differs")
        all_runs[engine].append(v)
        shutil.rmtree(base)
        print(i,engine,[(x["profile"],round(x["service_ns"]/1e6,1)) for x in v["profiles"]],flush=True)
result={"identity":identity,"pairs":a.pairs,"steps":a.steps,"engines":{},"comparisons":{},"notes":"Service time is sum of actual operations excluding oracle verification, not app/UI elapsed time. Reference maintenance is separately timed. Single-client unpaced; concurrent evidence separate."}
for k,vs in all_runs.items():
    profiles={}
    for idx,name in enumerate(["professional","personal","editing","reference"]):
        rs=[v["profiles"][idx] for v in vs]
        ss=[x for r in rs for x in r["samples"]]
        counts={op:sum(x["kind"]==op for x in ss) for op in sorted({x["kind"] for x in ss})}
        per_op={op:summary([x["ns"] for x in ss if x["kind"]==op]) for op in counts}
        profiles[name]={"read":summary([x["ns"] for x in ss if not x["write"]]),
                        "write":summary([x["ns"] for x in ss if x["write"]]),
                        "commit_ack":summary([x["commit_ack_ns"] for x in ss if x["write"]]),
                        "per_operation":per_op,"counts":counts,
                        "median_trace_service_ms":statistics.median([r["service_ns"]/1e6 for r in rs])}
    ro=[v["readonly_reference"] for v in vs]
    profiles["sealed-reference"]={"read":summary([x["ns"] for r in ro for x in r["samples"]]),"median_trace_service_ms":statistics.median(r["service_ns"]/1e6 for r in ro)}
    concurrent={}
    for idx,label in enumerate(["90_10","50_50"]):
        concurrent[label]={key:summary([n for v in vs for n in v["concurrent"][idx][key]["raw_ns"]]) for key in ["read","write"]}
    result["engines"][k]={"profiles":profiles,"concurrent":concurrent,"import_ms":summary([v["import_ns"] for v in vs]),
        "maintenance_ms":summary([v["maintenance_ns"] for v in vs]),
        "reopen_ms":summary([v["native_readonly_reopen_ns"] for v in vs]),
        "original_bytes":statistics.median(v["original_bytes"] for v in vs),
        "compacted_bytes":statistics.median(v["compacted_bytes"] for v in vs)}
for k in engines[1:]:
    result["comparisons"][k]={}
    for idx,name in enumerate(["professional","personal","editing","reference"]):
        l=all_runs["lmdb+idx"];r=all_runs[k]
        ratio=[b["profiles"][idx]["service_ns"]/a["profiles"][idx]["service_ns"] for a,b in zip(l,r,strict=True)]
        delta=[(b["profiles"][idx]["service_ns"]-a["profiles"][idx]["service_ns"])/1e6 for a,b in zip(l,r,strict=True)]
        result["comparisons"][k][name]={"lmdb_speedup_median":statistics.median(ratio),"lmdb_saved_ms_median":statistics.median(delta),"paired_speedups":ratio}
(a.out/"summary.json").write_text(json.dumps(result,indent=2)+"\n")
