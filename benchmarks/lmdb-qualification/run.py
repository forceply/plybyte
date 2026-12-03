#!/usr/bin/env python3
"""Official-release native probes. Artifacts contain data files, never lock files."""
import argparse,hashlib,json,os,pathlib,platform,shutil,subprocess,sys,time,urllib.request
HERE=pathlib.Path(__file__).resolve().parent
VERS=json.loads((HERE/"upstream.json").read_text())
PLATFORMS=["linux-x64","linux-arm64","mac-arm64","mac-x64","win-x64","win-arm64"]
CONFIGS=[("0.9.37",0),("1.0.3",4096),("1.0.3",16384)]
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def exe(root,version):
    p=root/("probe-"+version+(".exe" if os.name=="nt" else ""))
    if os.name!="nt":p.chmod(0o755)
    return p.resolve()
def run(cmd,timeout=180,check=True,env=None):
    start=time.perf_counter_ns()
    p=subprocess.run([str(x) for x in cmd],capture_output=True,text=True,errors="replace",timeout=timeout,env=env)
    result={"exit":p.returncode,"elapsed_ns":time.perf_counter_ns()-start,"stdout":p.stdout,"stderr":p.stderr}
    if check and p.returncode:raise RuntimeError(json.dumps(result))
    return result
def call(b,mode,file,fixture,layout,page=0,*args,check=True,timeout=300):
    return run([b,mode,file,fixture,layout,page,*args],timeout,check)
def metadata(result):
    return [json.loads(l) for l in result["stdout"].splitlines() if l.startswith("{")]
def build(out):
    out.mkdir(parents=True,exist_ok=False)
    scratch=out/"build";scratch.mkdir()
    for v,m in VERS.items():
        src=scratch/v;src.mkdir()
        for f,h in m["files"].items():
            source=HERE/"upstream"/v/f
            data=source.read_bytes()
            assert hashlib.sha256(data).hexdigest()==h,(v,f,"source hash")
            (src/f).write_bytes(data)
        bdir=scratch/("cmake-"+v)
        configure=["cmake","-S",HERE,"-B",bdir,"-DCMAKE_BUILD_TYPE=Release",f"-DLMDB_SRC={src.resolve()}"]
        if os.name=="nt":
            configure += ["-A","ARM64" if platform.machine().lower() in ("arm64","aarch64") else "x64"]
        subprocess.run([str(x) for x in configure],check=True)
        subprocess.run(["cmake","--build",str(bdir),"--config","Release","--parallel","2"],check=True)
        built=list(bdir.rglob("native_probe"+(".exe" if os.name=="nt" else "")))
        assert len(built)==1,built
        path=out/("probe-"+v+(".exe" if os.name=="nt" else ""))
        shutil.copy2(built[0],path)
        for name in ("adaptive","lifecycle"):
            built_other=list(bdir.rglob(name+"_probe"+(".exe" if os.name=="nt" else "")))
            assert len(built_other)==1
            shutil.copy2(built_other[0],out/(name+"-"+v+(".exe" if os.name=="nt" else "")))
        shutil.copyfile(src/"LICENSE",out/("LICENSE-"+v+".txt"))
    (out/"provenance.json").write_text(json.dumps({"platform":platform.platform(),"machine":platform.machine(),"versions":VERS,"binaries":{p.name:sha(p) for p in out.iterdir() if p.name.startswith(("probe-","adaptive-","lifecycle-"))}},indent=2))
    shutil.rmtree(scratch)
def config_name(v,page):return f"{v}-p{page}"
def produce(binaries,fixture,out):
    out.mkdir(parents=True,exist_ok=False);tmp=out/"scratch";tmp.mkdir()
    report={}
    for v,page in CONFIGS:
        name=config_name(v,page);p=tmp/(name+".pbtest")
        result=call(exe(binaries,v),"build",p,fixture,"split-dup",page,1,check=False)
        report[name]={"build":result}
        if result["exit"]==0:
            report[name]["verify"]=call(exe(binaries,v),"verify",p,fixture,"split-dup",check=False)
            if report[name]["verify"]["exit"]==0:
                dest=out/p.name;shutil.copyfile(p,dest);report[name]["sha256"]=sha(dest);report[name]["bytes"]=dest.stat().st_size
        # Failed creation is evidence, not a portability claim.
    (out/"producer.json").write_text(json.dumps(report,indent=2))
    shutil.rmtree(tmp)
    if not any("sha256" in row for row in report.values()):raise RuntimeError("no verified producer")
