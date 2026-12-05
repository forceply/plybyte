"""Cross-platform external Cargo library selection; exact official headers.

Only disposable vendor copies are altered. No system LMDB fallback.
"""
import argparse,hashlib,json,os,pathlib,platform,shutil,subprocess
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parents[1]
UP=ROOT/"benchmarks/lmdb-qualification/upstream"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def run(*args,env=None):
 return subprocess.check_output([str(x) for x in args],text=True,env=env,timeout=300)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument("--scratch",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True);p.add_argument("--offline",action="store_true");a=p.parse_args()
 d=a.scratch.resolve();d.mkdir();a.output.parent.mkdir(parents=True,exist_ok=True)
 m=json.loads((UP.parent/"upstream.json").read_text())["1.0.3"]
 report={"platform":platform.platform(),"machine":platform.machine(),"revision":m["revision"],"patches":{x.name:sha(x) for x in PATCHES},"arms":{}}
 def save():a.output.write_text(json.dumps(report,indent=2)+"\n")
 suffix=".exe" if os.name=="nt" else ""
 static="p6_lmdb_static.lib" if os.name=="nt" else "libp6_lmdb_static.a"
 shared="p6_lmdb_shared.dll" if os.name=="nt" else "libp6_lmdb_shared.dylib" if platform.system()=="Darwin" else "libp6_lmdb_shared.so"
 project=d/"consumer";(project/"research/lmdb-runtime").mkdir(parents=True)
 for name in ("lmdb-master3-sys","heed3"):shutil.copytree(ROOT/"vendor"/name,project/"vendor"/name)
 shutil.copytree(HERE/"driver",project/"research/lmdb-runtime/driver",ignore=shutil.ignore_patterns("target","fuzz"))
 build=project/"vendor/lmdb-master3-sys/build.rs";s=build.read_text()
 needle='    println!("cargo::rerun-if-changed=lmdb");'
 assert s.count(needle)==1
 s=s.replace(needle,needle+'''
    println!("cargo:rerun-if-env-changed=P6_EXTERNAL_LIB_DIR");
    println!("cargo:rerun-if-env-changed=P6_EXTERNAL_LINK_KIND");
    if let Some(dir) = env::var_os("P6_EXTERNAL_LIB_DIR") {
    let dir=PathBuf::from(dir);
    let kind=env::var("P6_EXTERNAL_LINK_KIND").expect("explicit linkage");
    let target=env::var("CARGO_CFG_TARGET_OS").unwrap();
    assert!(kind=="static" || kind=="dylib");
    let name=if kind=="static" {"p6_lmdb_static"} else {"p6_lmdb_shared"};
    let file=if target=="windows" {format!("{name}.lib")}
        else if kind=="static" {format!("lib{name}.a")}
        else if target=="macos" {format!("lib{name}.dylib")}
        else {format!("lib{name}.so")};
    assert!(dir.join(&file).is_file());
    println!("cargo:rerun-if-changed={}",dir.join(file).display());
    println!("cargo:rustc-link-search=native={}",dir.display());
    println!("cargo:rustc-link-lib={kind}={name}");
    if target=="linux" {println!("cargo:rustc-link-lib=dl");}
    if target=="windows" {
        println!("cargo:rustc-link-lib=ntdll");
        println!("cargo:rustc-link-lib=advapi32");
    }
    return;
    }
''')
 build.write_text(s)
 for arm,patches in (("official",[]),("patched",PATCHES)):
  tree=d/arm/"libraries/liblmdb";shutil.copytree(UP/"1.0.3",tree)
  assert all(sha(tree/f)==v for f,v in m["files"].items())
  for patch in patches:subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
  native=d/arm/"build"
  cmd=["cmake","-S",HERE,"-B",native,"-DCMAKE_BUILD_TYPE=Release",f"-DLMDB_SRC={tree}","-DP6_EXTERNAL_ARTIFACTS=ON"]
  if os.name=="nt":cmd+=["-A","ARM64" if platform.machine().lower() in ("arm64","aarch64") else "x64"]
  if not shutil.which("cmake") and platform.system()=="Linux":
   native.mkdir()
   cc=os.environ.get("CC","cc")
   objects=[]
   for source in ("mdb.c","midl.c","module.c"):
    obj=native/(source+".o");run(cc,"-O2","-DNDEBUG","-DMDB_IDL_LOGN=16","-fPIC","-c",tree/source,"-o",obj);objects.append(obj)
   run("ar","rcs",native/static,*objects)
   run(cc,"-shared","-Wl,-Bsymbolic",*objects,"-lpthread","-ldl","-o",native/shared)
   run(cc,"-std=c11","-I"+str(tree),HERE/"abi_probe.c",native/static,"-lpthread","-ldl","-o",native/"abi_probe")
  else:
   run(*cmd);run("cmake","--build",native,"--config","Release","--parallel","2")
  st,=native.rglob(static);dy,=native.rglob(shared);abi,=native.rglob("abi_probe"+suffix)
  assert st.parent==dy.parent
  values=run(abi).splitlines()
  target=d/"cargo-target"
  report["arms"][arm]={"static_sha256":sha(st),"shared_sha256":sha(dy),"c_abi":values,"cargo":{}}
  for kind in ("static","dylib"):
   env=dict(os.environ,CARGO_TARGET_DIR=str(target),P6_EXTERNAL_LIB_DIR=str(st.parent),P6_EXTERNAL_LINK_KIND=kind)
   cmd=["cargo","build","--release","--locked","--jobs","2","--manifest-path",project/"research/lmdb-runtime/driver/Cargo.toml"]
   if a.offline:cmd.append("--offline")
   run(*cmd,env=env)
   for key in ("PATH","LD_LIBRARY_PATH","DYLD_LIBRARY_PATH"):
    if env.get(key):env[key]=str(dy.parent)+os.pathsep+env[key]
    else:env[key]=str(dy.parent)
   actual=run(target/"release"/("abi_probe"+suffix),env=env).splitlines();assert actual==values
   binary=target/"release"/("linked_image"+suffix)
   image=pathlib.Path(run(binary,env=env).strip()).resolve()
   assert image==((dy if kind=="dylib" else binary).resolve()),(image,dy,binary)
   rows=[json.loads(x) for x in run(target/"release"/("chess_scan"+suffix),"--self-test",env=env).splitlines()]
   assert len(rows)==57
   report["arms"][arm]["cargo"][kind]={"abi":actual,"module":image.name,"module_sha256":sha(image),"physical_self_test_rows":len(rows),"passed":True};save()
 assert report["arms"]["official"]["c_abi"]==report["arms"]["patched"]["c_abi"]
 report["passed"]=True;save()
 print("Four native external library selection and physical self-test arms passed")
if __name__=="__main__":main()
