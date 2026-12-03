#!/usr/bin/env python3
"""Five alternating fresh-database pairs, same input, exact fingerprints."""
import argparse, hashlib, json, math, pathlib, shutil, statistics, subprocess

p=argparse.ArgumentParser()
p.add_argument("binary",type=pathlib.Path)
p.add_argument("fixture",type=pathlib.Path)
p.add_argument("games",type=int)
p.add_argument("output",type=pathlib.Path)
p.add_argument("scratch",type=pathlib.Path)
p.add_argument("--baseline",default="sqlite-optimized+idx")
p.add_argument("--candidate",default="lmdb+idx")
a=p.parse_args()
a.output.mkdir(parents=True,exist_ok=False)
a.scratch.mkdir(parents=True,exist_ok=False)
# Exploratory editor workload, not owner-approved production usage weights.
# Score weighted geometric mean of paired per-operation median speedups.
weights={"single_insert":.10,"header_edit":.15,"mainline_edit":.10,
         "nested_annotation_edit":.10,"delete":.05,"batch_import_500":.10,
         "point_read_decode":.10,"indexed_query_compound":.10,
         "indexed_query_exact_player":.10,"exact_duplicate_detection":.10}
critical=["single_insert","header_edit","mainline_edit","nested_annotation_edit","delete"]
identity=None
ratios=[]
for i in range(5):
    if shutil.disk_usage(a.scratch).free < 5.5*1024**3:
        raise SystemExit("disk headroom below paired-run guard")
    order=[a.baseline,a.candidate] if i%2==0 else [a.candidate,a.baseline]
    results={}
    for e in order:
        with (a.output/f"pair-{i}-{e}.jsonl").open("x") as out, (a.output/f"pair-{i}-{e}.stderr").open("x") as err:
            src=subprocess.Popen(["zstdcat",str(a.fixture)],stdout=subprocess.PIPE)
            try:
                subprocess.run([str(a.binary.resolve()),str(a.games),e,str(a.scratch/f"pair-{i}-{e}")],
                               stdin=src.stdout,stdout=out,stderr=err,check=True)
            finally:
                src.stdout.close()
                src.wait()
            if src.returncode!=0:
                raise RuntimeError(f"fixture decompression failed {src.returncode}")
        r=json.loads((a.output/f"pair-{i}-{e}.jsonl").read_text())
        actual=(r["digest"],r["fingerprints"],r["games"])
        if identity is None: identity=actual
        if actual!=identity: raise RuntimeError("semantic mismatch across pairs")
        results[e]=r
    b,c=(results[e]["metrics"] for e in (a.baseline,a.candidate))
    row={"pair":i,"order":order,
         "median_speedup":{k:b[k]["median_ns"]/c[k]["median_ns"] for k in weights},
         "critical_p95_regression":{k:c[k]["p95_ns"]/b[k]["p95_ns"] for k in critical}}
    row["weighted_speedup"]=math.exp(sum(weights[k]*math.log(v) for k,v in row["median_speedup"].items()))
    ratios.append(row)
    print(json.dumps(row),flush=True)
summary={"baseline":a.baseline,"candidate":a.candidate,"games":a.games,
         "fixture_sha256":hashlib.file_digest(a.fixture.open("rb"),"sha256").hexdigest(),
         "binary_sha256":hashlib.file_digest(a.binary.open("rb"),"sha256").hexdigest(),
         "weights":weights,"pairs":ratios,
         "weighted_speedup_median":statistics.median(r["weighted_speedup"] for r in ratios),
         "critical_p95_regression_median":{k:statistics.median(r["critical_p95_regression"][k] for r in ratios) for k in critical},
         "decision":"exploratory only; no production weight or critical regression limit approved",
         "cache":"new database and process per arm; OS page cache not flushed",
         "limitations":"same shared secondary keys, not native optimized SQL columns; physical storage only; mainline input; no true concurrent load or physical power-loss validation"}
(a.output/"summary.json").write_text(json.dumps(summary,indent=2)+"\n")
a.scratch.rmdir()
