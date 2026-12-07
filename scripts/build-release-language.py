#!/usr/bin/env python3
"""Build/test the actual registry-facing language artifacts on one target.
No registry write. The same qualified native Rust transport is reused.
"""
import json,os,pathlib,shutil,subprocess,sys,tempfile,tomllib,zipfile,hashlib,importlib.util
ROOT=pathlib.Path(__file__).resolve().parents[1]
OUT=pathlib.Path(sys.argv[1]).resolve();OUT.mkdir(parents=True,exist_ok=False)
PLATFORM=sys.argv[2]
COORDINATED=pathlib.Path(sys.argv[3]).resolve() if len(sys.argv)==4 else None
VERSION=(json.loads((COORDINATED/"preflight.json").read_text())["versions"]["plybyte"]
         if COORDINATED else tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"])
def run(*args,cwd=None):
    cmd=list(map(str,args))
    if cmd[0]=="npm" and os.name=="nt":cmd[0]=shutil.which("npm.cmd")
    subprocess.run(cmd,cwd=cwd,check=True)
with tempfile.TemporaryDirectory(prefix="release-language-") as tmp:
    tree=pathlib.Path(tmp)/"tree";tree.mkdir()
    if COORDINATED:
        spec=importlib.util.spec_from_file_location("binding_stage",ROOT/"scripts/stage-coordinated-language.py")
        binding_stage=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(binding_stage)
        src=binding_stage.stage_binding(tree/"binding",COORDINATED)
    else:
        # Exact committed source; no private or untracked files.
        import tarfile
        archive=pathlib.Path(tmp)/"source.tar"
        with archive.open("wb") as f:subprocess.run(["git","archive","HEAD"],cwd=ROOT,stdout=f,check=True)
        with tarfile.open(archive) as t:t.extractall(tree,filter="data")
        src=tree/"research/lmdb-chess-binding-lab"
    manifest=src/"Cargo.toml"
    assert tomllib.loads(manifest.read_text())["package"]["version"]==VERSION
    for source,name in [(ROOT/"LICENSE","LICENSE"),(ROOT/"vendor/heed3/LICENSE","LICENSE-HEED"),(ROOT/"vendor/lmdb-master3-sys/LICENSE-APACHE","LICENSE-SYS"),(ROOT/"vendor/lmdb-master3-sys/lmdb/libraries/liblmdb/LICENSE","LICENSE-LMDB"),(ROOT/("release/coordinated-language-README.md" if COORDINATED else "release/README.md"),"README.md")]:
        shutil.copyfile(source,src/name)
    native=ROOT/"vendor/lmdb-master3-sys/lmdb/libraries/liblmdb"
    notices=[]
    for n in ("mdb.c","midl.c","module.c","lmdb.h","midl.h"):
        text=(native/n).read_text();a=text.index("/*");b=text.index("*/",a)+2;notices.append(n+"\n"+text[a:b])
    (src/"NOTICE-LMDB").write_text("\n\n".join(notices),encoding="utf-8")
    run(sys.executable,ROOT/"scripts/dependency-notices.py",manifest,src,"--features","python,node")
    shutil.copyfile(src/"dependency-licenses.json",OUT/"dependency-licenses.json")
    # Publish one natural Python distribution with an explicitly provisional
    # API, leaving the compiled module's original PyInit symbol unchanged.
    p=src/"pyproject.toml";s=p.read_text().replace('name="plybyte-chess-probe"','name="plybyte"')
    s=s.replace('requires-python=">=3.9"','requires-python=">=3.9"\ndescription="Experimental native chess database library"\nlicense="MIT AND Apache-2.0 AND OLDAP-2.8"\n[project.urls]\nRepository="https://github.com/forceply/plybyte"')
    s=s.replace('[tool.maturin]','[tool.maturin]\npython-source="python"\nmodule-name="plybyte.plybyte_chess_probe"')
    p.write_text(s,encoding="utf-8")
    pkg=src/"python/plybyte";pkg.mkdir(parents=True)
    (pkg/"__init__.py").write_text('"""Experimental PlyByte native API."""\nfrom .plybyte_chess_probe import native_version, preview_execute\n__all__ = ["native_version", "preview_execute"]\n',encoding="utf-8")
    # Maturin mixed-layout builds do not necessarily include arbitrary
    # project-root files. Put the exact notices inside the installed package.
    for n in ("LICENSE","LICENSE-LMDB","NOTICE-LMDB","LICENSE-HEED","LICENSE-SYS","THIRD-PARTY-LICENSES.txt"):
        shutil.copyfile(src/n,pkg/n)
    wheels=OUT/"wheels";wheels.mkdir()
    run(sys.executable,"-m","maturin","build","--locked","--release","--manifest-path",manifest,"--out",wheels)
    wheel,=wheels.glob("*.whl")
    assert not "-linux_" in wheel.name,"PyPI requires a supported Linux platform tag"
    venv=pathlib.Path(tmp)/"venv";run(sys.executable,"-m","venv",venv)
    python=venv/("Scripts/python.exe" if os.name=="nt" else "bin/python")
    run(python,"-m","pip","install","--no-deps",wheel)
    # Native node add-on (no remote downloads at package installation).
    run("cargo","build","--locked","--release","--manifest-path",manifest,"--features","node")
    target=src/"target/release"
    binary=target/("plybyte_chess_probe.dll" if os.name=="nt" else "libplybyte_chess_probe.dylib" if sys.platform=="darwin" else "libplybyte_chess_probe.so")
    node=OUT/"node";node.mkdir();shutil.copyfile(binary,node/"index.node")
    for n in ("LICENSE","LICENSE-LMDB","NOTICE-LMDB","LICENSE-HEED","LICENSE-SYS","THIRD-PARTY-LICENSES.txt"):shutil.copyfile(src/n,node/n)
    # Independent smoke tests through installed Python and node binding.
    pycode='''import plybyte,sys,json
assert plybyte.native_version()=="1.0.3"
def op(**r):return json.loads(plybyte.preview_execute(sys.argv[1],json.dumps(r)))
op(op="create",preset="compact")
assert op(op="import_pgn",pgn='[White "Alpha"]\\n[Black "Beta"]\\n[Result "*"]\\n\\n1. e4 e5 *\\n')["committed"]==1
assert op(op="verify")["count"]==1
'''
    db=pathlib.Path(tmp)/"package.pb"
    run(python,"-c",pycode,db)
    js='''const p=require(process.argv[1]);if(p.nativeVersion()!=="1.0.3")throw Error("native runtime");
const op=r=>JSON.parse(p.previewExecute(process.argv[2],JSON.stringify(r)));
if(op({op:"verify"}).count!==1)throw Error("verification");
'''
    run("node","-e",js,node/"index.node",db)
    # Retain the original native notices and dynamic-symbol audit.
    # The previous probe expects a one-platform npm tarball; this private
    # audit tarball is not a publication artifact.
    audit=pathlib.Path(tmp)/"audit";shutil.copytree(node,audit)
    (audit/"package.json").write_text(json.dumps({"name":"plybyte","version":VERSION,"private":True,"main":"index.node"}))
    run("npm","pack","--ignore-scripts",cwd=audit)
    # Audit helper only needs a package name for symbol/notice checks;
    # old module coexistence is covered by the existing matrix.
    # The new package smoke verifies the native runtime and installed import.
    with zipfile.ZipFile(wheel) as z:
        for n in ("LICENSE","LICENSE-LMDB","LICENSE-HEED","LICENSE-SYS","NOTICE-LMDB","THIRD-PARTY-LICENSES.txt"):
            assert z.read("plybyte/"+n)==(src/n).read_bytes(),n
    (OUT/"report.json").write_text(json.dumps({"version":VERSION,"platform":PLATFORM,"wheel":wheel.name,"wheel_sha256":hashlib.sha256(wheel.read_bytes()).hexdigest(),"node_sha256":hashlib.sha256((node/"index.node").read_bytes()).hexdigest(),"installed_python_and_node_verified":True},indent=2)+"\n")
