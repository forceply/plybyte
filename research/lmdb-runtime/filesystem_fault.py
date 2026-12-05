"""Real ENOSPC on a deliberately small, dedicated Linux ext4 test mount.

The script refuses an ordinary directory, shared or unbounded filesystem.
Only public synthetic data is written. The CI job owns and mounts a private
32 MiB image, then unmounts it even on error. Never run against the host disk.
"""
import argparse,json,os,pathlib,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
SOURCE=HERE.parents[1]/"benchmarks/lmdb-qualification/upstream/1.0.3"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def main():
 p=argparse.ArgumentParser();p.add_argument("--mount",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
 root=a.mount.resolve()
 st=os.statvfs(root);capacity=st.f_blocks*st.f_frsize
 if not root.is_mount() or not 8*1024*1024<=capacity<=40*1024*1024 or not root.name.startswith("p6-private-fs-"):
  raise RuntimeError("refusing to fill anything except the dedicated P6 small test mount")
 filesystem=subprocess.check_output(["findmnt","-n","-o","FSTYPE","--target",str(root)],text=True).strip()
 assert filesystem=="ext4",filesystem
 assert all(x.name=="lost+found" for x in root.iterdir()),"nonempty test mount"
 rows=[]
 def available():
  s=os.statvfs(root);return s.f_bavail*s.f_frsize
 with tempfile.TemporaryDirectory(prefix="p6-fs-build-") as td:
  build=pathlib.Path(td)
  for arm,patches in (("official",[]),("patched",PATCHES)):
   tree=build/arm/"libraries/liblmdb";shutil.copytree(SOURCE,tree)
   for patch in patches:
    subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
   exe=build/arm/"probe"
   subprocess.run([os.environ.get("CC","cc"),"-O2","-I"+str(tree),str(HERE/"filesystem_fault.c"),str(tree/"mdb.c"),str(tree/"midl.c"),str(tree/"module.c"),"-lpthread","-ldl","-o",str(exe)],check=True)
   for checksum in (0,1):
    with tempfile.TemporaryDirectory(prefix="case-",dir=root) as case:
     path=pathlib.Path(case);db=path/"db";filler=path/"filler"
     def call(op):
      r=subprocess.run([str(exe),op,str(db),str(checksum)],text=True,capture_output=True,timeout=30)
      return {"op":op,"rc":r.returncode,"stdout":r.stdout.strip(),"stderr":r.stderr.strip()}
     row={"arm":arm,"checksum":checksum,"capacity":capacity,"filesystem":filesystem,"operations":[]}
     rows.append(row)
     def record(result):
      row["operations"].append(result);a.output.write_text(json.dumps(rows,indent=2)+"\n")
      if result["rc"]:raise RuntimeError(result)
     record(call("create"))
     # Consume blocks on this mounted image, leaving enough for read-only
     # reopening and metadata, but not the 2.5 MiB transaction.
     free=available();assert free>4*1024*1024
     with filler.open("wb") as f:
      os.posix_fallocate(f.fileno(),0,free-128*1024);os.fsync(f.fileno())
     row["available_before_failure"]=available()
     assert 0<=row["available_before_failure"]<512*1024,row
     try:record(call("fail"));record(call("verify"))
     finally:filler.unlink(missing_ok=True)
     record(call("retry"));record(call("verify-retry"));row["passed"]=True
     a.output.write_text(json.dumps(rows,indent=2)+"\n")
 print(f"{len(rows)} actual ext4 capacity exhaustion and recovery cases passed")
if __name__=="__main__":main()