def consume(binaries,fixture,producers,out):
    out.mkdir(parents=True,exist_ok=False);tmp=out/"scratch";tmp.mkdir()
    report={}
    for producer in PLATFORMS:
        root=producers/("producer-"+producer)
        if not (root/"producer.json").exists():
            report[producer]={"missing_producer":True};continue
        manifest=json.loads((root/"producer.json").read_text());report[producer]={}
        for v,page in CONFIGS:
            name=config_name(v,page);r=manifest[name];source=root/(name+".pbtest")
            row={};report[producer][name]=row
            if not source.exists():
                row["producer_unavailable"]=r;continue
            assert sha(source)==r["sha256"]
            copy=tmp/(producer+"-"+source.name)
            shutil.copyfile(source,copy);before=sha(copy)
            row["readonly"]=call(exe(binaries,v),"verify",copy,fixture,"split-dup",check=False)
            row["readonly_data_unchanged"]=sha(copy)==before
            row["lock_created"]=pathlib.Path(str(copy)+"-lock").exists()
            if row["readonly"]["exit"] or not row["readonly_data_unchanged"]:continue
            row["write"]=call(exe(binaries,v),"patch",copy,fixture,"split-dup",0,1,check=False)
            if row["write"]["exit"]:continue
            row["modified_verify"]=call(exe(binaries,v),"verify-patched",copy,fixture,"split-dup",check=False)
            if row["modified_verify"]["exit"]==0:
                dest=out/producer;dest.mkdir(exist_ok=True)
                shutil.copyfile(copy,dest/source.name);row["modified_sha256"]=sha(dest/source.name)
    (out/"consumer.json").write_text(json.dumps(report,indent=2))
    shutil.rmtree(tmp)
def returned(binaries,fixture,consumers,producer,out):
    out.mkdir(parents=True,exist_ok=False);tmp=out/"scratch";tmp.mkdir()
    report={}
    for consumer in PLATFORMS:
        root=consumers/("consumer-"+consumer);m=root/"consumer.json"
        if not m.exists():report[consumer]={"missing_consumer":True};continue
        manifest=json.loads(m.read_text());report[consumer]={}
        for v,page in CONFIGS:
            name=config_name(v,page);src=root/producer/(name+".pbtest")
            row=manifest.get(producer,{}).get(name,{})
            if not src.exists():report[consumer][name]={"not_returned":True};continue
            assert sha(src)==row["modified_sha256"]
            p=tmp/(consumer+"-"+src.name);shutil.copyfile(src,p)
            report[consumer][name]=call(exe(binaries,v),"verify-patched",p,fixture,"split-dup",check=False)
    (out/"roundtrip.json").write_text(json.dumps(report,indent=2));shutil.rmtree(tmp)
