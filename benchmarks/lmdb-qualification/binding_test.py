#!/usr/bin/env python3
"""Binding comparisons and mixed-library lock tests in private scratch only."""
import json,pathlib,shutil,statistics,subprocess,sys,select
from run import call,exe,run,sha
root=pathlib.Path(sys.argv[1]).resolve();fixture=pathlib.Path(sys.argv[2]).resolve()
binaries=pathlib.Path(sys.argv[3]).resolve();out=pathlib.Path(sys.argv[4]).resolve()
out.mkdir(parents=True,exist_ok=False);scratch=out/"scratch";scratch.mkdir()
reports={}
def hold_test(cmd,other):
    p=subprocess.Popen([str(x) for x in cmd],stdout=subprocess.PIPE,stderr=subprocess.PIPE,stdin=subprocess.PIPE,text=True)
    lines=[]
    try:
        # Communicate with a bounded, explicitly ready read transaction.
        # Text buffering may hide lines from select; readiness file is not needed:
        # child outputs READY last and flushes. Use nonblocking FD byte reads.
        import os,time
        fd=p.stdout.fileno();deadline=time.monotonic()+15;buf=b""
        while b"READY\n" not in buf and time.monotonic()<deadline:
            ready,_,_=select.select([fd],[],[],max(0,deadline-time.monotonic()))
            if not ready:break
            chunk=os.read(fd,65536)
            if not chunk:break
            buf+=chunk
        if b"READY\n" not in buf:
            return {"holder_failed":True,"stdout":buf.decode(errors="replace"),"exit":p.poll()}
        result=run(other,timeout=15,check=False)
        p.stdin.write("x");p.stdin.flush()
        _,err=p.communicate(timeout=15)
        return {"other":result,"holder_exit":p.returncode,"holder_stdout":buf.decode(errors="replace"),"holder_stderr":err}
    finally:
        if p.poll() is None:p.kill();p.wait()
variants=[("heed","0.9.37"),("heed3","1.0.3")]
if (root/"heed3-official").exists():variants.append(("heed3-official","1.0.3"))
for ver,official in variants:
    rust=root/ver;native=exe(binaries,official);row={}
    db=scratch/("binding-"+ver+".pbtest")
    args=[fixture/"headers.bin"]
    row["create"]=run([rust,"create",db,*args])
    if ver=="heed3-official":
        version=json.loads(row["create"]["stdout"].splitlines()[0])
        assert (version["major"],version["minor"],version["patch"])==(1,0,3)
    row["typed"]=[];row["raw"]=[]
    for i in range(5):
        for mode in (["typed","raw"] if i%2==0 else ["raw","typed"]):
            row[mode].append(run([rust,mode,db,*args]))
    copy=scratch/(ver+"-official-read.pbtest");shutil.copyfile(db,copy)
    row["official_on_binding_data"]=call(native,"header-read",copy,fixture,"split-dup",check=False)
    db2=scratch/("c-release-"+ver+".pbtest")
    row["official_create"]=call(native,"header-build",db2,fixture,"split-dup",0 if official.startswith("0.") else 4096,1)
    copy=scratch/(ver+"-binding-read.pbtest");shutil.copyfile(db2,copy)
    row["binding_on_official_data"]=run([rust,"typed",copy,*args],check=False)
    row["official_holds_binding_opens"]=hold_test([native,"hold",db2,fixture,"split-dup"],[rust,"typed",db2,*args])
    row["binding_holds_official_opens"]=hold_test([rust,"hold",db,*args],[native,"header-read",db,fixture,"split-dup"])
    reports[ver]=row
    (out/"bindings.json").write_text(json.dumps(reports,indent=2))
shutil.rmtree(scratch)
