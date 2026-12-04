#!/usr/bin/env python3
"""Controlled native checksum screen. Retain expected compact-copy failure."""
import json,os,pathlib,shutil,sys
from run import run,exe,sha
binaries,fixture,out=map(lambda p:pathlib.Path(p).resolve(),sys.argv[1:4])
out.mkdir();scratch=out/"scratch";scratch.mkdir()
b=exe(binaries,"1.0.3")
rows=[]
for pair in range(3):
    for checksum in (["off","crc32c"] if pair%2==0 else ["crc32c","off"]):
        env={**os.environ,"PLYBYTE_LAB_CHECKSUM":checksum}
        db=scratch/"db";backup=scratch/"backup";compact=scratch/"compact"
        def call(mode,path,*args,check=True):
            return run([b,mode,path,fixture,"split-list",*args],timeout=1200,check=check,env=env)
        r={"pair":pair,"checksum":checksum}
        r["build"]=call("build",db,4096,1)
        r["read"]=call("read-bench",db)
        for kind in ["header","annotation"]:
            r["edit_"+kind]=call("patch-"+kind,db,0,31)
            r["verify_"+kind]=call("verify-"+kind,db)
            call("reset-"+kind,db)
        r["edit_both"]=call("patch",db,0,30)
        r["verify"]=call("verify",db)
        # Native 1.0.3 checksummed copy has independently reproduced
        # marker-loss/BAD_CHECKSUM and occasional EINVAL failures. Preserve
        # raw evidence; checksum-off is required and no unknown error passes.
        for mode,path in (("backup",backup),("compact",compact)):
            result=call(mode,db,0,path,check=False)
            r[mode]=result
            if result["exit"]:
                if checksum=="off" or "Invalid argument" not in result["stderr"] or "mdb_env_copy2" not in result["stderr"]:
                    raise RuntimeError(json.dumps(result))
                r[mode+"_known_native_copy_failure"]="EINVAL"
                r["verify_"+mode]=None
            else:
                verified=call("verify",path,check=False);r["verify_"+mode]=verified
                if verified["exit"]:
                    if checksum=="off" or "MDB_BAD_CHECKSUM" not in verified["stderr"]:
                        raise RuntimeError(json.dumps(verified))
                    r[mode+"_known_native_copy_failure"]="MDB_BAD_CHECKSUM"
            r[mode+"_bytes"]=path.stat().st_size if path.exists() else None
        r["bytes"]=db.stat().st_size
        rows.append(r);(out/"report.json").write_text(json.dumps(rows,indent=2))
        for p in scratch.iterdir():p.unlink()
shutil.rmtree(scratch)
