#!/usr/bin/env python3
"""Disposable official-generation fault probes; no shared-host damage."""
import json,os,pathlib,shutil,subprocess,sys,select,time
from run import run,call,exe,sha
binaries,fixture,out=map(lambda p:pathlib.Path(p).resolve(),sys.argv[1:4])
out.mkdir(parents=True,exist_ok=False);tmp=out/"scratch";tmp.mkdir()
os.environ["PLYBYTE_LAB_MAP_MIB"]="32"
result={}
def start(cmd):
    p=subprocess.Popen([str(x) for x in cmd],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    deadline=time.monotonic()+15;buf=b""
    while b"READY\n" not in buf and time.monotonic()<deadline:
        r,_,_=select.select([p.stdout],[],[],max(0,deadline-time.monotonic()))
        if not r:break
        b=os.read(p.stdout.fileno(),65536)
        if not b:break
        buf+=b
    if b"READY\n" not in buf:
        p.kill();p.wait();raise RuntimeError((p.returncode,buf,p.stderr.read()))
    return p
def kill(p):p.kill();p.wait(timeout=15)
for version in ["0.9.37","1.0.3"]:
    b=(binaries/("lifecycle-"+version)).resolve();b.chmod(0o755)
    a=(binaries/("adaptive-"+version)).resolve();a.chmod(0o755)
    native=exe(binaries,version);page=0 if version.startswith("0.") else 4096
    row={};result[version]=row
    row["pinned"]={}
    for n in [0,1,2,4,8,16]:
        db=tmp/(version+f"-pinned-{n}")
        row["pinned"][str(n)]=run([b,"pinned",db,fixture,n],timeout=120)
    db=tmp/(version+"-mapfull")
    row["mapfull"]=run([b,"mapfull",db,fixture],timeout=120)
    db=tmp/(version+"-crash")
    row["crash_build"]=run([a,"build",db,fixture,page])
    p=start([a,"hold-before",db,fixture,0]);kill(p)
    row["crash_before"]=run([a,"verify",db,fixture,0])
    p=start([a,"hold-after",db,fixture,0]);kill(p)
    row["crash_after"]=run([a,"verify-deleted",db,fixture,0])
    db=tmp/(version+"-concurrent")
    row["concurrent_build"]=call(native,"build",db,fixture,"split-dup",page,1)
    row["concurrent"]={}
    for count in [1,2,4,8,16]:
        holders=[]
        try:
            for _ in range(count):holders.append(start([native,"hold",db,fixture,"split-dup"]))
            r=call(native,"patch",db,fixture,"split-dup",0,20)
            for p in holders:p.stdin.write(b"x");p.stdin.flush()
            codes=[p.wait(timeout=15) for p in holders];assert all(x==0 for x in codes)
            row["concurrent"][str(count)]={"writer":r,"reader_exits":codes}
        finally:
            for p in holders:
                if p.poll() is None:kill(p)
    p=start([native,"hold",db,fixture,"split-dup"]);kill(p)
    row["reader_recovery"]=run([b,"stale",db,fixture])
    row["verified_after_concurrency"]=call(native,"verify",db,fixture,"split-dup")
    (out/"lifecycle.json").write_text(json.dumps(result,indent=2))
# Checksum callback + remapped pages. Corrupt exact known payload locations;
# never mutate an open/mapped file. Corruption tests are bounded subprocesses.
b=binaries/"lifecycle-1.0.3"
check={}
for c in (0,1):
    db=tmp/("checksum-"+str(c))
    check[str(c)]={"build":run([b,"check-build",db,fixture,c]),"read":run([b,"check-read",db,fixture,c]),"bytes":db.stat().st_size}
    raw=db.read_bytes()
    # 8KiB deterministic overflow marker; flip data, not arbitrary pointer.
    marker=bytes((i*29+17)&255 for i in range(512))
    loc=raw.find(marker);assert loc>=0
    header=(fixture/"headers.bin").read_bytes();k=int.from_bytes(header[:4],"little");v=int.from_bytes(header[4:8],"little")
    needle=header[8+k:8+k+v];loc2=raw.find(needle);assert loc2>=0
    for name,off in [("overflow",loc+123),("leaf",loc2+min(12,len(needle)-1))]:
        corrupt=tmp/f"checksum-{c}-{name}";data=bytearray(raw);data[off]^=0x80;corrupt.write_bytes(data)
        r=run([b,"check-read",corrupt,fixture,c],check=False,timeout=15)
        assert r["exit"]!=0
        check[str(c)][name]={"offset":off,"result":r}
        if c:assert "MDB_BAD_CHECKSUM" in r["stderr"] or "checksum" in r["stderr"].lower(),r
    truncated=tmp/("truncated-"+str(c));truncated.write_bytes(raw[:8192])
    check[str(c)]["truncated"]=run([b,"check-read",truncated,fixture,c],check=False,timeout=15)
    assert check[str(c)]["truncated"]["exit"]!=0
result["checksum"]=check
(out/"lifecycle.json").write_text(json.dumps(result,indent=2))
shutil.rmtree(tmp)
