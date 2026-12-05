#!/usr/bin/env python3
"""Same-file production / prior P3 / new hotpath comparison."""
import argparse, hashlib, json, pathlib, shutil, statistics, subprocess, sys, time

ROOT=pathlib.Path(__file__).resolve().parents[2]
p=argparse.ArgumentParser()
for x in ("corpus","builder","production","candidate","scratch","out"):
    p.add_argument("--"+x,type=pathlib.Path,required=True)
p.add_argument("--tier",choices=["smoke","rich","standard"],required=True)
p.add_argument("--cbvault",type=pathlib.Path)
p.add_argument("--prior",type=pathlib.Path)
p.add_argument("--variation-only",action="store_true")
a=p.parse_args()
a.scratch.mkdir();a.out.mkdir(parents=True,exist_ok=True)
m=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
source=a.corpus/"native"/(m["stem"]+".2cbh")
registry=ROOT/"benchmarks/cbvault-advanced/cases.json"
oracle=json.loads((ROOT/"benchmarks/cbvault-advanced/evidence/baseline-47249904324"/a.tier/"report.json").read_text())
assert oracle["passed"] and oracle["games"]==m["games"] and oracle["source_archive_sha256"]==m["sha256"]
assert oracle["case_registry_sha256"]==hashlib.sha256(registry.read_bytes()).hexdigest()
references={r["id"]:r for r in oracle["cases"]}
report={"complete":False,"games":m["games"],"tier":a.tier,"archive_sha256":m["sha256"],
        "method":"same compacted Personal database, official LMDB 1.0.3; actual automatic plans, one worker, warm medians; independent registered membership reference, matched occurrence and page identities; separate profiling and allocation passes",
        "arms":{}}
def save():
    (a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
def run(label,cmd):
    with (a.out/(label+".json")).open("w") as f:
        proc=subprocess.Popen(["/usr/bin/time","-v","-o",str(a.out/(label+".resources.txt")),*map(str,cmd)],stdout=f,start_new_session=True)
        while proc.poll() is None:
            if shutil.disk_usage(a.scratch).free<512*1024**2:
                import os,signal
                os.killpg(proc.pid,signal.SIGTERM);proc.wait()
                raise RuntimeError("CI disk floor")
            time.sleep(.25)
        if proc.returncode:raise subprocess.CalledProcessError(proc.returncode,cmd)
    return json.loads((a.out/(label+".json")).read_text())
def summary(ns):
    return {"median_ns":statistics.median(ns),"p95_nearest_rank_ns":max(ns),"n":len(ns)}
save()
original=a.scratch/"personal.db";copy=a.scratch/"personal.compacted"
assert shutil.disk_usage(a.scratch).free>({ "smoke":64e6,"rich":512e6,"standard":3e9}[a.tier]+1024**3)
report["build"]=run("build",[a.builder,"build",source,original,copy,"personal"])
assert report["build"]["games"]==m["games"] and report["build"]["physical_bytes"]==copy.stat().st_size
original.unlink()
lock=pathlib.Path(str(original)+"-lock")
if lock.exists():lock.unlink()
save()
arms=[("production",a.production)]
if a.prior:arms.append(("prior",a.prior))
arms.append(("candidate",a.candidate))
# Alternate execution order across the three corpus runners.
if a.tier=="rich":arms=arms[1:]+arms[:1]
if a.tier=="standard":arms=arms[::-1]
expected=None
for name,exe in arms:
    data=run(name,[exe,copy,a.tier,registry]+(["--variation-only"] if a.variation_only else []))
    assert data["games"]==m["games"]
    identity={}
    rows=[]
    for r in data["rows"]:
        k=(r["id"],r["occurrences"])
        assert k not in identity
        ref=references.get(r["id"])
        if ref:
            assert (r["identity"]["matches"],r["identity"]["ids_sha256_u64le"])==(ref["matches"],ref["ids_sha256_u64le"]),(name,k,"CBVault identity")
        identity[k]={j:r[j] for j in ("identity","page","count_free")}
        rows.append({**{j:r[j] for j in ("id","occurrences","identity","profile","allocations")},
                     **{j:summary(r[j]) for j in ("full_ns","page_ns","count_free_ns")}})
    if expected is None:expected=identity
    else:assert identity==expected,(name,"semantic mismatch")
    report["arms"][name]=rows
    save()
if a.cbvault:
    sys.path.insert(0,str(ROOT/"benchmarks/cbvault-advanced"))
    from compare import args as cbargs
    cases={q["id"]:q for q in json.loads(registry.read_text())}
    cases["p6-bb5"]={"id":"p6-bb5","look":"Bb5","first":1,"last":40}
    cases["initial-unrestricted"]={"id":"initial-unrestricted","look":"Pe2"}
    report["cbvault"]=[]
    for (case,mode),ref in expected.items():
        if mode!="FirstPerGame":continue
        times=[]
        for rep in range(4):
            start=time.perf_counter_ns()
            r=json.loads(subprocess.check_output([str(a.cbvault),"search",str(source),*cbargs(cases[case]),"--threads","1","--ids-only","--limit","0","--json"]))
            elapsed=time.perf_counter_ns()-start
            assert r["complete"] and r["failed"]==0 and r["records"]==m["games"]
            h=hashlib.sha256()
            for i in r["ids"]:h.update(i.to_bytes(8,"little"))
            assert r["ids"]==sorted(set(r["ids"]))
            assert (r["matches"],h.hexdigest())==(ref["identity"]["matches"],ref["identity"]["ids_sha256_u64le"]),(case,"CBVault mismatch")
            if rep:times.append({"query_ns":round(r["seconds"]*1e9),"wall_ns":elapsed})
        report["cbvault"].append({"id":case,"samples":times,"matches":r["matches"]});save()
report["complete"]=True
save()
copy.unlink()
lock=pathlib.Path(str(copy)+"-lock")
if lock.exists():lock.unlink()