def screen(binaries,fixture,out):
    out.mkdir(parents=True,exist_ok=False);tmp=out/"scratch";tmp.mkdir()
    report=[]
    # Isolate page-size, layout, posting and loading changes.
    configurations=[("0.9.37",0,"mono-flat",0),("0.9.37",0,"mono-flat",1),
                    ("0.9.37",0,"split-flat",1),("0.9.37",0,"split-dup",1),("0.9.37",0,"split-list",1)]
    configurations += [("1.0.3",p,"split-dup",1) for p in (4096,8192,16384,32768,65536)]
    configurations += [("1.0.3",4096,l,a) for l,a in (("mono-flat",0),("mono-flat",1),("split-flat",1),("split-list",1))]
    for pair in range(3):
        order=configurations if pair%2==0 else configurations[::-1]
        for version,page,layout,append in order:
            b=exe(binaries,version);p=tmp/"db.pbtest";compact=tmp/"compact.pbtest"
            row={"pair":pair,"version":version,"page":page,"layout":layout,"append":append}
            row["build"]=call(b,"build",p,fixture,layout,page,append,check=False,timeout=900)
            if row["build"]["exit"]==0:
                row["verify"]=call(b,"verify",p,fixture,layout,timeout=900)
                row["original_bytes"]=p.stat().st_size
                if layout in ("mono-flat","split-flat","split-dup") and append and page in (0,4096):
                    for kind in ("header","annotation"):
                        row["edit_"+kind]=call(b,"patch-"+kind,p,fixture,layout,0,31)
                        row["verify_"+kind]=call(b,"verify-"+kind,p,fixture,layout,timeout=900)
                        # Restore exactly the original one-record partition.
                        call(b,"reset-"+kind,p,fixture,layout,0,1)
                        call(b,"verify",p,fixture,layout,timeout=900)
                row["edit"]=call(b,"patch",p,fixture,layout,0,31)
                row["verify_patched"]=call(b,"verify-patched",p,fixture,layout,timeout=900)
                row["postedit_bytes"]=p.stat().st_size
                row["compact"]=call(b,"compact",p,fixture,layout,0,compact,timeout=900)
                row["compacted_bytes"]=compact.stat().st_size
                row["verify_compact"]=call(b,"verify-patched",compact,fixture,layout,timeout=900)
            report.append(row)
            (out/"screen.json").write_text(json.dumps(report,indent=2))
            print(pair,version,page,layout,append,row["build"]["exit"],row.get("compacted_bytes"),flush=True)
            for file in list(tmp.iterdir()):
                assert file.name in ("db.pbtest","db.pbtest-lock","compact.pbtest","compact.pbtest-lock")
                file.unlink()
    shutil.rmtree(tmp)
    assert all(r.get("verify_compact",{}).get("exit")==0 for r in report)
def adaptive_screen(binaries,fixture,out):
    out.mkdir(parents=True,exist_ok=False);tmp=out/"scratch";tmp.mkdir()
    report=[]
    for i in range(3):
        configurations=[("0.9.37","dup8-256"),("1.0.3","dup8-256"),("1.0.3","packed8-256"),("1.0.3","packed32-1024"),("1.0.3","block8-1024")]
        for v,config in (configurations if i%2==0 else reversed(configurations)):
            env={**os.environ,"PLYBYTE_ADAPTIVE_CONFIG":config}
            b=(binaries/("adaptive-"+v+(".exe" if os.name=="nt" else ""))).resolve()
            if os.name!="nt":b.chmod(0o755)
            p=tmp/"db.pbtest";compact=tmp/"compact.pbtest"
            page=0 if v.startswith("0.") else 4096
            row={"pair":i,"version":v,"page":page,"layout":"adaptive","config":config}
            row["build"]=run([b,"build",p,fixture,page],timeout=1200,env=env)
            row["verify"]=run([b,"verify",p,fixture,0],timeout=1200,env=env)
            row["original_bytes"]=p.stat().st_size
            row["edit"]=run([b,"edit",p,fixture,0],timeout=1200,env=env)
            row["verify_restored"]=run([b,"verify",p,fixture,0],timeout=1200,env=env)
            row["postedit_bytes"]=p.stat().st_size
            row["compact"]=run([b,"compact",p,fixture,0,compact],timeout=1200,env=env)
            row["compacted_bytes"]=compact.stat().st_size
            row["verify_compact"]=run([b,"verify",compact,fixture,0],timeout=1200,env=env)
            report.append(row);(out/"adaptive.json").write_text(json.dumps(report,indent=2))
            print(i,v,config,row["compacted_bytes"],flush=True)
            for f in tmp.iterdir():f.unlink()
    shutil.rmtree(tmp)
def main():
    p=argparse.ArgumentParser();p.add_argument("mode",choices=["build","produce","consume","return","screen","adaptive"]);p.add_argument("paths",nargs="+")
    a=p.parse_args();paths=[pathlib.Path(x).resolve() for x in a.paths]
    if a.mode=="build":build(*paths)
    elif a.mode=="produce":produce(*paths)
    elif a.mode=="consume":consume(*paths)
    elif a.mode=="return":returned(paths[0],paths[1],paths[2],a.paths[3],paths[4])
    elif a.mode=="adaptive":adaptive_screen(*paths)
    else:screen(*paths)
if __name__=="__main__":main()
