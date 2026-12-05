"""Native commit ENOSPC injection, with old snapshot and retry verification."""
import argparse,json,os,pathlib,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
SOURCE=HERE.parents[1]/"benchmarks/lmdb-qualification/upstream/1.0.3"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def main():
 p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
 rows=[]
 with tempfile.TemporaryDirectory(prefix="p6-txn-fault-") as td:
  root=pathlib.Path(td)
  for arm,patches in (("official",[]),("patched",PATCHES)):
   tree=root/arm/"libraries/liblmdb";shutil.copytree(SOURCE,tree)
   for patch in patches:
    subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
   exe=root/arm/"probe"
   cmd=[os.environ.get("CC","cc"),"-O2","-I"+str(tree),HERE/"transaction_fault.c",tree/"mdb.c",tree/"midl.c",tree/"module.c","-lpthread","-ldl","-Wl,--wrap=pwrite","-Wl,--wrap=pwritev","-Wl,--wrap=writev","-o",exe]
   subprocess.run([str(x) for x in cmd],check=True)
   for checksum in (0,1):
    for fail_at in (1,2,3):
     with tempfile.TemporaryDirectory(dir=root) as case:
      r=subprocess.run([str(exe),str(pathlib.Path(case)/"db"),str(checksum),str(fail_at)],text=True,capture_output=True,timeout=30)
      row=dict(arm=arm,checksum=checksum,fail_at=fail_at,rc=r.returncode,stderr=r.stderr.strip())
      if r.returncode==0:row.update(json.loads(r.stdout))
      rows.append(row);a.output.write_text(json.dumps(rows,indent=2)+"\n")
      if r.returncode:raise RuntimeError(row)
 print(f"{len(rows)} injected commit ENOSPC checks passed")
if __name__=="__main__":main()
