#!/usr/bin/env python3
"""Physical data-only exchange for annotated adaptive block fixture. CRC32C is opt-in diagnostic only."""
import json,os,pathlib,shutil,sys
from run import run,sha,PLATFORMS
mode=sys.argv[1]
binaries,fixture,out=map(lambda x:pathlib.Path(x).resolve(),sys.argv[2:5])
out.mkdir(parents=True,exist_ok=False);tmp=out/"scratch";tmp.mkdir()
b=binaries/("adaptive-1.0.3"+(".exe" if os.name=="nt" else ""))
if os.name!="nt":b.chmod(0o755)
env={**os.environ,"PLYBYTE_LAB_MAP_MIB":"128","PLYBYTE_ADAPTIVE_CONFIG":"block8-1024","PLYBYTE_REPRESENTATIVE":"1"}
def probe(checksum,op,*args):
    return run([b,op,*args],timeout=900,env={**env,"PLYBYTE_LAB_CHECKSUM":checksum})
def check(checksum,db,deleted=False):
    return probe(checksum,"verify-deleted" if deleted else "verify",db,fixture,0)
def backup_fallback(checksum,file,dst,deleted,r):
    # All probe subprocesses have exited, so no environment or writer is live.
    # Never use a filesystem copy for a concurrent writable database.
    r["backup_fallback"]=run([b,"backup",file,fixture,0,dst],check=False,timeout=900,env={**env,"PLYBYTE_LAB_CHECKSUM":checksum})
    if r["backup_fallback"]["exit"]:
        dst.unlink(missing_ok=True)
        original_hash=sha(file)
        shutil.copyfile(file,dst)
        assert sha(dst)==original_hash==sha(file)
        r["closed_environment_copy"]={"sha256":original_hash,"bytes":dst.stat().st_size}
    r["verify_backup_fallback"]=check(checksum,dst,deleted)
report={}
checksum_mode=os.environ.get("PLYBYTE_REPRESENTATIVE_CHECKSUM","off")
assert checksum_mode in ("off","crc32c"),checksum_mode
for checksum in [checksum_mode]:
    if mode=="produce":
        file=tmp/(checksum+".pbtest");dst=out/file.name
        r={"build":probe(checksum,"build",file,fixture,4096)}
        r["verify"]=check(checksum,file)
        r["compact"]=probe(checksum,"compact",file,fixture,0,dst)
        r["verify_compact"]=run([b,"verify",dst,fixture,0],check=False,timeout=900,env={**env,"PLYBYTE_LAB_CHECKSUM":checksum})
        if r["verify_compact"]["exit"]:
            assert checksum=="crc32c" and "MDB_BAD_CHECKSUM" in r["verify_compact"]["stderr"]
            # Preserve the known upstream regression; never publish its output.
            dst.unlink()
            backup_fallback(checksum,file,dst,False,r)

        r["sha256"]=sha(dst);r["bytes"]=dst.stat().st_size
        if os.name!="nt":
            sealed=tmp/("sealed-"+checksum);sealed.mkdir();file=sealed/"db.pbtest";shutil.copyfile(dst,file)
            file.chmod(0o444);sealed.chmod(0o555)
            try:
                r["nonwritable_default"]=run([b,"verify",file,fixture,0],check=False,timeout=900,env={**env,"PLYBYTE_LAB_CHECKSUM":checksum})
                r["nonwritable_immutable"]=run([b,"verify",file,fixture,0],timeout=900,env={**env,"PLYBYTE_LAB_CHECKSUM":checksum,"PLYBYTE_LAB_IMMUTABLE":"1"})
                assert sha(file)==r["sha256"]
            finally:sealed.chmod(0o755);file.chmod(0o644)
        else:r["nonwritable_directory"]="Windows ACL test not yet included"
        report[checksum]=r
    elif mode=="consume":
        source=pathlib.Path(sys.argv[5]).resolve()
        for platform in PLATFORMS:
            d=source/("representative-producer-"+platform)
            expected=json.loads((d/"report.json").read_text())[checksum]
            file=tmp/(platform+"-"+checksum+".pbtest")
            shutil.copyfile(d/(checksum+".pbtest"),file)
            assert sha(file)==expected["sha256"]
            r={"read":check(checksum,file)}
            assert sha(file)==expected["sha256"]
            r["readonly_unchanged"]=True
            r["edit"]=probe(checksum,"delete",file,fixture,0)
            r["verify_deleted"]=check(checksum,file,True)
            target=out/platform;target.mkdir(exist_ok=True)
            dest=target/(checksum+".pbtest")
            r["compact"]=probe(checksum,"compact",file,fixture,0,dest)
            r["verify_compact"]=run([b,"verify-deleted",dest,fixture,0],check=False,timeout=900,env={**env,"PLYBYTE_LAB_CHECKSUM":checksum})
            if r["verify_compact"]["exit"]:
                assert checksum=="crc32c" and "MDB_BAD_CHECKSUM" in r["verify_compact"]["stderr"]
                dest.unlink()
                backup_fallback(checksum,file,dest,True,r)

            r["sha256"]=sha(dest);report.setdefault(platform,{})[checksum]=r
    elif mode=="return":
        source=pathlib.Path(sys.argv[5]).resolve();producer=sys.argv[6]
        for platform in PLATFORMS:
            d=source/("representative-consumer-"+platform)
            expected=json.loads((d/"report.json").read_text())[producer][checksum]
            file=d/producer/(checksum+".pbtest")
            assert sha(file)==expected["sha256"]
            report.setdefault(platform,{})[checksum]=check(checksum,file,True)
    else:raise ValueError(mode)
    (out/"report.json").write_text(json.dumps(report,indent=2))
shutil.rmtree(tmp)
