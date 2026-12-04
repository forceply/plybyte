#!/usr/bin/env python3
"""Full chess-record interoperability, no published packages."""
import json,os,pathlib,shutil,subprocess,sys,hashlib
root=pathlib.Path(__file__).resolve().parent
repo=root.parents[1];out=pathlib.Path(sys.argv[1]).resolve();out.mkdir()
fixture=pathlib.Path(sys.argv[2]).resolve();work=out/"scratch";work.mkdir()
def run(*args,cwd=None):
    a=list(map(str,args))
    if a[0]=="npm" and os.name=="nt":a[0]=shutil.which("npm.cmd") or a[0]
    print("RUN",*a,flush=True)
    return subprocess.check_output(a,cwd=cwd,encoding="utf-8")
def hash(p):return hashlib.sha256(p.read_bytes()).hexdigest()
run(sys.executable,root/"prepare_official_binding.py",work/"sys")
tree=work/"tree";tree.mkdir()
# Extract only the committed public source. Never copy private corpora.
archive=subprocess.check_output(["git","archive","HEAD"],cwd=repo)
import tarfile,io
with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
    tar.extractall(tree,filter="data")
run(sys.executable,root/"prepare_integrated.py",tree,work/"sys")
src=tree/"research/lmdb-chess-binding-lab";manifest=src/"Cargo.toml"
with manifest.open("a") as f:f.write("\n[patch.crates-io]\nlmdb-master3-sys={path="+json.dumps(str(work/"sys"))+"}\n")
shutil.copyfile(repo/"LICENSE",src/"LICENSE")
shutil.copyfile(root/"upstream/1.0.3/LICENSE",src/"LICENSE-LMDB")
notices=[]
for n in ("mdb.c","midl.c","module.c","lmdb.h","midl.h"):
    s=(root/"upstream/1.0.3"/n).read_text(errors="replace");a=s.index("/*");b=s.index("*/",a)+2;notices.append(n+"\n"+s[a:b])
(src/"NOTICE-LMDB").write_text("\n\n".join(notices))
run("cargo","generate-lockfile","--manifest-path",manifest)
shutil.copyfile(src/"Cargo.lock",out/"Cargo.lock")
run(sys.executable,"-m","pip","install","maturin==1.9.4")
wheels=work/"wheels";wheels.mkdir()
run(sys.executable,"-m","maturin","build","--release","--locked","--manifest-path",manifest,"--out",wheels)
wheel,=wheels.glob("*.whl")
venv=work/"python";run(sys.executable,"-m","venv",venv);py=venv/("Scripts/python.exe" if os.name=="nt" else "bin/python")
run(py,"-m","pip","install","--no-deps",wheel)
run("cargo","build","--release","--locked","--manifest-path",manifest,"--features","node")
target=src/"target/release";binary=target/("plybyte_chess_probe.dll" if os.name=="nt" else "libplybyte_chess_probe.dylib" if sys.platform=="darwin" else "libplybyte_chess_probe.so")
npm=work/"npm";npm.mkdir();shutil.copyfile(binary,npm/"index.node")
(npm/"package.json").write_text(json.dumps({"name":"plybyte-chess-probe","version":"0.1.0","main":"index.node","private":True,"license":"MIT"}))
for n in ("LICENSE","LICENSE-LMDB","NOTICE-LMDB"):shutil.copyfile(src/n,npm/n)
run("npm","pack","--ignore-scripts",cwd=npm);tgz,=npm.glob("*.tgz")
consumer=work/"node";consumer.mkdir();(consumer/"package.json").write_text('{"name":"consumer","version":"0.0.0","private":true}')
run("npm","install","--ignore-scripts","--no-audit","--no-fund",tgz,cwd=consumer)
scenario=json.loads((fixture/"binding-scenario.json").read_text())
# Send JSON using stdin/file, not command-line size-limited payloads.
py_runner=work/"run.py";py_runner.write_text('import json,sys,plybyte_chess_probe as p\nassert p.native_version()=="1.0.3"\nprint(p.execute(sys.argv[1],open(sys.argv[2],encoding="utf-8").read()))\n')
node_runner=consumer/"run.cjs";node_runner.write_text('const p=require("plybyte-chess-probe");if(p.nativeVersion()!=="1.0.3")throw Error("version");console.log(p.execute(process.argv[2],require("fs").readFileSync(process.argv[3],"utf8")))\n')
req=work/"request.json";counts={}
def execute(lang,db,request,fail=False):
    req.write_text(json.dumps(request),encoding="utf-8")
    cmd=[py,py_runner,db,req] if lang=="python" else ["node",node_runner,db,req]
    proc=subprocess.run(list(map(str,cmd)),cwd=consumer,encoding="utf-8",capture_output=True,timeout=120)
    if fail:
        assert proc.returncode!=0,proc.stdout
        return None
    assert proc.returncode==0,proc.stderr
    counts[lang]=counts.get(lang,0)+1
    return json.loads(proc.stdout)
for writer,reader in [("python","node"),("node","python")]:
    db=work/(writer+"-chess.pbtest")
    sid=execute(writer,db,{"op":"create","source":scenario["source"],"games":scenario["games"]})["snapshot"]
    assert execute(reader,db,{"op":"read"})=={"snapshot":sid,"games":scenario["games"]}
    for case in scenario["queries"]:
        assert execute(reader,db,{"op":"query","query":case["query"]})==case["before"]
    # Force partial mutation failure; prior header and annotation must roll back.
    execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":scenario["replace"]},{"delete":999999}]},True)
    assert execute(writer,db,{"op":"read"})=={"snapshot":sid,"games":scenario["games"]}
    sid2=execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":scenario["replace"]},{"delete":scenario["delete"]}]})["snapshot"]
    execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":scenario["replace"]}]},True)
    assert execute(writer,db,{"op":"read"})=={"snapshot":sid2,"games":scenario["after"]}
    for case in scenario["queries"]:
        assert execute(writer,db,{"op":"query","query":case["query"]})==case["after"]
    for lang in (reader,writer):
        assert execute(lang,db,{"op":"verify"})=={"snapshot":sid2,"games":len(scenario["after"]),"native_version":"1.0.3"}
report={"native_version":"1.0.3","scenario_sha256":hash(fixture/"binding-scenario.json"),"games":len(scenario["games"]),"queries":len(scenario["queries"]),"operation_counts":counts,"rollback_verified":True,"stale_generation_rejected":True,"wheel_sha256":hash(wheel),"npm_sha256":hash(tgz),"qualification":"bounded same native transaction rebuild, not production incremental index; packages not published"}
(out/"report.json").write_text(json.dumps(report,indent=2))
shutil.rmtree(work)
