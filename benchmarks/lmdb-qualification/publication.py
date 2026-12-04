#!/usr/bin/env python3
"""Generation-based publication experiment; never replace a mapped data file."""
import hashlib,json,os,pathlib,queue,shutil,subprocess,sys,threading
from run import call,exe,sha
def sync_file(path):
    with path.open("r+b") as f:os.fsync(f.fileno())
def sync_dir(path):
    if os.name=="nt":return False
    fd=os.open(path,os.O_RDONLY)
    try:os.fsync(fd)
    finally:os.close(fd)
    return True
def ready(p):
    q=queue.Queue()
    def collect():
        try:
            for line in p.stdout:
                if line.strip()==b"READY":q.put(True);return
            q.put(False)
        except Exception:q.put(False)
    threading.Thread(target=collect,daemon=True).start()
    try:ok=q.get(timeout=30)
    except queue.Empty:ok=False
    if not ok:
        p.kill();p.wait();raise RuntimeError("child failed to signal READY")
def manifest(path):
    x=json.loads((path/"current.json").read_text())
    p=path/x["file"]
    assert p.parent==path and sha(p)==x["sha256"]
    return x,p
def publish(root,generation,stage):
    file=root/f"generation-{generation}.pbtest"
    sync_file(file)
    sync_dir(root)
    data={"generation":generation,"file":file.name,"sha256":sha(file),"native":"1.0.3","page":4096}
    tmp=root/"current.next"
    with tmp.open("w") as f:
        json.dump(data,f);f.flush();os.fsync(f.fileno())
    if stage=="before":
        print("READY",flush=True);sys.stdin.buffer.read(1)
        return
    os.replace(tmp,root/"current.json")
    sync_dir(root)
    if stage=="after":
        print("READY",flush=True);sys.stdin.buffer.read(1)
def main():
    if sys.argv[1]=="publish-child":
        publish(pathlib.Path(sys.argv[2]),int(sys.argv[3]),sys.argv[4]);return
    binaries,fixture,out=map(lambda s:pathlib.Path(s).resolve(),sys.argv[1:4])
    out.mkdir();scratch=out/"scratch";scratch.mkdir()
    b=exe(binaries,"1.0.3")
    os.environ["PLYBYTE_LAB_MAP_MIB"]="32"
    original=scratch/"generation-1.pbtest";edited=scratch/"working.pbtest";candidate=scratch/"generation-2.pbtest"
    r={"build":call(b,"build",original,fixture,"split-dup",4096,1)}
    publish(scratch,1,"normal");initial=manifest(scratch)[0]
    holder=subprocess.Popen([str(b),"hold",str(original),str(fixture),"split-dup","0"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    try:
        ready(holder)
        # Native backup is created while another process holds a snapshot.
        r["backup_while_pinned"]=call(b,"compact",original,fixture,"split-dup",0,edited)
        r["backup_verify"]=call(b,"verify",edited,fixture,"split-dup")
        r["edit_backup"]=call(b,"patch",edited,fixture,"split-dup",0,1)
        r["seal"]=call(b,"compact",edited,fixture,"split-dup",0,candidate)
        r["verify_candidate"]=call(b,"verify-patched",candidate,fixture,"split-dup")
        for stage,expected in (("before",1),("after",2)):
            child=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).resolve()),"publish-child",str(scratch),"2",stage],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
            try:
                ready(child);child.kill();child.wait(timeout=20)
                current,p=manifest(scratch);assert current["generation"]==expected
                r["killed_"+stage]={"exit":child.returncode,"current":current,"verify":call(b,"verify" if expected==1 else "verify-patched",p,fixture,"split-dup")}
            finally:
                if child.poll() is None:child.kill();child.wait()
        assert sha(original)==initial["sha256"]
        holder.stdin.write(b"x");holder.stdin.flush()
        assert holder.wait(timeout=20)==0
        r["pinned_original_verified"]=True
        # Do not retire mapped files. This lab has one known holder, now gone.
        original.unlink();lock=pathlib.Path(str(original)+"-lock")
        if lock.exists():lock.unlink()
        r["retired_after_holder_exit"]=not original.exists()
        current,p=manifest(scratch);assert current["generation"]==2
        r["final_verify"]=call(b,"verify-patched",p,fixture,"split-dup")
        r["directory_fsync_supported"]=os.name!="nt"
        (out/"publication.json").write_text(json.dumps(r,indent=2)+"\n")
    finally:
        if holder.poll() is None:holder.kill();holder.wait()
    shutil.rmtree(scratch)
if __name__=="__main__":main()
