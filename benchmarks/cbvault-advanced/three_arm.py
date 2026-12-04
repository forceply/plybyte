#!/usr/bin/env python3
"""Three-arm actual native benchmark, matched worker counts, verified corpus.
Cold is file-local best-effort eviction (not a machine-wide cache flush).
"""
import argparse,json,os,pathlib,resource,statistics,subprocess,time,tempfile,shutil
from occurrence_oracle import oracle as occurrence_oracle
from compare import CASES,ROOT,PIN,sha_file,id_sha,native
def verify_mapping(lines,expected):
    count=0
    for count,line in enumerate(lines,1):
        if line.strip()!=f"{count},{count}":
            raise ValueError(f"non-dense mapping at {count}")
    if count!=expected:raise ValueError(f"mapping count {count} != {expected}")
    return count
def main():
    p=argparse.ArgumentParser()
    for k in ("baseline-cli","baseline-report","candidate","native","canonical","mapping","scratch","out"):
        p.add_argument("--"+k,type=pathlib.Path,required=True)
    p.add_argument("--workers",type=int,choices=(1,4),default=1)
    p.add_argument("--production",action="store_true",help="selected codec correctness/occurrence gate, not P3 performance replication")
    a=p.parse_args();a.out.mkdir(parents=True,exist_ok=True);a.scratch.mkdir()
    ref=json.loads(a.baseline_report.read_text());m=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"]["smoke"]
    assert ref["passed"] and ref["baseline"]==PIN and ref["oracle"].startswith("complete independent") and ref["games"]==m["games"]
    assert ref["case_registry_sha256"]==sha_file(pathlib.Path(__file__).with_name("cases.json"))
    for name,v in m["members"].items():
        f=a.native/name
        assert f.stat().st_size==v["bytes"] and sha_file(f)==v["sha256"]
    with a.mapping.open() as f:
        verify_mapping(f,m["games"])
    builds={}
    for arm in (("direct","sparse-early32-terminal") if a.production else ("direct","summary","compact","sparse","ever","early")):
        dest=a.scratch/(arm+".db")
        b=json.loads(subprocess.check_output([str(a.candidate),"create",str(dest),str(a.canonical),arm],text=True))
        assert b["games"]==m["games"] and b["native_version"]=="1.0.3"
        assert b["summary_bytes"]=={"direct":0,"summary":217*m["games"],"ever":96*m["games"]}.get(arm,b["summary_bytes"])
        assert arm in ("direct","summary","ever") or b["summary_bytes"]>0
        builds[arm]=b
        # Compacted copy is the actual benchmark database. No mapped live file removal.
        dest.unlink()
        lock=pathlib.Path(str(dest)+"-lock")
        if lock.exists():lock.unlink()
    assert all(b["snapshot"]==builds["direct"]["snapshot"] for b in builds.values())
    report={"baseline":ref["baseline"],"baseline_binary_sha256":sha_file(a.baseline_cli),"candidate_binary_sha256":sha_file(a.candidate),"source_archive_sha256":m["sha256"],"canonical_sha256":sha_file(a.canonical),"mapping_sha256":sha_file(a.mapping),"builds":builds,"summary_marginal_bytes_per_game":(builds["sparse-early32-terminal" if a.production else "summary"]["physical_bytes"]-builds["direct"]["physical_bytes"])/m["games"],"oracle_report_sha256":sha_file(a.baseline_report),"workers":a.workers,"cold_policy":"file-local POSIX_FADV_DONTNEED; advisory; record observed process block-input counts, do not assume zero cache residency","scope":"game-only verified fixture; mainline moves table without annotations, variation tree full decode; game-only corpus; separate positive typed-scope gate; matched workers and ordered ID ranges","rows":[]}
    def checkpoint():
        (a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    checkpoint()
    report["exact_regression"]={}
    report["repeated_edits"]={}
    for arm,b in ({} if a.production else builds).items():
        r=json.loads(subprocess.check_output([str(a.candidate),"exact-regression",b["compact_path"]],text=True))
        report["exact_regression"][arm]=r
        if arm!="direct":
            assert [(v["case"],v["total"],v["sha256"]) for v in r["cases"]]==[(v["case"],v["total"],v["sha256"]) for v in report["exact_regression"]["direct"]["cases"]]
        # Never mutate the sealed benchmark image.
        edit=a.scratch/"edit-copy.db";shutil.copyfile(b["compact_path"],edit)
        try:report["repeated_edits"][arm]=json.loads(subprocess.check_output([str(a.candidate),"repeated-edits",str(edit)],text=True))
        finally:
            edit.unlink()
            lock=pathlib.Path(str(edit)+"-lock")
            if lock.exists():lock.unlink()
        checkpoint()
    def evict(paths):
        for f in paths:
            with f.open("rb") as stream:os.posix_fadvise(stream.fileno(),0,0,os.POSIX_FADV_DONTNEED)
    db=a.native/(m["stem"]+".2cbh")
    cases={q["id"]:q for q in CASES}
    request_file=a.scratch/"request.json"
    with tempfile.TemporaryDirectory(prefix="plybyte-occurrence-") as tmp:
        pgn=pathlib.Path(tmp)/"oracle.pgn"
        subprocess.run([str(a.baseline_cli),"pgn",str(db),str(pgn),"--threads","4"],check=True)
        assert sha_file(pgn)==m["export_sha256"]["2cbh"]
        occurrence=occurrence_oracle(pgn,m["games"],a.workers)
    report["production_correctness_only"]=a.production
    report["occurrence_oracle"]=[]
    for item in ref["cases"]:
        q=cases[item["id"]]
        expected,stats=native(a.baseline_cli,db,q,a.workers,"mapped")
        assert len(expected)==item["matches"] and id_sha(expected)==item["ids_sha256_u64le"]
        want_occ=occurrence[q["id"]]
        assert want_occ["ids"]==expected
        for arm,b in builds.items():
            request_file.write_text(json.dumps({"query":q,"limit":0,"exact_total":True,"profile":arm,"workers":a.workers,"occurrences":"all"}),encoding="utf-8")
            r=json.loads(subprocess.check_output([str(a.candidate),"query",b["compact_path"],str(request_file)],text=True))
            assert r["ids"]==expected and r["occurrence_ranges"]==want_occ["ranges"],(q["id"],arm,r["occurrence_ranges"],want_occ["ranges"])
            report["occurrence_oracle"].append({"id":q["id"],"arm":arm,"ranges":r["occurrence_ranges"]})
        checkpoint()
        for limit in (0,25):
            want=expected if limit==0 else expected[:limit]
            def run(arm,mode):
                before=resource.getrusage(resource.RUSAGE_CHILDREN).ru_inblock
                if arm=="cbvault":
                    if mode=="cold":evict([a.native/n for n in m["members"] if n.startswith(m["stem"]+".2")])
                    ids,r=native(a.baseline_cli,db,q,a.workers,"mapped",limit)
                    assert ids==want and r["matches"]==len(expected)
                    v={"wall_ns":r["wall_ns"],"query_ns":round(r["seconds"]*1e9),"replayed":r["replayed"]}
                else:
                    b=builds[arm];file=pathlib.Path(b["compact_path"])
                    request_file.write_text(json.dumps({"query":q,"limit":limit,"exact_total":True,"profile":arm,"workers":a.workers}),encoding="utf-8")
                    if mode=="cold":evict([file])
                    start=time.perf_counter_ns()
                    r=json.loads(subprocess.check_output([str(a.candidate),"query",str(file),str(request_file)],text=True))
                    wall=time.perf_counter_ns()-start
                    assert r["ids"]==want and r["matches"]==len(expected) and r["complete"] and r["failed"]==0 and r["snapshot"]==b["snapshot"] and r["native_version"]=="1.0.3" and r["workers"]==a.workers and r["query_id"]==q["id"],(q["id"],arm,limit,r["matches"],len(expected))
                    v={k:r[k] for k in ("query_ns","candidates","replayed","summary_reads","positions","moves")}
                    v["wall_ns"]=wall
                v["block_input_operations"]=resource.getrusage(resource.RUSAGE_CHILDREN).ru_inblock-before
                return v
            for mode,reps in ((("warm",1),) if a.production else (("warm",5),("cold",3))):
                samples=[];arms=["cbvault",*builds]
                if mode=="warm" and not a.production:
                    for arm in arms:run(arm,mode)
                for i in range(reps):
                    order=arms[i%len(arms):]+arms[:i%len(arms)]
                    samples.append({arm:run(arm,mode) for arm in order})
                report["rows"].append({"id":q["id"],"operation":"full_ids" if limit==0 else "counted_first_page","cache":mode,"matches":len(expected),"ids_sha256":item["ids_sha256_u64le"],"samples":samples})
                checkpoint()
        print(q["id"],len(expected),flush=True)
    if a.production:
        report["automatic"]=[]
        build=builds["sparse-early32-terminal"]
        # Same physical file, same result, same workers. No profile-shopping.
        for item in ref["cases"]:
            q=cases[item["id"]]
            expected,_=native(a.baseline_cli,db,q,a.workers,"mapped")
            for limit in (0,25):
                want=expected if limit==0 else expected[:limit]
                def candidate(plan,profiled=False,occurrences="first"):
                    request_file.write_text(json.dumps({"query":q,"limit":limit,"exact_total":True,"profile":"sparse-early32-terminal","plan":plan,"workers":a.workers,"profiled":profiled,"occurrences":occurrences}),encoding="utf-8")
                    r=json.loads(subprocess.check_output([str(a.candidate),"query",build["compact_path"],str(request_file)],text=True))
                    assert r["ids"]==want and r["matches"]==len(expected) and r["snapshot"]==build["snapshot"] and r["complete"] and r["failed"]==0
                    if occurrences=="all":assert r["occurrence_ranges"]==occurrence[q["id"]]["ranges"]
                    return {k:r[k] for k in ("query_ns","plan","stage_ns","candidates","replayed","positions","summary_reads")}
                # independent occurrence identity and opt-in stage diagnostics
                explanation=candidate("auto",True,"all")
                samples=[]
                arms=["cbvault","direct","summary","auto"]
                for arm in arms:
                    if arm=="cbvault":native(a.baseline_cli,db,q,a.workers,"mapped",limit)
                    else:candidate(arm)
                for rep in range(5):
                    row={}
                    for arm in arms[rep%4:]+arms[:rep%4]:
                        if arm=="cbvault":
                            ids,r=native(a.baseline_cli,db,q,a.workers,"mapped",limit)
                            assert ids==want and r["matches"]==len(expected)
                            row[arm]={"query_ns":round(r["seconds"]*1e9)}
                        else:row[arm]=candidate(arm)
                    samples.append(row)
                report["automatic"].append({"id":q["id"],"operation":"full_ids" if limit==0 else "counted_first_page","matches":len(expected),"explanation":explanation,"samples":samples})
                checkpoint()
    report["passed"]=True;checkpoint()
if __name__=="__main__":main()
