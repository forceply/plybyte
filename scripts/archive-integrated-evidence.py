#!/usr/bin/env python3
"""Archive an already verified GitHub Actions result bundle without corpus bytes."""
import argparse,hashlib,json,pathlib,shutil,statistics
p=argparse.ArgumentParser()
p.add_argument("source",type=pathlib.Path)
p.add_argument("destination",type=pathlib.Path)
p.add_argument("--revision",required=True)
p.add_argument("--run",required=True)
a=p.parse_args()
src=a.source;out=a.destination
identity=json.loads((src/"canonical-identity.json").read_text())
plan=src/"streaming-workload-plan.json"
if not plan.exists():plan=src/"workload-plan.json"
plan_sha=hashlib.sha256(plan.read_bytes()).hexdigest()
s=json.loads((src/"integrated/matrix-summary.json").read_text())
if identity["source_revision"]!=a.revision or identity["canonical_sha256"]!=s["corpus_sha256"] or s["plan_sha256"]!=plan_sha:
    raise SystemExit("artifact revision, corpus or workload identity differs")
if not s["pairs"]:raise SystemExit("empty matrix")
lines=[f"# Verified {identity['tier']} integration evidence","",f"Source: `{a.revision}`",f"CI: https://github.com/forceply/plybyte/actions/runs/{a.run}",
       f"Corpus: {identity['record_count']:,} games, {identity['mainline_plies']:,} mainline plies; canonical SHA-256 `{s['corpus_sha256']}`.",
       "", "| Pair | Baseline median (µs) | Candidate median (µs) | Median paired speedup |","|---|---:|---:|---:|"]
runs=0;samples=0
files=[]
for pair in s["pairs"]:
    label=pair["id"];summary=pair["summary"]
    if not summary["comparable"] or summary["status_counts"]!={"ok":10,"failed":0,"unsupported":0}:raise SystemExit("incomplete required pair: "+label)
    raw_path=src/"integrated"/(label+".json");raw=json.loads(raw_path.read_text())
    if len(raw)!=10 or any(x["status"]!="ok" for x in raw):raise SystemExit("incomplete process records: "+label)
    expected={c["id"]:c for c in json.loads(plan.read_text())["cases"]}[pair["case"]]
    for rec in raw:
        if rec["result_digest"]!=expected["expected_result_sha256"] or rec["timed_result_digest"]!=expected["timed_result_sha256"][pair["metric"]]:
            raise SystemExit("oracle digest differs: "+label)
    runs+=len(raw);samples+=sum(len(x["samples_ns"]) for x in raw)
    meds=[statistics.median(x["median_ns"] for x in raw if x["backend"]==role)/1000 for role in ("baseline","candidate")]
    lines.append(f"| {label} | {meds[0]:.3f} | {meds[1]:.3f} | {summary['ratios']['median_ns']['median']:.3f}× |")
    files.extend([raw_path,raw_path.with_suffix(".summary.json")])
lines+=["",f"{len(s['pairs'])} comparable pairs, {runs} successful process runs and {samples:,} timing observations. Every full and timed result digest matches the independently derived plan.",
        "", "Warm process operations; build, reopen and cursor setup excluded. Retrieval batches contain 128 fixed IDs. Columnar adapters use Python bindings; native Rust versus Python is an end-to-end comparison, not an isolated engine benchmark. The selective complex metadata predicate is not a general scan benchmark. No final production architecture selection."]
out.mkdir(parents=True,exist_ok=False)
for name in ["canonical-identity.json","environment.txt","integration-build.txt","column-versions.txt","integration-conformance.txt","integration-recovery.txt","integration-enospc.txt","native-annotated-cbh.json","native-annotated-2cbh.json"]:
    f=src/name
    if f.is_file():shutil.copy2(f,out/name)
shutil.copy2(plan,out/plan.name)
shutil.copy2(src/"integrated/matrix-summary.json",out/"matrix-summary.json")
for f in files:shutil.copy2(f,out/f.name)
for f in out.glob("*.txt"):f.write_text(f.read_text().rstrip()+"\n")
(out/"README.md").write_text("\n".join(lines)+"\n")
print(f"archived {len(s['pairs'])} pairs / {runs} processes / {samples} samples")
