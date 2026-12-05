"""ASan negative control and exact positive checks for large valid checksum sizes."""
import argparse,hashlib,json,os,pathlib,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
QUAL=HERE.parents[1]/"benchmarks/lmdb-qualification"
SOURCE=QUAL/"upstream/1.0.3"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def main():
 p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
 m=json.loads((QUAL/"upstream.json").read_text())["1.0.3"]
 assert all(hashlib.sha256((SOURCE/f).read_bytes()).hexdigest()==v for f,v in m["files"].items())
 rows=[]
 with tempfile.TemporaryDirectory(prefix="p6-checksum-size-") as td:
  root=pathlib.Path(td);bins={}
  for arm,patches in (("official",[]),("patched",PATCHES)):
   tree=root/arm/"libraries/liblmdb";shutil.copytree(SOURCE,tree)
   for patch in patches:subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
   exe=root/arm/"probe"
   subprocess.run([os.environ.get("CC","cc"),"-O1","-g","-fsanitize=address","-fno-omit-frame-pointer","-no-pie","-I"+str(tree),str(HERE/"checksum_size.c"),str(tree/"mdb.c"),str(tree/"midl.c"),str(tree/"module.c"),"-lpthread","-ldl","-o",str(exe)],check=True)
   bins[arm]=exe
  for size in (4,256,257,512,1024):
   for producer in bins:
    db=root/f"{producer}-{size}"
    for arm,op in [(producer,"create"),("patched","read"),("official","read")]:
     r=subprocess.run([str(bins[arm]),op,str(db),str(size)],env=dict(os.environ,ASAN_OPTIONS="detect_leaks=1:halt_on_error=1"),text=True,capture_output=True,timeout=30)
     expected=arm=="official" and op=="read" and size>256
     passed=(r.returncode!=0 and "stack-buffer-overflow" in r.stderr and "mdb_page_chk_checksum" in r.stderr) if expected else r.returncode==0 and "Sanitizer" not in r.stderr
     rows.append(dict(size=size,producer=producer,arm=arm,op=op,expected_overflow=expected,rc=r.returncode,passed=passed,stderr=r.stderr.replace(str(root),"<scratch>")))
     a.output.write_text(json.dumps(rows,indent=2)+"\n")
     if not passed:raise RuntimeError(rows[-1])
 print(f"{len(rows)} checksum-size checks passed (including expected official overflow controls)")
if __name__=="__main__":main()
