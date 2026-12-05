"""Independent Linux ASan/LSan regression for copy-buffer ownership."""
import argparse,json,os,pathlib,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
SOURCE=HERE.parents[1]/"benchmarks/lmdb-qualification/upstream/1.0.3"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def main():
    p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
    rows=[]
    with tempfile.TemporaryDirectory(prefix="p6-sanitizer-") as tmp:
        root=pathlib.Path(tmp)
        for label,patches in (("before-ownership",PATCHES[:3]),("patched",PATCHES)):
            tree=root/label/"libraries/liblmdb";shutil.copytree(SOURCE,tree)
            for patch in patches:
                subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
            exe=root/label/"probe"
            cmd=[os.environ.get("CC","cc"),"-O1","-g","-fsanitize=address","-fno-omit-frame-pointer","-no-pie","-I"+str(tree),HERE/"checksum_matrix.c",tree/"mdb.c",tree/"midl.c",tree/"module.c","-lpthread","-ldl","-o",exe]
            subprocess.run([str(x) for x in cmd],check=True)
            db=root/label/"db";copy=root/label/"compact"
            env=dict(os.environ,ASAN_OPTIONS="detect_leaks=1:halt_on_error=1")
            for op,extra in (("create",[]),("copy",[copy,1]),("verify",[]),("copy-fault",[])):
                if label=="before-ownership" and op=="copy-fault":continue
                r=subprocess.run([str(x) for x in [exe,op,copy if op=="verify" else db,4096,1,256,0,*extra]],text=True,capture_output=True,env=env,timeout=30)
                expected_leak=label=="before-ownership" and op=="copy"
                passed=(r.returncode!=0 and "LeakSanitizer: detected memory leaks" in r.stderr and "mdb_env_cwalk" in r.stderr) if expected_leak else r.returncode==0
                rows.append(dict(arm=label,op=op,rc=r.returncode,expected_leak=expected_leak,passed=passed,stderr=r.stderr.replace(str(root),"<scratch>")))
                a.output.write_text(json.dumps(rows,indent=2)+"\n")
                if not passed:raise RuntimeError(rows[-1])
    print(f"{len(rows)} sanitizer checks passed (including expected control leak)")
if __name__=="__main__":main()
