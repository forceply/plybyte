#!/usr/bin/env python3
"""Public smoke-corpus conformance: pinned CBVault CLI, independent python-chess,
and PlyByte indexed/replay plans. Never run this public report on private inputs."""
import argparse, hashlib, importlib.util, json, os, pathlib, statistics, subprocess, time

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def digest(ids):
    h=hashlib.sha256()
    for i in ids:
        h.update(i.to_bytes(8,"little"))
    return h.hexdigest()

def checked(argv):
    return subprocess.run([str(x) for x in argv],check=True,capture_output=True,text=True)

def main():
    ap=argparse.ArgumentParser()
    for a in ("cbvault","plybyte","audit","native","scratch","output"):
        ap.add_argument("--"+a,type=pathlib.Path,required=True)
    ap.add_argument("--python-sample",type=int,default=250)
    a=ap.parse_args()
    a.scratch.mkdir(exist_ok=False)
    manifest=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())["tiers"]["smoke"]
    for name,info in manifest["members"].items():
        p=a.native/name
        if p.stat().st_size!=info["bytes"] or sha(p)!=info["sha256"]:
            raise ValueError("native fixture identity mismatch: "+name)
    if sha(a.audit)!="6b9900cb5dbe12fed1fe09de4678b075c5d3901fc69d4e7987581ec3d88e3800":
        raise ValueError("unrecognized CBVault audit script; use pinned merged revision")
    if not 1<=a.python_sample<=manifest["games"]:
        raise ValueError("invalid Python sample size")
    # The independent Python-chess evaluator is taken from the reviewed public revision.
    spec=importlib.util.spec_from_file_location("cbv_position_audit",a.audit)
    audit=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(audit)
    expected_games=manifest["games"]
    cases={**audit.CASES,**audit.CONTROL}
    exports={}
    for fmt in ["2cbh","cbh"]:
        db=a.native/(manifest["stem"]+"."+fmt)
        out=a.scratch/(fmt+".pgn")
        p=checked([a.cbvault,"pgn",db,out,"--from","1","--to",str(expected_games),"--threads","1","--json"])
        stats=json.loads(p.stderr)
        assert stats["games"]==expected_games and stats["records"]==expected_games and stats["failures"]==0 and stats["guiding_texts"]==0
        exports[fmt]={"path":out,"sha256":sha(out),"report":stats}
    # Same complete ordered native export, not a guessed mapping from result-list rows.
    if exports["2cbh"]["sha256"]!=exports["cbh"]["sha256"]:
        raise ValueError("classic/native complete exports differ; require a verified mapping")
    reference={}
    reports=[]
    for name,args in cases.items():
        timings=[]
        expected=None
        for fmt,workers,positioned,samples in [
            ("2cbh",1,False,3),("2cbh",4,False,1),("2cbh",1,True,1),
            ("cbh",1,False,1),("cbh",4,True,1)]:
            db=a.native/(manifest["stem"]+"."+fmt)
            times=[]
            for _ in range(samples):
                cmd=[a.cbvault,"search",db,*args,"--from","1","--to",str(expected_games),"--threads",str(workers),"--ids-only","--limit","0","--json"]
                if positioned:cmd.append("--no-mmap")
                t=time.perf_counter_ns()
                p=checked(cmd)
                wall=time.perf_counter_ns()-t
                d=json.loads(p.stdout)
                ids=d.pop("ids")
                assert d["complete"] and d["failed"]==0 and d["records"]==expected_games and d["matches"]==len(ids)
                assert ids==sorted(set(ids)) and all(1<=i<=expected_games for i in ids)
                if expected is None:expected=ids
                if ids!=expected:raise ValueError("CBVault membership differs: "+name)
                times.append({"wall_ns":wall,"internal_seconds":d["seconds"],"replayed":d["replayed"]})
            timings.append({"format":fmt,"workers":workers,"positioned":positioned,"samples":times})
        reference[name]=expected
        reports.append({"case":name,"args":args,"count":len(expected),"ordered_ids_sha256":digest(expected),"cbvault":timings})
    expected_path=a.scratch/"native-cases.json"
    expected_path.write_text(json.dumps([{"name":name,"args":args,"ids":reference[name]} for name,args in cases.items()]))
    with exports["2cbh"]["path"].open("rb") as src:
        p=subprocess.run([str(a.plybyte),str(a.scratch),"--audit",str(expected_path)],stdin=src,capture_output=True,check=True)
    ply=json.loads(p.stdout)
    assert ply["games"]==expected_games
    byname={w["case"]:w for w in ply["workloads"]}
    for w in reports:
        got=byname[w["case"]]
        assert got["count"]==w["count"] and got["ordered_ids_sha256"]==w["ordered_ids_sha256"]
        # CBVault is an external backend reference, NOT an independent oracle.
        got.pop("independent_oracle",None)
        got["reference"]="CBVault ordered native IDs"
        w["plybyte"]=got
    chess=audit.chess_module()
    compiled={name:audit.compile_query(args) for name,args in cases.items()}
    sample={name:[] for name in cases}
    with exports["2cbh"]["path"].open(encoding="utf-8-sig") as f:
        for i in range(1,a.python_sample+1):
            g=chess.pgn.read_game(f)
            if g is None:raise ValueError("sample input truncated")
            for name,q in compiled.items():
                if audit.evaluate(g,q)["match"]:sample[name].append(i)
    for w in reports:
        name=w["case"]
        assert sample[name]==[i for i in reference[name] if i<=a.python_sample],name
        w["independent_prefix"]={"games":a.python_sample,"count":len(sample[name]),"ordered_ids_sha256":digest(sample[name])}
    result={"source":"verified public native smoke fixture","native_manifest_archive_sha256":manifest["sha256"],
            "cbvault_revision":"09326bbcd8232ac766ff0d5530d38267db956930","cbvault_version":"0.4.0",
            "gigachess":"0.3.1","python_chess_version":chess.__version__,"games":expected_games,
            "exports":{k:{"sha256":v["sha256"],"report":v["report"]} for k,v in exports.items()},
            "mapping":"physical record IDs 1..25000; complete failure-free ordered exports identical between classic and native",
            "plybyte_index_bytes":ply["file_bytes"],"plybyte_build_ns":ply["build_ns"],"workloads":reports,
            "limitations":"Full ordered memberships cross-backend; independent Python-chess replay limited to prefix plus separately tested controlled fixture. CBVault internal times and PlyByte in-memory-source timed visitor are different I/O/materialization paths; separate nonpaired screening, no universal speedup."}
    a.output.write_text(json.dumps(result,indent=2)+"\n")
    print(f"{len(reports)} cases: exact full membership across 5 native configurations and all PlyByte plans; independent {a.python_sample}-game prefix.")
if __name__=="__main__":
    main()

