"""Compare native C and pinned generated Rust ABI on the same host."""
import argparse,hashlib,json,os,pathlib,platform,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parents[1]
QUAL=ROOT/"benchmarks/lmdb-qualification"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def main():
 p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
 m=json.loads((QUAL/"upstream.json").read_text())["1.0.3"]
 source=QUAL/"upstream/1.0.3"
 assert all(hashlib.sha256((source/f).read_bytes()).hexdigest()==v for f,v in m["files"].items())
 report={"platform":platform.platform(),"machine":platform.machine(),"revision":m["revision"],"arms":{}}
 suffix=".exe" if os.name=="nt" else ""
 with tempfile.TemporaryDirectory(prefix="p6-cross-abi-") as td:
  root=pathlib.Path(td)
  for arm,patches in (("official",[]),("patched",PATCHES)):
   tree=root/arm/"libraries/liblmdb";shutil.copytree(source,tree)
   for patch in patches:subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
   build=root/arm/"build"
   cmd=["cmake","-S",str(HERE),"-B",str(build),"-DCMAKE_BUILD_TYPE=Release",f"-DLMDB_SRC={tree}"]
   if os.name=="nt":cmd+=["-A","ARM64" if platform.machine().lower() in ("arm64","aarch64") else "x64"]
   subprocess.run(cmd,check=True)
   subprocess.run(["cmake","--build",str(build),"--config","Release","--target","abi_probe","--parallel","2"],check=True)
   exe,=build.rglob("abi_probe"+suffix)
   report["arms"][arm]=subprocess.check_output([str(exe)],text=True).splitlines()
  env=dict(os.environ,CARGO_TARGET_DIR=str(root/"cargo-target"))
  subprocess.run(["cargo","build","--release","--locked","--jobs","2","--bin","abi_probe","--manifest-path",str(HERE/"driver/Cargo.toml")],env=env,check=True)
  report["rust"]=subprocess.check_output([str(root/"cargo-target/release"/("abi_probe"+suffix))],text=True).splitlines()
 report["passed"]=report["arms"]["official"]==report["arms"]["patched"]==report["rust"]
 a.output.write_text(json.dumps(report,indent=2)+"\n")
 if not report["passed"]:raise RuntimeError(report)
 print(f"{len(report['rust'])} native C/patched C/generated Rust ABI values agree")
if __name__=="__main__":main()
