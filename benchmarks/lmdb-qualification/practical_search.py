#!/usr/bin/env python3
"""Paired public-preview application workload; no duplicate persistent index."""
import argparse, hashlib, json, pathlib, shutil, statistics, subprocess, time
ROOT=pathlib.Path(__file__).resolve().parents[2]
HERE=pathlib.Path(__file__).resolve().parent
p=argparse.ArgumentParser()
for k in ("corpus","base","candidate","scratch","out"):
    p.add_argument("--"+k,type=pathlib.Path,required=True)
p.add_argument("--tier",choices=("smoke","rich","standard"),required=True)
p.add_argument("--cbvault",type=pathlib.Path)
p.add_argument("--profiles",default="compact,personal,opening-cache-only,reference")
p.add_argument("--base-revision",default="29d715a89b8fd23433320451df008453eb77f5f0")
p.add_argument("--opening-reference",type=pathlib.Path)
p.add_argument("--opening-only",action="store_true")
a=p.parse_args()
a.scratch.mkdir();a.out.mkdir(parents=True,exist_ok=True)
manifest=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
source=a.corpus/"native"/(manifest["stem"]+".2cbh")
registry=ROOT/"benchmarks/cbvault-advanced/cases.json"
oracle_path=ROOT/"benchmarks/cbvault-advanced/evidence/baseline-47249904324"/a.tier/"report.json"
oracle=json.loads(oracle_path.read_text())
assert oracle["games"]==manifest["games"] and oracle["passed"]
assert oracle["source_archive_sha256"]==manifest["sha256"]
assert manifest["slots"]["2cbh"]-1==manifest["games"]
assert oracle["case_registry_sha256"]==hashlib.sha256(registry.read_bytes()).hexdigest()
refs={r["id"]:r for r in oracle["cases"]}
report={"complete":False,"tier":a.tier,"games":manifest["games"],"base_revision":a.base_revision,"archive_sha256":manifest["sha256"],"oracle":oracle["oracle"],"profiles":{},"skipped":{},"method":"same official 1.0.3 compacted file, pinned baseline and candidate, sequential warm repeated public API calls, one worker; independent membership reference where available; no cold-cache claim"}
def save():
    (a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
def run(label,command):
    out=a.out/(label+".json")
    with out.open("w") as f:
        proc=subprocess.Popen(["/usr/bin/time","-v","-o",str(a.out/(label+".resources.txt")),*map(str,command)],stdout=f,start_new_session=True)
        minimum=shutil.disk_usage(a.scratch).free
        while proc.poll() is None:
            minimum=min(minimum,shutil.disk_usage(a.scratch).free)
            if minimum<512*1024**2:
                import os,signal
                os.killpg(proc.pid,signal.SIGTERM);proc.wait()
                raise RuntimeError("CI disk floor")
            time.sleep(.25)
        if proc.returncode:raise subprocess.CalledProcessError(proc.returncode,command)
    return json.loads(out.read_text())
def ident_fragment(r):
    return {k:r[k] for k in ("id","matches","ids_sha256_u64le","occurrences","first","counted")} | {"continuation":r["continuation"]["page"] if r["continuation"] else None}
def identity(d):
    return {"fragments":[ident_fragment(r) for r in d["fragments"]],
            "patterns":[{k:v for k,v in r.items() if k!="full_ids_ns"} for r in d["patterns"]],
            "openings":[{k:v for k,v in r.items() if k not in ("ns","explain")} for r in d["openings"]]}
def summary(ns):
    v=sorted(ns)
    return {"median_ns":statistics.median(v),"p95_nearest_rank_ns":v[-1],"n":len(v)}
def compact_summary(d):
    return {"fragments":[{"id":r["id"],"matches":r["matches"],"full_ids":summary(r["full_ids_ns"]),"count_free":summary(r["count_free_ns"]),"counted":summary(r["counted_ns"]),"second":summary(r["continuation"]["ns"]) if r["continuation"] else None,"first_diagnostics":r["diagnostics"],"counted_diagnostics":r["counted_diagnostics"]} for r in d["fragments"]],
            "patterns":[{"id":r["id"],"matches":r["matches"],"full_ids":summary(r["full_ids_ns"])} for r in d["patterns"]],
            "openings":[{"filter":r["filter"],"position":r["position"],"occurrences":r["occurrences"],"ns":summary(r["ns"]),"explain":r["explain"],"occurrence_total":sum(x[1]["count"] for x in r["stats"])} for r in d["openings"]],
            "opening_session":summary(d["opening_session_ns"])}
save()
# Paired actual CBVault membership baseline; the compiled CLI exposes no
# general occurrence identities or comparable native Page objects.
if a.cbvault:
    import sys
    sys.path.insert(0,str(ROOT/"benchmarks/cbvault-advanced"))
    from compare import args as cbargs
    rows=[]
    for q in json.loads(registry.read_text()):
        if q["id"] not in refs:continue
        times=[]
        for i in range(4):
            t=time.perf_counter_ns()
            r=json.loads(subprocess.check_output([str(a.cbvault),"search",str(source),*cbargs(q),"--threads","1","--ids-only","--limit","0","--json"]))
            elapsed=time.perf_counter_ns()-t
            assert r["complete"] and r["failed"]==0 and r["records"]==manifest["games"]
            ids=r["ids"];h=hashlib.sha256()
            for i2 in ids:h.update(i2.to_bytes(8,"little"))
            assert ids==sorted(set(ids)) and (r["matches"],h.hexdigest())==(refs[q["id"]]["matches"],refs[q["id"]]["ids_sha256_u64le"])
            if i:times.append({"query_ns":round(r["seconds"]*1e9),"wall_ns":elapsed})
        rows.append({"id":q["id"],"matches":r["matches"],"samples":times})
        report["cbvault"]=rows;save()
    report["cbvault"]=rows;save()
expected=None
profiles=a.profiles.split(",")
assert len(profiles)==len(set(profiles)) and profiles
opening_expected=None
if a.opening_reference:
    reference=json.loads(a.opening_reference.read_text())
    assert reference["games"]==manifest["games"] and reference["source_archive_sha256"]==manifest["sha256"]
    opening_expected={(r["filter"],r["position"],r["occurrences"]):r["stats"] for r in reference["openings"]}
    report["independent_opening_comparisons"]=[]
est={"smoke":{"compact":12e6,"personal":32e6,"reference":120e6},"rich":{"compact":170e6,"personal":260e6,"reference":1.2e9},"standard":{"compact":450e6,"personal":1.3e9,"reference":5.0e9}}[a.tier]
for i,preset in enumerate(profiles):
    cap=est["compact" if preset=="opening-cache-only" else "personal" if preset in ("summary-only","metadata-only") else preset]
    # Two physical files + working overhead; explicit skip is not qualification.
    need=int(2.5*cap+1024**3)
    free=shutil.disk_usage(a.scratch).free
    if free<need:
        report["skipped"][preset]={"required":need,"available":free};save();continue
    original=a.scratch/(preset+".db");copy=a.scratch/(preset+".compacted")
    b=run(preset+"-build",[a.candidate,"build",source,original,copy,preset])
    assert b["games"]==manifest["games"] and b["physical_bytes"]==copy.stat().st_size
    assert b["cache_keys"]==(101 if preset=="opening-cache-only" else 0)
    # Delete only owned completed build file; both readers use exact same copy.
    original.unlink()
    lock=pathlib.Path(str(original)+"-lock")
    if lock.exists():lock.unlink()
    pair={}
    arms=[("base",a.base),("candidate",a.candidate)]
    if i%2:arms.reverse()
    for name,exe in arms:
        d=run(preset+"-"+name,[exe,"query",copy,a.tier,registry]+(["--opening-only"] if a.opening_only else []))
        assert d["games"]==manifest["games"]
        for r in d["fragments"]:
            if r["id"] in refs:assert (r["matches"],r["ids_sha256_u64le"])==(refs[r["id"]]["matches"],refs[r["id"]]["ids_sha256_u64le"]),(preset,name,r["id"])
        if opening_expected is not None:
            actual={(r["filter"],r["position"],r["occurrences"]):r["stats"] for r in d["openings"]}
            assert actual==opening_expected,(preset,name,"independent opening mismatch")
            report["independent_opening_comparisons"].append({"preset":preset,"arm":name,"matched":len(actual)})
        same=identity(d)
        if expected is None:expected=same
        else:assert same==expected,(preset,name,"identity mismatch")
        pair[name]=compact_summary(d)
    report["profiles"][preset]={"build":b,**pair}
    save()
    copy.unlink()
    lock=pathlib.Path(str(copy)+"-lock")
    if lock.exists():lock.unlink()
    print("qualified",preset,flush=True)
report["complete"]=not report["skipped"] and len(report["profiles"])==len(profiles)
save()
