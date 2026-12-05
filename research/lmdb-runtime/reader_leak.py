"""Independent ASan/LSan control for remapped read admission cleanup."""
import argparse,hashlib,json,os,pathlib,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
QUAL=HERE.parents[1]/"benchmarks/lmdb-qualification"
SOURCE=QUAL/"upstream/1.0.3"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def main():
 p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
 manifest=json.loads((QUAL/"upstream.json").read_text())["1.0.3"]
 assert all(hashlib.sha256((SOURCE/f).read_bytes()).hexdigest()==v for f,v in manifest["files"].items())
 rows=[]
 with tempfile.TemporaryDirectory(prefix="p6-reader-leak-") as td:
  root=pathlib.Path(td)
  for arm,patches in (("official",[]),("patched",PATCHES)):
   tree=root/arm/"libraries/liblmdb";shutil.copytree(SOURCE,tree)
   for patch in patches:subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
   exe=root/arm/"probe"
   cmd=[os.environ.get("CC","cc"),"-O1","-g","-fsanitize=address","-fno-omit-frame-pointer","-no-pie","-I"+str(tree),HERE/"checksum_matrix.c",tree/"mdb.c",tree/"midl.c",tree/"module.c","-lpthread","-ldl","-o",exe]
   subprocess.run([str(x) for x in cmd],check=True)
   env=dict(os.environ,ASAN_OPTIONS="detect_leaks=1:halt_on_error=1")
   for checksum in (0,1):
    db=root/arm/f"source-{checksum}"
    for op in ("create","reader-limit","verify"):
     r=subprocess.run([str(x) for x in [exe,op,db,4096,checksum,64,0]],text=True,capture_output=True,env=env,timeout=30)
     expected=arm=="official" and checksum and op=="reader-limit"
     passed=(r.returncode!=0 and "LeakSanitizer: detected memory leaks" in r.stderr and "mdb_txn_begin" in r.stderr and "131072 byte(s)" in r.stderr) if expected else r.returncode==0 and "Sanitizer" not in r.stderr
     rows.append(dict(arm=arm,checksum=checksum,operation=op,rc=r.returncode,expected_leak=bool(expected),passed=passed,stderr=r.stderr.replace(str(root),"<scratch>")))
     a.output.write_text(json.dumps(rows,indent=2)+"\n")
     if not passed:raise RuntimeError(rows[-1])
 print(f"{len(rows)} reader admission sanitizer checks passed, including expected official leak")
if __name__=="__main__":main()
