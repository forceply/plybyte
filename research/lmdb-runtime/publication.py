"""Linux process-crash publication protocol; no claim of hardware power loss.

Use an exclusive private staging path, verify native records, fsync data,
publish with a no-replace hard link in the same directory, fsync directory,
then remove the staging name. Never replace a live or previously published DB.
"""
import argparse,hashlib,json,os,pathlib,select,shutil,subprocess,sys,tempfile
HERE=pathlib.Path(__file__).resolve().parent
SOURCE=HERE.parents[1]/"benchmarks/lmdb-qualification/upstream/1.0.3"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
PHASES=("before-copy","copied","verified","file-synced","published","directory-synced","staging-removed","complete")
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def call(exe,op,db,checksum,gen=0,*args):
 subprocess.run([str(exe),op,str(db),"4096",str(checksum),"64",str(gen),*map(str,args)],check=True,timeout=30)
def child(argv):
 producer,consumer,root,checksum,stop=argv
 root=pathlib.Path(root);checksum=int(checksum);source=root/"source";stage=root/"staging";final=root/"published"
 def checkpoint(name):
  if name==stop:
   print("READY",flush=True)
   sys.stdin.read(1)
 def dirsync():
  fd=os.open(root,os.O_RDONLY|os.O_DIRECTORY)
  try:os.fsync(fd)
  finally:os.close(fd)
 checkpoint("before-copy")
 call(producer,"copy",source,checksum,0,stage,1);checkpoint("copied")
 call(consumer,"verify",stage,checksum);checkpoint("verified")
 # Native verifier closed its lock handle; never publish lock files.
 (root/"staging-lock").unlink(missing_ok=True)
 with stage.open("rb") as f:os.fsync(f.fileno())
 checkpoint("file-synced")
 os.link(stage,final);checkpoint("published")
 dirsync();checkpoint("directory-synced")
 stage.unlink();checkpoint("staging-removed")
 dirsync();checkpoint("complete")
def main():
 p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path);p.add_argument("--child",nargs=5);a=p.parse_args()
 if a.child:return child(a.child)
 assert sys.platform.startswith("linux")
 rows=[]
 with tempfile.TemporaryDirectory(prefix="p6-publication-") as td:
  root=pathlib.Path(td);bins={}
  for arm,patches in (("official",[]),("patched",PATCHES)):
   tree=root/arm/"libraries/liblmdb";shutil.copytree(SOURCE,tree)
   for patch in patches:subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
   exe=root/arm/"probe"
   subprocess.run([os.environ.get("CC","cc"),"-O2","-I"+str(tree),str(HERE/"checksum_matrix.c"),str(tree/"mdb.c"),str(tree/"midl.c"),str(tree/"module.c"),"-lpthread","-ldl","-o",str(exe)],check=True)
   bins[arm]=exe
  for producer,consumer,checksum in (("official","patched",0),("patched","official",0),("patched","official",1)):
   for phase in PHASES+("collision","normal"):
    with tempfile.TemporaryDirectory(dir=root) as tmp:
     case=pathlib.Path(tmp);source=case/"source";final=case/"published"
     call(bins[producer],"create",source,checksum)
     source_hash=sha(source)
     if phase=="collision":
      call(bins[consumer],"create",final,checksum,1);old=sha(final)
     cmd=[sys.executable,__file__,"--child",str(bins[producer]),str(bins[consumer]),str(case),str(checksum),phase]
     proc=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
     try:
      if phase in PHASES:
       ready,_,_=select.select([proc.stdout],[],[],30)
       assert ready and proc.stdout.readline()==b"READY\n",(phase,proc.poll())
       proc.kill();proc.communicate(timeout=10)
       assert proc.returncode<0
      else:
       _,err=proc.communicate(timeout=30)
       if phase=="collision":assert proc.returncode!=0 and b"FileExistsError" in err,err
       else:assert proc.returncode==0,err
     finally:
      if proc.poll() is None:proc.kill();proc.wait()
     published=phase in PHASES[4:] or phase in ("normal","collision")
     assert final.exists()==published,(phase,published)
     assert sha(source)==source_hash
     call(bins[consumer],"verify",source,checksum)
     if published:
      if phase=="collision":assert sha(final)==old
      for reader in bins:call(bins[reader],"verify",final,checksum,int(phase=="collision"))
     if phase=="normal":assert not (case/"staging").exists()
     rows.append(dict(producer=producer,consumer=consumer,checksum=checksum,phase=phase,published=published,passed=True))
     a.output.write_text(json.dumps(rows,indent=2)+"\n")
 print(f"{len(rows)} publication process-crash, collision and completion checks passed")
if __name__=="__main__":main()
