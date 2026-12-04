#!/usr/bin/env python3
"""Build and verify real local wheel and npm package; never publish."""
import json,os,pathlib,platform,shutil,subprocess,sys,hashlib
root=pathlib.Path(__file__).resolve().parent
repo=root.parents[1]
out=pathlib.Path(sys.argv[1]).resolve();out.mkdir()
work=out/"scratch";work.mkdir()
def call(*args,cwd=None):
    print("RUN",*map(str,args),flush=True)
    cmd=[str(a) for a in args]
    if cmd[0]=="npm" and os.name=="nt":cmd[0]=shutil.which("npm.cmd") or cmd[0]
    return subprocess.check_output(cmd,cwd=cwd,encoding="utf-8")
def run(*args,cwd=None):
    print(call(*args,cwd=cwd),end="",flush=True)
def hash(p):return hashlib.sha256(p.read_bytes()).hexdigest()
run(sys.executable,root/"prepare_official_binding.py",work/"sys")
src=work/"package";shutil.copytree(repo/"research/lmdb-packaging-lab",src)
manifest=src/"Cargo.toml"
shutil.copyfile(repo/"LICENSE",src/"LICENSE")
shutil.copyfile(root/"upstream/1.0.3/LICENSE",src/"LICENSE-LMDB")
notices=[]
for f in ("mdb.c","midl.c","module.c","lmdb.h","midl.h"):
    text=(root/"upstream/1.0.3"/f).read_text(errors="replace")
    # Preserve each file's original header (copyright and license notice).
    start=text.index("/*");end=text.index("*/",start)+2
    notices.append(f+"\n"+text[start:end])
(src/"NOTICE-LMDB").write_text("\n\n".join(notices))

