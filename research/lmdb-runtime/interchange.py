"""Physical official/patched interchange over supported 4/16 KiB files.

Each producer exports only small public synthetic data files (never locks),
its native test executables, exact source/patch provenance and licenses.
Each consumer checks every physical file in both native arms, then commits
edits through each arm and reopens in both. The full matrix is bidirectional
because every platform is a producer and a consumer.
"""
import argparse,hashlib,json,os,pathlib,platform,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parents[1]
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def exe_name(arm):
    return arm+(".exe" if os.name=="nt" else "")
def call(exe,op,path,page,checksum,count,gen=0,extra=()):
    r=subprocess.run([str(x) for x in [exe,op,path,page,checksum,count,gen,*extra]],capture_output=True,text=True,timeout=30)
    return {"rc":r.returncode,"stderr":r.stderr.strip()}
def write_json(path,value):
    path.write_text(json.dumps(value,indent=2)+"\n")
def produce(bins,out,upstream,patches):
    out.mkdir(parents=True,exist_ok=False)
    binary=out/"bin";binary.mkdir();data=out/"data";data.mkdir()
    for arm in ("official","patched"):
        shutil.copy2(bins[arm],binary/exe_name(arm))
    shutil.copyfile(ROOT/"benchmarks/lmdb-qualification/upstream/1.0.3/LICENSE",out/"LMDB-LICENSE")
    shutil.copyfile(ROOT/"LICENSE",out/"PLYBYTE-LICENSE")
    report={"platform":platform.platform(),"machine":platform.machine(),"upstream":upstream,"patches":patches,"files":{}}
    count=64
    with tempfile.TemporaryDirectory(prefix="p6-exchange-producer-") as td:
        scratch=pathlib.Path(td)
        for page in (4096,16384):
            for checksum in (0,1):
                for arm in ("official","patched"):
                    tag=f"{arm}-p{page}-sum{checksum}"
                    db=scratch/(tag+".db")
                    r=call(bins[arm],"create",db,page,checksum,count)
                    if r["rc"]:raise RuntimeError((tag,r))
                    for consumer in ("official","patched"):
                        r=call(bins[consumer],"verify",db,page,checksum,count)
                        if r["rc"]:raise RuntimeError((tag,consumer,r))
                    dest=data/db.name;shutil.copyfile(db,dest)
                    report["files"][dest.name]={"arm":arm,"page":page,"checksum":checksum,"count":count,"copy":"source","sha256":sha(dest),"bytes":dest.stat().st_size}
                    if arm=="official":
                        # The corrected implementation compacts a pristine
                        # official file; original upstream then consumes it.
                        compact=scratch/(tag+"-patched-compact.db")
                        r=call(bins["patched"],"copy",db,page,checksum,count,extra=(compact,1))
                        if r["rc"]:raise RuntimeError((tag,"compact",r))
                        for consumer in ("official","patched"):
                            r=call(bins[consumer],"verify",compact,page,checksum,count)
                            if r["rc"]:raise RuntimeError((tag,consumer,r))
                        dest=data/compact.name;shutil.copyfile(compact,dest)
                        report["files"][dest.name]={"arm":"patched","page":page,"checksum":checksum,"count":count,"copy":"compacted-official","sha256":sha(dest),"bytes":dest.stat().st_size}
                    write_json(out/"manifest.json",report)
    assert len(report["files"])==12
    print(f"exported {len(report['files'])} verified native files")
def consume(root,local,output):
    sources=sorted(root.glob("exchange-data-*"))
    assert len(sources)==6, [p.name for p in sources]
    own=root/("exchange-data-"+local)
    base=json.loads((own/"manifest.json").read_text())
    bins={arm:own/"bin"/exe_name(arm) for arm in ("official","patched")}
    for p in bins.values():
        assert p.is_file(),p
        if os.name!="nt":p.chmod(0o755)
    rows=[]
    report={"consumer":local,"platform":platform.platform(),"machine":platform.machine(),"upstream":base["upstream"],"patches":base["patches"],"rows":rows}
    def record(source,file,arm,op,r,gen):
        rows.append({"producer":source,"file":file,"arm":arm,"operation":op,"gen":gen,**r})
        write_json(output,report)
        if r["rc"]:raise RuntimeError(rows[-1])
    for source in sources:
        manifest=json.loads((source/"manifest.json").read_text())
        assert manifest["upstream"]==base["upstream"] and manifest["patches"]==base["patches"]
        assert len(manifest["files"])==12
        for name,meta in sorted(manifest["files"].items()):
            original=source/"data"/name
            assert original.stat().st_size==meta["bytes"] and sha(original)==meta["sha256"],name
            page,checksum,count=(meta[k] for k in ("page","checksum","count"))
            with tempfile.TemporaryDirectory(prefix="p6-exchange-consumer-") as td:
                db=pathlib.Path(td)/"consumer.db";shutil.copyfile(original,db)
                for arm in ("official","patched"):
                    record(source.name,name,arm,"readonly",call(bins[arm],"verify",db,page,checksum,count),0)
                assert sha(db)==meta["sha256"],"read-only source changed"
                for gen,writer in ((1,"official"),(2,"patched")):
                    record(source.name,name,writer,"durable-edit",call(bins[writer],"edit",db,page,checksum,count,gen),gen)
                    for arm in ("official","patched"):
                        record(source.name,name,arm,"verify-edit",call(bins[arm],"verify",db,page,checksum,count,gen),gen)
    report["complete"]=True;report["total"]=len(rows);write_json(output,report)
    print(f"{len(rows)} cross-platform access/edit checks")
def main():
    p=argparse.ArgumentParser();p.add_argument("--root",type=pathlib.Path,required=True);p.add_argument("--local",required=True);p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
    consume(a.root.resolve(),a.local,a.output)
if __name__=="__main__":main()
