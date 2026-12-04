#!/usr/bin/env python3
"""Native summary qualification using P0's registry, official engine and references.
Smoke uses rotating matched arms. Larger tiers build one compacted database at a
time to bound disk and reuse the verified public input. Never use private data.
"""
import argparse, hashlib, json, math, os, pathlib, shutil, statistics, subprocess, tempfile, time

ROOT=pathlib.Path(__file__).resolve().parents[2]
HERE=pathlib.Path(__file__).resolve().parent
CASES=json.loads((HERE/"cases.json").read_text())
EXTRA=[
 {"id":"rare-early","look":"Bh7","last":10},
 {"id":"early-joker-or","or":"Xh7 xa2","last":10,"mirror":"h","variations":True},
 {"id":"stable-pawn-exclusion","exclude":"Pa2 ph7"},
 {"id":"material-queenless","pattern":"queenless"},
 {"id":"material-no-white-rook","pattern":"no-white-rook","variations":True},
 {"id":"material-eight-white-pawns","pattern":"eight-white-pawns"},
 {"id":"pawn-structure-e4","pattern":"white-e4-pawns"},
]
def sha_file(p):
 with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def id_sha(ids):
 h=hashlib.sha256()
 for i in ids:h.update(i.to_bytes(8,"little"))
 return h.hexdigest()
def measured(cmd,root,guard=512*1024**2):
 # Per-child resource usage, unlike cumulative RUSAGE_CHILDREN maxrss.
 with tempfile.TemporaryFile() as out:
  start=time.perf_counter_ns()
  p=subprocess.Popen([str(x) for x in cmd],stdout=out)
  minimum=shutil.disk_usage(root).free
  while True:
   pid,status,usage=os.wait4(p.pid,os.WNOHANG)
   if pid:
    p.returncode=os.waitstatus_to_exitcode(status);break
   minimum=min(minimum,shutil.disk_usage(root).free)
   if minimum<guard:
    p.terminate();p.wait()
    raise RuntimeError("native benchmark disk safety guard")
   # Small polling delay; actual elapsed time includes at most one interval.
   time.sleep(.001)
  if p.returncode:raise subprocess.CalledProcessError(p.returncode,cmd)
  out.seek(0);data=json.load(out)
  return data,{"wall_ns":time.perf_counter_ns()-start,"peak_rss_kib":usage.ru_maxrss,
      "block_input_operations":usage.ru_inblock,"minimum_free_bytes":minimum}
def stats(samples,key):
 a=sorted(s[key] for s in samples)
 return {"median":statistics.median(a),"p95_nearest_rank":a[math.ceil(.95*len(a))-1],"max":a[-1],"n":len(a)}
def evict(path):
 with path.open("rb") as f:os.posix_fadvise(f.fileno(),0,0,os.POSIX_FADV_DONTNEED)
