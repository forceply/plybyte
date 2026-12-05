#!/usr/bin/env python3
"""Build verified controls and independent patch arms; retain every outcome."""
import argparse, hashlib, json, mmap, os, pathlib, platform, shutil, subprocess, tempfile
from concurrent.futures import ThreadPoolExecutor
from lifecycle import exercise
from interchange import produce
HERE=pathlib.Path(__file__).resolve().parent
QUAL=HERE.parents[1]/"benchmarks/lmdb-qualification"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def run(args, **kw):
    return subprocess.run([str(x) for x in args], text=True, capture_output=True, timeout=30, **kw)
def main():
    p=argparse.ArgumentParser()
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--check-only",action="store_true",help="Check exact source provenance and patch applicability without building")
    p.add_argument("--exchange-out",type=pathlib.Path,help="Build and export independently verified official/patched exchange fixtures instead of local matrix")
    p.add_argument("--asan-patched",action="store_true",help="Run the full matrix with ASan/LSan on the patched arm; Linux only")
    a=p.parse_args()
    if a.asan_patched:
        if platform.system()!="Linux" or a.exchange_out or a.check_only:
            p.error("--asan-patched requires the Linux local qualification matrix")
        os.environ["ASAN_OPTIONS"]="detect_leaks=1:halt_on_error=1"

    manifest=json.loads((QUAL/"upstream.json").read_text())["1.0.3"]
    source=QUAL/"upstream/1.0.3"
    sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
    for name,digest in manifest["files"].items():
        if sha(source/name)!=digest:raise RuntimeError("source hash mismatch: "+name)
    rows=[]
    report={"upstream":manifest["revision"],"platform":platform.platform(),"machine":platform.machine(),"patches":{p.name:sha(p) for p in PATCHES},"sanitized_patched_arm":a.asan_patched,"rows":rows}
    def save():
        a.output.parent.mkdir(parents=True,exist_ok=True)
        a.output.write_text(json.dumps(report,indent=2)+"\n")
    save()
    with tempfile.TemporaryDirectory(prefix="plybyte-p6-") as td:
        root=pathlib.Path(td)
        bins={}
        arms=(("official",[]),("marker",PATCHES[:1]),("patched",PATCHES))
        if a.exchange_out: arms=(arms[0],arms[2])
        for kind,patches in arms:
            tree=root/kind/"libraries/liblmdb";shutil.copytree(source,tree)
            for patch in patches:
                for mode in ("--check","--apply"):
                    subprocess.run(["git","-c","core.autocrlf=false","apply",mode,"-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
            if a.check_only: continue
            if not shutil.which("cmake") and os.name!="nt":
                exe=root/kind/"probe"
                cmd=[os.environ.get("CC","cc"),"-O2","-I"+str(tree),HERE/"checksum_matrix.c",tree/"mdb.c",tree/"midl.c",tree/"module.c","-lpthread","-ldl","-o",exe]
                if a.asan_patched and kind=="patched":cmd[1:1]=["-g","-fsanitize=address","-fno-omit-frame-pointer","-no-pie"]
                subprocess.run([str(x) for x in cmd],check=True)
                bins[kind]=exe
                continue
            build=root/kind/"build"
            cmd=["cmake","-S",str(HERE),"-B",str(build),"-DCMAKE_BUILD_TYPE=Release",f"-DLMDB_SRC={tree}"]
            if a.asan_patched and kind=="patched":
                cmd+=["-DCMAKE_C_FLAGS=-g -fsanitize=address -fno-omit-frame-pointer","-DCMAKE_EXE_LINKER_FLAGS=-fsanitize=address -no-pie"]
            if os.name=="nt":cmd+=["-A","ARM64" if platform.machine().lower() in ("arm64","aarch64") else "x64"]
            subprocess.run(cmd,check=True)
            subprocess.run(["cmake","--build",str(build),"--config","Release","--parallel","2"],check=True)
            exe=list(build.rglob("checksum_matrix"+(".exe" if os.name=="nt" else "")))
            assert len(exe)==1,exe
            bins[kind]=exe[0]
        if a.check_only:
            print("source hashes and ordered patch application verified");return
        if a.exchange_out:
            produce(bins,a.exchange_out,report["upstream"],report["patches"])
            return
        for page in (1024,4096,16384):
          for n in (0,256):
           for checksum in (0,1):
            for producer in bins:
             with tempfile.TemporaryDirectory(dir=root) as case:
                path=pathlib.Path(case)
                def record(kind,op,file,rc,stderr,expected,**extra):
                    passed=(rc==0 if expected=="ok" else rc!=0 and expected.lower() in stderr.lower()) and not any(x in stderr for x in ("AddressSanitizer","LeakSanitizer"))
                    rows.append(dict(page=page,count=n,checksum=checksum,producer=producer,consumer=kind,operation=op,file=file.name,rc=rc,stderr=stderr.strip(),expected=expected,passed=passed,**extra))
                    save();return passed
                def call(kind,op,file,gen=0,extra=(),expected="ok",sum_override=None):
                    result=run([bins[kind],op,file,page,checksum if sum_override is None else sum_override,n,gen,*extra])
                    details={"callback":checksum if sum_override is None else sum_override}
                    if op=="copy":
                        details.update(destination=extra[0].name,compact=bool(extra[1]))
                        # Only classify specific errors on older controls; patched
                        # failures are always unexpected. Mapping granularity is
                        # OS-specific (e.g. 16 KiB on Apple ARM).
                        if kind!="patched" and checksum and not extra[1] and (2*page)%mmap.ALLOCATIONGRANULARITY and result.returncode:
                            for known in ("Invalid argument","Invalid address","The parameter is incorrect"):
                                if known.lower() in result.stderr.lower():
                                    expected=known
                                    details["known_control"]="unaligned remapped copy offset"
                                    break
                        # Controls may fail on direct-I/O filesystems before the marker is read.
                        if kind!="patched" and checksum and extra[1] and n and result.returncode:
                            for known in ("Invalid argument","Invalid address"):
                                if known.lower() in result.stderr.lower():
                                    expected=known
                                    details["known_control"]="unaligned direct copy output"
                                    break
                    return record(kind,op,file,result.returncode,result.stderr,expected,**details),result.returncode
                db=path/"source"
                ok,_=call(producer,"create",db)
                if not ok: continue
                # Keep 16-page logical chunks, but the patched native
                # view aligns to the real OS allocation granularity.
                # Original controls must retain their expected alignment
                # failure; patched read access is required, not skipped.
                small_remap=bool(checksum and n and (16*page)%mmap.ALLOCATIONGRANULARITY)
                if small_remap:
                    for consumer in bins:
                        result=run([bins[consumer],"verify",db,page,checksum,n,0])
                        if consumer=="patched":
                            record(consumer,"aligned-remap-verify",db,result.returncode,result.stderr,"ok")
                        else:
                            expected="1132" if os.name=="nt" else "Invalid argument"
                            record(consumer,"unsupported-remap-control",db,result.returncode,result.stderr,expected)
                    report.setdefault("unsupported_control_configs",[]).append(dict(page=page,count=n,checksum=checksum,producer=producer))
                    save()
                    # Only the patched engine supports reads/edits of this
                    # configuration. Copy and round-trip every source,
                    # including those created by the original controls.
                    for compact in (0,1):
                        target=path/("aligned-compact" if compact else "aligned-ordinary")
                        ok,rc=call("patched","copy",db,extra=(target,compact))
                        if not ok or rc:continue
                        if not call("patched","verify",target)[0]:continue
                        if not call("patched","edit",target,gen=1)[0]:continue
                        call("patched","verify",target,gen=1)
                        second=path/("aligned-second-"+str(compact))
                        if call("patched","copy",target,gen=1,extra=(second,1))[0]:
                            call("patched","verify",second,gen=1)
                    call("patched","verify",db)
                    continue
                for consumer in bins: call(consumer,"verify",db)
                for copy_mode in (0,1):
                    target=path/("compact" if copy_mode else "ordinary")
                    ok,rc=call(producer,"copy",db,extra=(target,copy_mode))
                    if not ok or rc: continue
                    expect="MDB_BAD_CHECKSUM" if copy_mode and checksum and producer=="official" else "ok"
                    verifies=[call(consumer,"verify",target,expected=expect)[0] for consumer in bins]
                    if expect!="ok" or not all(verifies):continue
                    other="patched" if producer!="patched" else "official"
                    ok,_=call(other,"edit",target,gen=1)
                    if not ok:continue
                    call(producer,"verify",target,gen=1)
                    if copy_mode:
                        second=path/"second"
                        ok,_=call("patched","copy",target,gen=1,extra=(second,1))
                        if ok:
                            for consumer in bins: call(consumer,"verify",second,gen=1)
                call(producer,"verify",db)
                if checksum:
                    call(producer,"empty",db,sum_override=0)
                    call(producer,"verify",db,expected="MDB_BAD_CHECKSUM",sum_override=2)
                    if n:
                        corrupt=path/"corrupt";shutil.copyfile(db,corrupt)
                        pattern=bytes(i*31%256 for i in range(64))
                        content=bytearray(corrupt.read_bytes());pos=content.find(pattern,page*2)
                        if pos>=page*2:
                            content[pos+20]^=1;corrupt.write_bytes(content)
                            call(producer,"verify",corrupt,expected="MDB_BAD_CHECKSUM")
                if n and page==4096 and producer in ("official","patched"):
                    # Hold a full reader snapshot across a committed edit by
                    # the other native implementation, using the same lockfile.
                    other="patched" if producer=="official" else "official"
                    cmd=[str(bins[producer]),"hold",str(db),str(page),str(checksum),str(n),"0"]
                    proc=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
                    try:
                        with ThreadPoolExecutor(1) as pool:
                            future=pool.submit(proc.stdout.readline)
                            try: ready=future.result(timeout=15)
                            except TimeoutError:proc.kill();ready=""
                        if ready.strip()=="READY":
                            call(other,"edit",db,gen=1)
                            _,err=proc.communicate(input="x\n",timeout=15)
                            record(producer,"old-reader",db,proc.returncode,err,"ok")
                            call(producer,"verify",db,gen=1)
                        else:
                            proc.kill();_,err=proc.communicate()
                            record(producer,"old-reader",db,proc.returncode or 1,err,"ok")
                    finally:
                        if proc.poll() is None:proc.kill();proc.wait()
        def lifecycle_record(producer,consumer,operation,file,rc,stderr,expected,**extra):
            passed=(rc==0 if expected=="ok" else rc!=0 and expected.lower() in stderr.lower()) and not any(x in stderr for x in ("AddressSanitizer","LeakSanitizer"))
            rows.append(dict(producer=producer,consumer=consumer,operation=operation,file=file.name,rc=rc,stderr=stderr.strip(),expected=expected,passed=passed,**extra))
            save();return passed
        exercise(bins,root,lifecycle_record,run)
    failures=[r for r in rows if not r["passed"]]
    report["failed"]=len(failures);report["total"]=len(rows);save()
    print(f"checked {len(rows)} operations, {len(failures)} unexpected outcomes")
    for row in failures[:10]:print(json.dumps(row))
    if failures:raise SystemExit(1)
if __name__=="__main__": main()
