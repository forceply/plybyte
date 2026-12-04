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
        r["backup"]=call("backup",db,0,backup)
        r["verify_backup"]=call("verify",backup)
        r["compact"]=call("compact",db,0,compact)
        r["verify_compact"]=call("verify",compact,check=False)
        if checksum=="off":assert r["verify_compact"]["exit"]==0
        elif r["verify_compact"]["exit"]:
            assert "MDB_BAD_CHECKSUM" in r["verify_compact"]["stderr"]
            r["known_native_compact_regression"]=True
        r["bytes"]=db.stat().st_size;r["backup_bytes"]=backup.stat().st_size;r["compact_bytes"]=compact.stat().st_size
        rows.append(r);(out/"report.json").write_text(json.dumps(rows,indent=2))
        for p in scratch.iterdir():p.unlink()
shutil.rmtree(scratch)