def main():
 ap=argparse.ArgumentParser()
 for k in ("candidate","canonical","mapping","scratch","out"):
  ap.add_argument("--"+k,type=pathlib.Path,required=True)
 ap.add_argument("--tier",choices=("smoke","rich","standard","scale"),required=True)
 ap.add_argument("--workers",type=int,choices=(1,4),required=True)
 ap.add_argument("--profiles",default="")
 ap.add_argument("--baseline-cli",type=pathlib.Path)
 ap.add_argument("--native",type=pathlib.Path)
 ap.add_argument("--pattern-controls-only",action="store_true")
 a=ap.parse_args();a.scratch.mkdir();a.out.parent.mkdir(parents=True,exist_ok=True)
 m=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
 baseline=HERE/"evidence/baseline-47249904324"/a.tier/"report.json"
 ref=json.loads(baseline.read_text());assert ref["passed"] and ref["games"]==m["games"]
 assert ref["case_registry_sha256"]==sha_file(HERE/"cases.json")
 with a.mapping.open() as f:
  count=0
  for count,line in enumerate(f,1):assert line.strip()==f"{count},{count}",count
  assert count==m["games"]
 refs={c["id"]:c for c in ref["cases"]}
 if (a.baseline_cli is None)!=(a.native is None):raise ValueError("baseline CLI and native directory must be paired")
 if a.baseline_cli:
  from compare import args as cbvault_args
  for name,v in m["members"].items():
   p=a.native/name
   assert p.stat().st_size==v["bytes"] and sha_file(p)==v["sha256"]

 cases=CASES+EXTRA if a.tier in ("smoke","rich") else [c for c in CASES if c["id"] in refs]
 defaults=("direct","summary","compact","sparse","sparse-early16","sparse-early32","sparse-early32-terminal","sparse-early64","sparse-early-full") if a.tier=="smoke" else ("direct","sparse","sparse-early32","sparse-early32-terminal")
 prior={}
 if a.pattern_controls_only:
  assert a.tier=="smoke" and a.workers==4 and not a.baseline_cli
  cases=[q for q in EXTRA if "pattern" in q]
  raw=HERE/"evidence/p3-borrowed-47307179400/p3-native-summary-smoke-4.json.zst"
  previous=json.loads(subprocess.check_output(["zstd","-dc",str(raw)]))
  assert previous["complete"] and previous["games"]==m["games"] and previous["workers"]==4
  prior={r["id"]:r["identity"] for r in previous["rows"] if r["arm"]=="direct" and r["cache"]=="warm" and r["operation"]=="full_ids"}
  defaults=("direct","sparse","sparse-early32-terminal")
 profiles=a.profiles.split(",") if a.profiles else defaults
 assert profiles[0]=="direct" and len(set(profiles))==len(profiles)
 report={"tier":a.tier,"workers":a.workers,"games":m["games"],"source_archive_sha256":m["sha256"],
   "canonical_file_sha256":sha_file(a.canonical),"canonical_encoding":"zstd" if a.canonical.suffix==".zst" else "jsonl","mapping_sha256":sha_file(a.mapping),
   "baseline_sha256":sha_file(baseline),"oracle":ref["oracle"],"case_registry_sha256":sha_file(HERE/"cases.json"),
   "candidate_sha256":sha_file(a.candidate),"complete":False,"builds":{},"rows":[],"mutations":{},
   "method":"rotating warm/cold native arms on smoke; sequential single-profile builds on larger tiers; cold advisory file-local eviction; stage timers separate from latency; exact full IDs, two counted pages, first/all occurrence digests matched to direct arm; material/pawn extra cases not CBVault parity",
   "cold_policy":"POSIX_FADV_DONTNEED, actual process block inputs retained; no machine-wide cache flush","baseline_binary_sha256":sha_file(a.baseline_cli) if a.baseline_cli else None}
 def checkpoint():a.out.write_text(json.dumps(report,indent=2)+"\n")
 if a.canonical.suffix==".zst":
  p=subprocess.Popen(["zstd","-dc","--",str(a.canonical)],stdout=subprocess.PIPE)
  with p.stdout as stream:report["canonical_sha256"]=hashlib.file_digest(stream,"sha256").hexdigest()
  assert p.wait()==0
 else:report["canonical_sha256"]=report["canonical_file_sha256"]
 if a.pattern_controls_only:
  assert report["canonical_sha256"]==previous["canonical_sha256"]
  assert report["mapping_sha256"]==previous["mapping_sha256"]
  report["previous_occurrence_reference"]="47307179400 smoke/4, commit 3bab4ca"
 checkpoint()
 # Full annotated input plus two native images at compaction must fit. Estimate
 # conservatively with input size, with live monitoring as second protection.
 need=max(512*1024**2,11000*m["games"],3*a.canonical.stat().st_size)+1024**3
 if shutil.disk_usage(a.scratch).free<need:
  report["resource_skip"]={"needed_bytes":need,"available_bytes":shutil.disk_usage(a.scratch).free}
  checkpoint();print("RESOURCE SKIP",report["resource_skip"],flush=True);return
 request=a.scratch/"request.json"
 builds={}
 def build(profile):
  path=a.scratch/(profile+".db")
  b,u=measured([a.candidate,"create",path,a.canonical,profile],a.scratch)
  assert b["native_version"]=="1.0.3" and b["games"]==m["games"] and b["profile"]==profile
  assert b["summary_builds"]==b["summary_writes"]==(0 if profile=="direct" else m["games"])
  if profile=="direct":assert b["summary_bytes"]==0
  if profile=="summary":assert b["summary_bytes"]==217*m["games"]
  if profile.startswith("sparse-early"):
   cap={"sparse-early16":16,"sparse-early32":32,"sparse-early32-terminal":32,"sparse-early64":64,"sparse-early-full":98}[profile]
   assert 0<=b["early_covered"]<=m["games"] and b["early_bytes"]<=cap*b["early_covered"]
  b.update(u);report["builds"][profile]=b;builds[profile]=b
  path.unlink();lock=pathlib.Path(str(path)+"-lock")
  if lock.exists():lock.unlink()
  checkpoint();print("built",profile,b["physical_bytes"],flush=True)
 def cleanup(profile):
  b=builds.pop(profile);path=pathlib.Path(b["compact_path"])
  path.unlink();lock=pathlib.Path(str(path)+"-lock")
  if lock.exists():lock.unlink()
 def variants(profile):
  # Prefix-only and combined are explicit query plans on the very same
  # authoritative files, not duplicate builds.
  return [(profile,None)]+([(profile+"-prefix",4)] if not a.pattern_controls_only and profile in ("direct","sparse") else [])
 def base(arm):return arm.removesuffix("-prefix")
 def invoke(arm,depth,q,limit=0,after=0,cache="warm",profiled=False,verify=False,occ="first"):
  if arm=="cbvault":
   if cache=="cold":
    for n in m["members"]:
     if n.startswith(m["stem"]+".2"):evict(a.native/n)
   db=a.native/(m["stem"]+".2cbh")
   r,u=measured([a.baseline_cli,"search",db,*cbvault_args(q),"--threads",a.workers,"--ids-only","--limit",limit,"--json"],a.scratch)
   assert r["complete"] and r["failed"]==0 and r["records"]==m["games"]
   r["query_ns"]=round(r["seconds"]*1e9)
   r.update(u);return r
  b=builds[base(arm)];file=pathlib.Path(b["compact_path"])
  if cache=="cold":evict(file)
  req={"query":q,"profile":base(arm),"workers":a.workers,"exact_total":True,"limit":limit,
       "after":after,"profiled":profiled,"prefix_plies":depth,"verify_hits":verify,"occurrences":occ}
  request.write_text(json.dumps(req))
  r,u=measured([a.candidate,"query",file,request],a.scratch)
  assert r["native_version"]=="1.0.3" and r["snapshot"]==b["snapshot"] and r["query_id"]==q["id"]
  assert r["complete"] and r["failed"]==0 and r["workers"]==a.workers
  assert r["ids"]==sorted(set(r["ids"])) and all(i>after for i in r["ids"])
  r.update(u);return r
 expected={}
 def verify_arm(arm,depth,q):
  # Compare identities separately from timed queries; reference digest covers
  # whole ordered membership from P0's independently qualified smoke oracle.
  r=invoke(arm,depth,q,verify=True)
  ids=r.pop("ids");q_id=q["id"]
  if q_id in refs:
   assert (r["matches"],id_sha(ids))==(refs[q_id]["matches"],refs[q_id]["ids_sha256_u64le"]), (q_id,arm)
  all_hits=invoke(arm,depth,q,verify=True,occ="all")
  assert all_hits["ids"]==ids and all_hits["matches"]==r["matches"]
  identity={"matches":r["matches"],"ids_sha256":id_sha(ids),"first":r["occurrence_digests"],"all":all_hits["occurrence_digests"],
            "first_hits":r["hit_count"],"all_hits":all_hits["hit_count"],"page1":ids[:25],"page2":ids[25:50]}
  if a.pattern_controls_only:assert identity==prior[q_id],(q_id,arm,"previous key-based visitor identity mismatch")
  if arm=="direct":expected[q_id]=identity
  else:assert identity==expected[q_id],(q_id,arm,"occurrence or membership mismatch")
  # Counted second page, not an invented cursor from an unrelated ID.
  after=ids[24] if len(ids)>=25 else (ids[-1] if ids else 0)
  page=invoke(arm,depth,q,limit=25,after=after)
  assert page["matches"]==identity["matches"] and page["ids"]==identity["page2"]
  return identity
 def sample(arm,depth,q,limit,cache):
  r=invoke(arm,depth,q,limit=limit,cache=cache)
  ids=r.pop("ids")
  w=expected[q["id"]];assert r["matches"]==w["matches"]
  if limit==0:assert id_sha(ids)==w["ids_sha256"]
  else:assert ids==w["page1"]
  return r
 def row(arm,depth,q,identity,op,cache,samples):
  report["rows"].append({"arm":arm,"id":q["id"],"operation":op,"cache":cache,
      "identity":identity,"samples":samples,"latency":stats(samples,"query_ns"),
      "wall_latency":stats(samples,"wall_ns"),"rss":stats(samples,"peak_rss_kib")})
 def timed_case(arms,q):
  identity={arm:verify_arm(arm,depth,q) for arm,depth in arms}
  if a.baseline_cli and q["id"] in refs:
   r=invoke("cbvault",None,q)
   assert r["matches"]==expected[q["id"]]["matches"] and id_sha(r["ids"])==expected[q["id"]]["ids_sha256"]
   identity["cbvault"]={"matches":r["matches"],"ids_sha256":id_sha(r["ids"]),"occurrences":"not exposed by native membership CLI"}
   arms=[("cbvault",None),*arms]

  reps=10 if a.tier=="smoke" else 3 if a.tier=="scale" else 5
  for limit,op in [(0,"full_ids"),(25,"counted_first_page")]:
   for cache,n in [("warm",reps),("cold",2 if a.tier=="scale" else 3)]:
    if cache=="warm":
     for arm,depth in arms:sample(arm,depth,q,limit,cache)
    samples={arm:[] for arm,_ in arms}
    for i in range(n):
     for arm,depth in arms[i%len(arms):]+arms[:i%len(arms)]:
      samples[arm].append(sample(arm,depth,q,limit,cache))
    for arm,depth in arms:row(arm,depth,q,identity[arm],op,cache,samples[arm])
   # Separate instrumentation pass, no per-record clocks in timed arms.
   for arm,depth in arms:
    if arm=="cbvault":continue
    r=invoke(arm,depth,q,limit=limit,profiled=True);ids=r.pop("ids")
    assert r["matches"]==identity[arm]["matches"]
    assert (id_sha(ids)==identity[arm]["ids_sha256"] if limit==0 else ids==identity[arm]["page1"])
    report["rows"].append({"arm":arm,"id":q["id"],"operation":op,"cache":"warm-profiled","diagnostics":r})
  checkpoint();print("qualified",q["id"],[arm for arm,_ in arms],flush=True)
 def mutate(profile):
  path=pathlib.Path(builds[profile]["compact_path"])
  d,u=measured([a.candidate,"mutations",path,30],a.scratch)
  assert d["native_version"]=="1.0.3" and len(d["samples"])==240
  for x in d["samples"]:
   if x["case"] in ("annotation","metadata"):assert x["summary_builds"]==x["summary_writes"]==x["move_writes"]==0
  d.update(u);d["latency_by_case"]={k:stats([x for x in d["samples"] if x["case"]==k],"ns") for k in sorted(set(x["case"] for x in d["samples"]))}
  report["mutations"][profile]=d;checkpoint()
 if a.tier=="smoke":
  for p in profiles:build(p)
  arms=[v for p in profiles for v in variants(p)]
  for q in cases:timed_case(arms,q)
  for p in profiles:mutate(p);cleanup(p)
 else:
  for p in profiles:
   build(p)
   for q in cases:timed_case(variants(p),q)
   mutate(p);cleanup(p)
 report["complete"]=True;checkpoint()
if __name__=="__main__":main()