with manifest.open("a") as f:f.write("\n[patch.crates-io]\nlmdb-master3-sys = { path = "+json.dumps(str(work/"sys"))+" }\n")
run("cargo","generate-lockfile","--manifest-path",manifest)
shutil.copyfile(src/"Cargo.lock",out/"Cargo.lock")
run(sys.executable,"-m","pip","install","maturin==1.9.4")
# Native fixture uses the same official C build with explicit 4 KiB pages.
run(sys.executable,root/"run.py","build",work/"binaries")
probe=work/"binaries"/("probe-1.0.3"+(".exe" if os.name=="nt" else ""))
fixture=pathlib.Path(sys.argv[2]).resolve()
db=work/"native.pbtest"
os.environ["PLYBYTE_LAB_MAP_MIB"]="32"
run(probe,"header-build",db,fixture,"split-dup",4096,1)
raw=(fixture/"headers.bin").read_bytes();k=int.from_bytes(raw[:4],"little");v=int.from_bytes(raw[4:8],"little")
key=raw[8:8+k];value=raw[8+k:8+k+v];assert k==8 and len(value)==v
wheels=work/"wheels";wheels.mkdir()
run(sys.executable,"-m","maturin","build","--release","--locked","--manifest-path",manifest,"--out",wheels)
wheel,=wheels.glob("*.whl")
venv=work/"python-consumer"
run(sys.executable,"-m","venv",venv)
py=venv/("Scripts/python.exe" if os.name=="nt" else "bin/python")
run(py,"-m","pip","install","--no-deps",wheel)
run(py,"-c","import sys,plybyte_native_probe as p;assert p.native_version()=='1.0.3';assert p.read_header(sys.argv[1],bytes.fromhex(sys.argv[2]))==bytes.fromhex(sys.argv[3]);print(p.native_version())",db,key.hex(),value.hex())
(out/"python-report.json").write_text(json.dumps({"native_version":"1.0.3","wheel":wheel.name,"bytes":wheel.stat().st_size,"sha256":hash(wheel),"verified":True},indent=2))
run("cargo","build","--release","--locked","--manifest-path",manifest,"--features","node")
target=src/"target/release"
binary=target/("plybyte_native_probe.dll" if os.name=="nt" else "libplybyte_native_probe.dylib" if sys.platform=="darwin" else "libplybyte_native_probe.so")
npm=work/"npm";npm.mkdir()
addon=npm/"index.node";shutil.copyfile(binary,addon)
(npm/"package.json").write_text(json.dumps({"name":"plybyte-native-probe","version":"0.1.0","main":"index.node","license":"MIT","private":True}))
shutil.copyfile(repo/"LICENSE",npm/"LICENSE")
shutil.copyfile(src/"LICENSE-LMDB",npm/"LICENSE-LMDB")
shutil.copyfile(src/"NOTICE-LMDB",npm/"NOTICE-LMDB")
run("npm","pack","--ignore-scripts",cwd=npm)
tgz,=npm.glob("*.tgz")
# Install the tarball into a fresh private package, not just load build output.
consumer=work/"consumer";consumer.mkdir()
(consumer/"package.json").write_text('{"name":"probe-consumer","version":"0.0.0","private":true}')
run("npm","install","--ignore-scripts","--no-audit","--no-fund",tgz,cwd=consumer)
run("node","-e","const p=require('plybyte-native-probe');console.log('exports',Object.keys(p));const [f,k,v]=process.argv.slice(1);if(p.nativeVersion()!=='1.0.3'||!p.readHeader(f,Buffer.from(k,'hex')).equals(Buffer.from(v,'hex')))throw Error('mismatch');console.log(p.nativeVersion())",db,key.hex(),value.hex(),cwd=consumer)
# Cross-language create and modify the same authoritative file. Only
# fixture-sourced valid header bytes are used (not arbitrary chess mutations).
changed=(fixture/"patch-headers.bin").read_bytes()
kh=int.from_bytes(changed[:4],"little");vh=int.from_bytes(changed[4:8],"little")
assert changed[8:8+kh]==key
edited=changed[8+kh:8+kh+vh]
assert edited!=value
py_db=work/"python-created.pbtest";js_db=work/"node-created.pbtest"
run(py,"-c","import sys,plybyte_native_probe as p;p.write_header(sys.argv[1],bytes.fromhex(sys.argv[2]),bytes.fromhex(sys.argv[3]),True)",py_db,key.hex(),value.hex())
run("node","-e","const p=require('plybyte-native-probe');const [f,k,v,e,g]=process.argv.slice(1);const key=Buffer.from(k,'hex');if(!p.readHeader(f,key).equals(Buffer.from(v,'hex')))throw Error('Python-created mismatch');p.writeHeader(f,key,Buffer.from(e,'hex'),false);p.writeHeader(g,key,Buffer.from(v,'hex'),true)",py_db,key.hex(),value.hex(),edited.hex(),js_db,cwd=consumer)
run(py,"-c","import sys,plybyte_native_probe as p;k=bytes.fromhex(sys.argv[2]);assert p.read_header(sys.argv[1],k)==bytes.fromhex(sys.argv[3]);assert p.read_header(sys.argv[4],k)==bytes.fromhex(sys.argv[5]);p.write_header(sys.argv[4],k,bytes.fromhex(sys.argv[3]),False)",py_db,key.hex(),edited.hex(),js_db,value.hex())
run("node","-e","const p=require('plybyte-native-probe');const [f,k,e]=process.argv.slice(1);if(!p.readHeader(f,Buffer.from(k,'hex')).equals(Buffer.from(e,'hex')))throw Error('updated mismatch')",js_db,key.hex(),edited.hex(),cwd=consumer)
# Record dependency licenses and binary exports. Dynamic exports of mdb_* are
# explicitly rejected where an inspection tool is available.
metadata=json.loads(call("cargo","metadata","--locked","--manifest-path",manifest,"--features","python,node","--format-version","1"))
(out/"dependency-licenses.json").write_text(json.dumps([{"name":p["name"],"version":p["version"],"license":p["license"],"source":p["source"]} for p in metadata["packages"]],indent=2))
symbols={}
for name,p in [("node",addon)]:
    nm=shutil.which("llvm-nm") or shutil.which("nm")
    if nm:
        try:
            opts=["-gU"] if sys.platform=="darwin" else ["-D","--defined-only"] if os.name!="nt" else ["-g","--defined-only"]
            sym=call(nm,*opts,p)
            (out/(name+"-symbols.txt")).write_text(sym)
            symbols[name]={"inspected":True,"mdb_exports":[l for l in sym.splitlines() if l.split() and l.split()[-1].lstrip("_").startswith("mdb_")]}
            # Windows COFF -g reports symbols, not only DLL export entries.
            if os.name!="nt":assert not symbols[name]["mdb_exports"],symbols[name]
        except subprocess.CalledProcessError as e:symbols[name]={"inspected":False,"error":str(e)}
    else:symbols[name]={"inspected":False,"reason":"nm unavailable"}
report={"platform":platform.platform(),"machine":platform.machine(),"python":sys.version,"node":call("node","--version").strip(),"native_version":"1.0.3","cross_language_create_modify":True,"verified_header_sha256":hashlib.sha256(value).hexdigest(),"wheel":{"name":wheel.name,"size":wheel.stat().st_size,"sha256":hash(wheel)},"npm":{"name":tgz.name,"size":tgz.stat().st_size,"sha256":hash(tgz)},"symbols":symbols}
(out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
shutil.rmtree(work)
