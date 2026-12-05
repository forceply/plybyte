"""Linux isolated official-source external static/dynamic Cargo experiment.

No changes to vendor, global Cargo configuration or installed libraries.
The caller supplies a temporary scratch directory and build toolchain.
"""
import argparse,hashlib,json,os,pathlib,shutil,subprocess
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parents[1]
UP=ROOT/"benchmarks/lmdb-qualification/upstream"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def run(*args,env=None):
 return subprocess.check_output([str(x) for x in args],text=True,env=env,stderr=None,timeout=180)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def symbols(p):
 return sorted({line.split()[-1] for line in run("nm","-D","--defined-only",p).splitlines() if line.split() and line.split()[-1].startswith("mdb_")})
def main():
 p=argparse.ArgumentParser();p.add_argument("--scratch",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True);p.add_argument("--offline",action="store_true");a=p.parse_args()
 d=a.scratch.resolve();d.mkdir();a.output.parent.mkdir(parents=True,exist_ok=True)
 manifest=json.loads((UP.parent/"upstream.json").read_text())["1.0.3"]
 report={"upstream":manifest["revision"],"arms":{}}
 def save():a.output.write_text(json.dumps(report,indent=2)+"\n")
 cc=os.environ.get("CC","cc")
 for arm,patches in (("official",[]),("patched",PATCHES)):
  tree=d/arm/"libraries/liblmdb";shutil.copytree(UP/"1.0.3",tree)
  assert all(sha(tree/f)==v for f,v in manifest["files"].items())
  for patch in patches:
   subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
  lib=d/arm/"lib";lib.mkdir()
  objects=[]
  for source in ("mdb.c","midl.c","module.c"):
   obj=lib/(source+".o");run(cc,"-O2","-fPIC","-DNDEBUG","-c",tree/source,"-o",obj);objects.append(obj)
  run("ar","rcs",lib/"liblmdb.a",*objects)
  run(cc,"-shared","-Wl,-Bsymbolic","-Wl,-soname,liblmdb.so",*objects,"-lpthread","-ldl","-o",lib/"liblmdb.so")
  exe=d/arm/"abi";run(cc,"-std=c11","-I"+str(tree),HERE/"abi_probe.c",lib/"liblmdb.a","-lpthread","-ldl","-o",exe)
  report["arms"][arm]={"abi":run(exe).splitlines(),"symbols":symbols(lib/"liblmdb.so"),"static_sha256":sha(lib/"liblmdb.a"),"dynamic_sha256":sha(lib/"liblmdb.so")}
  save()
 assert report["arms"]["official"]["abi"]==report["arms"]["patched"]["abi"]
 assert report["arms"]["official"]["symbols"]==report["arms"]["patched"]["symbols"]
 report["c_abi_equal"]=True
 # Copy the exact existing vendor sources and isolated lock. Only this
 # disposable sys build script is changed, keeping bindgen on pinned headers.
 project=d/"consumer";(project/"research/lmdb-runtime").mkdir(parents=True)
 shutil.copytree(ROOT/"vendor/lmdb-master3-sys",project/"vendor/lmdb-master3-sys")
 shutil.copytree(ROOT/"vendor/heed3",project/"vendor/heed3")
 shutil.copytree(HERE/"driver",project/"research/lmdb-runtime/driver",ignore=shutil.ignore_patterns("target"))
 sysroot=project/"vendor/lmdb-master3-sys";build=sysroot/"build.rs";s=build.read_text()
 needle='    println!("cargo::rerun-if-changed=lmdb");'
 assert s.count(needle)==1
 s=s.replace(needle,needle+'''
    println!("cargo:rerun-if-env-changed=P6_EXTERNAL_LIB_DIR");
    println!("cargo:rerun-if-env-changed=P6_EXTERNAL_LINK_KIND");
    if let Some(dir) = env::var_os("P6_EXTERNAL_LIB_DIR") {
        let kind=env::var("P6_EXTERNAL_LINK_KIND").expect("explicit static or dylib");
        assert!(kind=="static" || kind=="dylib");
        assert_eq!(env::var("CARGO_CFG_TARGET_OS").as_deref(),Ok("linux"));
        let file=PathBuf::from(&dir).join(if kind=="static" {"liblmdb.a"} else {"liblmdb.so"});
        assert!(file.is_file());
        println!("cargo:rerun-if-changed={}",file.display());
        println!("cargo:rustc-link-search=native={}",PathBuf::from(dir).display());
        println!("cargo:rustc-link-lib={}=lmdb",kind);
        println!("cargo:rustc-link-lib=dl");
        return;
    }
''')
 build.write_text(s)
 manifest_path=project/"research/lmdb-runtime/driver/Cargo.toml"
 target=d/"target";report["cargo"]={}
 for arm in ("official","patched"):
  for kind in ("static","dylib"):
   lib=d/arm/"lib"
   env=dict(os.environ,CARGO_TARGET_DIR=str(target),P6_EXTERNAL_LIB_DIR=str(lib),P6_EXTERNAL_LINK_KIND=kind,LD_LIBRARY_PATH=str(lib))
   cmd=["cargo","build","--release","--locked","--jobs","2","--manifest-path",manifest_path]
   if a.offline:cmd.append("--offline")
   run(*cmd,env=env)
   actual=run(target/"release/abi_probe",env=env).splitlines()
   assert actual==report["arms"][arm]["abi"],(actual,report["arms"][arm]["abi"])
   test=run(target/"release/chess_scan","--self-test",env=env)
   rows=[json.loads(x) for x in test.splitlines()];assert len(rows)==57
   deps=run("ldd",target/"release/abi_probe",env=env)
   if kind=="dylib":assert str(lib/"liblmdb.so") in deps,deps
   else:assert "liblmdb.so" not in deps,deps
   report["cargo"][arm+"-"+kind]={"abi":actual,"linked_dependencies":deps,"self_test_rows":len(rows),"verified":True};save()
 print("C ABI and public mdb_* exports identical; four external Cargo link arms passed")
if __name__=="__main__":main()
