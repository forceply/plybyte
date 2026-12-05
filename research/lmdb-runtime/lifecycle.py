"""Bounded native lifecycle regression tests; never operate on a live user DB."""
import os,pathlib,subprocess,tempfile
from concurrent.futures import ThreadPoolExecutor

def exercise(bins,root,record,run):
    for producer,consumer in (("official","patched"),("patched","official")):
      for checksum in (0,1):
        with tempfile.TemporaryDirectory(dir=root) as tmp:
            path=pathlib.Path(tmp)
            n=256; page=4096
            def invoke(kind,op,file,gen=0,extra=(),expected="ok"):
                r=run([bins[kind],op,file,page,checksum,n,gen,*extra])
                return record(producer,kind,op,file,r.returncode,r.stderr,expected,page=page,count=n,checksum=checksum,phase="lifecycle")
            db=path/"source"
            if not invoke(producer,"create",db):continue
            invoke(consumer,"verify",db)
            invoke(consumer,"reader-limit",db)
            for op,gen in (("crash-before",0),("crash-after",1)):
                cmd=[str(bins[producer]),op,str(db),str(page),str(checksum),str(n),"0"]
                proc=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
                try:
                    with ThreadPoolExecutor(1) as pool:
                        future=pool.submit(proc.stdout.readline)
                        try:ready=future.result(timeout=15)
                        except TimeoutError:proc.kill();ready=""
                    if ready.strip()!="READY":
                        proc.kill();_,err=proc.communicate(timeout=15)
                        record(producer,producer,op,db,1,err,"ok",page=page,count=n,checksum=checksum,phase="lifecycle")
                        continue
                    proc.kill();proc.communicate(timeout=15)
                    record(producer,producer,op,db,0,"","ok",page=page,count=n,checksum=checksum,phase="lifecycle",killed=True)
                    invoke(consumer,"verify",db,gen=gen)
                finally:
                    if proc.poll() is None:proc.kill();proc.wait()
            # Restore gen 0; map exhaustion must not publish the named DB.
            invoke(consumer,"edit",db)
            invoke(producer,"map-limit",db)
            invoke(consumer,"verify",db)
            if os.name!="nt" and pathlib.Path("/dev/full").exists():
                invoke(producer,"copy-fault",db)
                invoke(consumer,"verify",db)
            # A truly empty main DB, unlike the earlier named-empty case.
            empty=path/"empty"
            invoke(producer,"create-empty",empty)
            invoke(consumer,"verify-empty",empty)
            for compact in (0,1):
                target=path/("empty-compact" if compact else "empty-ordinary")
                # Use patched producer for empty backup qualification; old
                # control compact checksum failure is already covered.
                if invoke("patched","copy",empty,extra=(target,compact)):
                    invoke("official","verify-empty",target)
                    invoke("patched","verify-empty",target)
