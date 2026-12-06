#!/usr/bin/env python3
"""Full chess-record interoperability, no published packages."""
import json,os,pathlib,shutil,subprocess,sys,hashlib,traceback,time
root=pathlib.Path(__file__).resolve().parent
repo=root.parents[1];out=pathlib.Path(sys.argv[1]).resolve();out.mkdir()
fixture=pathlib.Path(sys.argv[2]).resolve();work=out/"scratch";work.mkdir()
os.environ["PYTHONUTF8"]="1"
os.environ["PYTHONIOENCODING"]="utf-8"
def diagnostic(exc_type,exc,tb):
    (out/"failure.txt").write_text("".join(traceback.format_exception(exc_type,exc,tb)),encoding="utf-8")
    sys.__excepthook__(exc_type,exc,tb)
sys.excepthook=diagnostic
def run(*args,cwd=None):
    a=list(map(str,args))
    if a[0]=="npm" and os.name=="nt":a[0]=shutil.which("npm.cmd") or a[0]
    print("RUN",*a,flush=True)
    proc=subprocess.run(a,cwd=cwd,encoding="utf-8",errors="replace",stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    with (out/"build.log").open("a",encoding="utf-8") as f:f.write("RUN "+repr(a)+"\n"+proc.stdout+"\n")
    print(proc.stdout[-8000:],flush=True)
    proc.check_returncode()
    return proc.stdout
def hash(p):return hashlib.sha256(p.read_bytes()).hexdigest()
tree=work/"tree";tree.mkdir()
# Extract only the committed public source. Never copy private corpora.
archive=subprocess.check_output(["git","archive","HEAD"],cwd=repo)
import tarfile,io
with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
    tar.extractall(tree,filter="data")
src=tree/"research/lmdb-chess-binding-lab";manifest=src/"Cargo.toml"
shutil.copyfile(repo/"LICENSE",src/"LICENSE")
shutil.copyfile(repo/"docs/native-developer-preview.md",src/"README.md")
shutil.copyfile(repo/"vendor/heed3/LICENSE",src/"LICENSE-HEED")
shutil.copyfile(repo/"vendor/lmdb-master3-sys/LICENSE-APACHE",src/"LICENSE-SYS")
shutil.copyfile(root/"upstream/1.0.3/LICENSE",src/"LICENSE-LMDB")
notices=[]
for n in ("mdb.c","midl.c","module.c","lmdb.h","midl.h"):
    s=(root/"upstream/1.0.3"/n).read_text(errors="replace");a=s.index("/*");b=s.index("*/",a)+2;notices.append(n+"\n"+s[a:b])
(src/"NOTICE-LMDB").write_text("\n\n".join(notices))
assert (src/"Cargo.lock").is_file(), "pinned binding lockfile required"
shutil.copyfile(src/"Cargo.lock",out/"Cargo.lock")
run(sys.executable,repo/"scripts/dependency-notices.py",manifest,src,"--features","python,node")
shutil.copyfile(src/"dependency-licenses.json",out/"dependency-licenses.json")

run(sys.executable,"-m","pip","install","maturin==1.9.4")
wheels=work/"wheels";wheels.mkdir()
run(sys.executable,"-m","maturin","build","--release","--locked","--manifest-path",manifest,"--out",wheels)
wheel,=wheels.glob("*.whl")
venv=work/"python";run(sys.executable,"-m","venv",venv);py=venv/("Scripts/python.exe" if os.name=="nt" else "bin/python")
run(py,"-m","pip","install","--no-deps",wheel)
run("cargo","build","--release","--locked","--manifest-path",manifest,"--features","node")
target=src/"target/release";binary=target/("plybyte_chess_probe.dll" if os.name=="nt" else "libplybyte_chess_probe.dylib" if sys.platform=="darwin" else "libplybyte_chess_probe.so")
npm=work/"npm";npm.mkdir();shutil.copyfile(binary,npm/"index.node")
target_info=json.loads(run("node","-p","JSON.stringify({os:process.platform,cpu:process.arch})").strip())
(npm/"package.json").write_text(json.dumps({"name":"plybyte-chess-probe","version":"0.1.0","main":"index.node","private":True,"license":"MIT","os":[target_info["os"]],"cpu":[target_info["cpu"]]}))
shutil.copyfile(repo/"docs/native-developer-preview.md",npm/"README.md")
for n in ("LICENSE","LICENSE-LMDB","NOTICE-LMDB","LICENSE-HEED","LICENSE-SYS","THIRD-PARTY-LICENSES.txt"):shutil.copyfile(src/n,npm/n)
run("npm","pack","--ignore-scripts",cwd=npm);tgz,=npm.glob("*.tgz")
run(sys.executable,repo/"scripts/preview-distribution-audit.py","--wheel",wheel,"--npm",tgz,"--old-source",root/"upstream/0.9.37","--output",out/"distribution-audit.json")
consumer=work/"node";consumer.mkdir();(consumer/"package.json").write_text('{"name":"consumer","version":"0.0.0","private":true}')
run("npm","install","--ignore-scripts","--no-audit","--no-fund",tgz,cwd=consumer)
scenario=json.loads((fixture/"binding-scenario.json").read_text(encoding="utf-8"))
# Send JSON using stdin/file, not command-line size-limited payloads.
py_runner=work/"run.py";py_runner.write_text('import json,sys,plybyte_chess_probe as p\nassert p.native_version()=="1.0.3"\nr=open(sys.argv[2],encoding="utf-8").read()\nprint((p.preview_execute if json.loads(r).get("preview") else p.execute)(sys.argv[1],r))\n')
node_runner=consumer/"run.cjs";node_runner.write_text('const p=require("plybyte-chess-probe");if(p.nativeVersion()!=="1.0.3")throw Error("version");const r=require("fs").readFileSync(process.argv[3],"utf8");console.log((JSON.parse(r).preview?p.previewExecute:p.execute)(process.argv[2],r))\n')
req=work/"request.json";counts={}
def execute(lang,db,request,fail=False):
    print("EXEC",lang,db.name,request["op"],"expected_failure",fail,flush=True)
    req.write_text(json.dumps(request),encoding="utf-8")
    cmd=[py,py_runner,db,req] if lang=="python" else ["node",node_runner,db,req]
    proc=subprocess.run(list(map(str,cmd)),cwd=consumer,encoding="utf-8",capture_output=True,timeout=120)
    with (out/"operations.log").open("a",encoding="utf-8") as f:f.write(f"{lang} {db.name} {request['op']} rc={proc.returncode} expected_failure={fail}\n"+proc.stderr[-4000:]+"\n")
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
    for case in scenario["advanced"]:
        for prune in (False,True):
            assert execute(reader,db,{"op":"fragment","query":case["query"],"prune":prune})==case["before"]
        page=execute(reader,db,{"op":"fragment","query":case["query"],"limit":23})
        assert page=={"rows":case["before"]["rows"][:23],"total":case["before"]["total"]}
    # Cross-language generation-bound cursor, including exact totals.
    for case in scenario["queries"]:
        after=None; rows=[]
        while True:
            page=execute(reader,db,{"op":"page","query":case["query"],"page":{"limit":23,"after":after,"exact_total":True},"read_only":True})
            rows.extend(page["rows"]);assert page["exact_total"]==len(case["before"]["rows"])
            after=page["next"]
            if after is None:break
        assert rows==case["before"]["rows"]
    execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":scenario["replace"]}],"cancelled":True},True)
    assert execute(writer,db,{"op":"read"})=={"snapshot":sid,"games":scenario["games"]}
    # Force partial mutation failure; prior header and annotation must roll back.
    execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":scenario["replace"]},{"delete":999999}]},True)
    assert execute(writer,db,{"op":"read"})=={"snapshot":sid,"games":scenario["games"]}
    sid2=execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":scenario["replace"]},{"delete":scenario["delete"]}]})["snapshot"]
    execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":scenario["replace"]}]},True)
    assert execute(writer,db,{"op":"read"})=={"snapshot":sid2,"games":scenario["after"]}
    for case in scenario["queries"]:
        assert execute(writer,db,{"op":"query","query":case["query"]})==case["after"]
    for case in scenario["advanced"]:
        assert execute(writer,db,{"op":"fragment","query":case["query"]})==case["after"]
    for lang in (reader,writer):
        assert execute(lang,db,{"op":"verify"})=={"snapshot":sid2,"games":len(scenario["after"]),"native_version":"1.0.3"}
    # The compacted file uses the same authoritative schema, not an export codec.
    sealed=work/(writer+"-sealed.pbtest")
    assert execute(reader,db,{"op":"compact","destination":str(sealed)})["bytes"]==sealed.stat().st_size
    before_hash=hash(sealed)
    assert execute(writer,sealed,{"op":"read","read_only":True})=={"snapshot":sid2,"games":scenario["after"]}
    execute(writer,sealed,{"op":"apply","expected":sid2,"changes":[{"replace":scenario["replace"]}],"read_only":True},True)
    assert hash(sealed)==before_hash
    shutil.copyfile(sealed,out/(writer+"-sealed.pbtest"))
# Public API application workflow in installed language consumers.
preview=work/"public-preview.pbtest"
def pv(lang,op,**kw):
    return execute(lang,preview,{"op":op,"preview":True,**kw})
sid=pv("python","create",preset="compact")["snapshot"]
sid=pv("node","import_pgn",pgn='[White "Alpha"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 {comment} (1. d4 d5 (1... Nf6)) e5 *\n')["snapshot"]
q={"filter":"All","position":{"position":{"Exact":"Standard"},"scope":"Mainline","occurrences":"FirstPerGame"},"sort":"Id"}
page={"limit":25,"after":None,"exact_total":True}
before=pv("python","page",query=q,page=page)
assert before["exact_total"]==1
record=pv("node","record",id=1)
assert "comment" in json.dumps(record)
cap=pv("python","capabilities")
assert cap==pv("node","capabilities")
assert cap["writable"] and cap["line_projection"] and cap["ordered_headers"]
assert not cap["borrowed_mainline"] and not cap["borrowed_variations"]
assert cap["format_revision"]==6 and cap["runtime"]==[1,0,3]
assert cap["durable_mutation_receipts"] and cap["adaptive_opening_selection"]
assert cap["independent_process_sharing"] == (sys.platform != "win32")
assert pv("node","capabilities",read_only=True)["writable"] is False
headers=pv("node","headers",ids=[1,1,1])
assert headers==[record["game"]["header"]]*3
assert pv("python","headers",ids=[1]*1024)==[headers[0]]*1024
assert pv("python","headers",ids=[])==[]
execute("node",preview,{"preview":True,"op":"headers","ids":[999999]},True)
execute("python",preview,{"preview":True,"op":"headers","ids":[1]*10001},True)
lines=pv("node","lines",id=1,variations=True)
assert lines==pv("python","lines",id=1,variations=True)
def flatten(line,path=()):
    result=[]
    for i,move in enumerate(line["moves"]):
        for j,alt in enumerate(move["alternatives"]):
            p=path+(i,j)
            result.append({"path":list(p),"moves":[n["word"] for n in alt["moves"]]})
            result.extend(flatten(alt,p))
    return result
assert lines["start"]==record["game"]["start"]
assert lines["moves"]==[n["word"] for n in record["game"]["line"]["moves"]]
assert lines["variations"]==flatten(record["game"]["line"]) and len(lines["variations"])==2
assert pv("python","lines",id=1)["variations"]==[]
opening=pv("python","opening",query=q)
frag=pv("node","fragment",look="Pe4")
for preset in ("personal","reference","compact"):
    sid=pv("python","indexes",preset=preset)["snapshot"]
    assert pv("node","page",query=q,page=page)["rows"]==before["rows"]
    assert pv("node","opening",query=q)==opening
    assert pv("python","fragment",look="Pe4")["rows"]==frag["rows"]
sid=pv("python","opening_cache",starts=["Standard"])["snapshot"]
assert pv("node","opening",query=q)==opening
record["game"]["header"]["white"]["name"]="Edited"
sid=pv("node","replace",record=record,expected=sid)["snapshot"]
assert pv("python","record",id=1)==record
assert pv("node","verify")["count"]==1
cached=pv("node","opening",query=q)
assert pv("node","opening_cache",starts=[])["positions"]==0
assert pv("python","opening",query=q)==cached
assert "Edited" in pv("python","export")["jsonl"]
# Ordinary application workflow with explicit advanced options, atomic
# typed insertion/deletion, cancellation, streamed file exchange, and
# independent index flags. No diagnostic API is used here.
assert pv("node","stats")["records"]==1
strict=pv("python","fragment",look="Pe4",exclude="Pd4",first=1,last=2,numbering="relative",variations=True,filter={"Text":{"field":"White","mode":"Exact","value":"Edited"}},page=page)
assert strict["exact_total"]==1
sid=pv("python","snapshot")["snapshot"]
ins=pv("node","insert",expected=sid,record=record)
assert len(ins["inserted"])==1
id2=ins["inserted"][0]
assert pv("python","stats")["records"]==2
execute("python",preview,{"preview":True,"op":"commit","expected":ins["snapshot"],"changes":[{"delete":id2},{"delete":999999}]},True)
assert pv("node","stats")["records"]==2
sid=pv("node","commit",expected=ins["snapshot"],changes=[{"delete":id2}])["snapshot"]
execute("python",preview,{"preview":True,"op":"delete","expected":ins["snapshot"],"id":1},True)
assert pv("node","stats")["records"]==1
# Recover the same persisted native outcome across installed language APIs.
key=[19]*16
request={"expected":sid,"key":key,"changes":[{"insert":record}]}
assert pv("python","mutation_receipt",key=key,read_only=True) is None
receipt=pv("node","commit_idempotent",**request)
assert pv("python","commit_idempotent",**request)==receipt
assert pv("python","mutation_receipt",key=key,read_only=True)==receipt
assert pv("node","stats")["records"]==2
execute("node",preview,{"preview":True,"op":"commit_idempotent","expected":sid,"key":key,"changes":[{"delete":1}]},True)
execute("python",preview,{"preview":True,"op":"commit_idempotent","key":key,"changes":[{"insert":record}]},True)
sid=pv("python","delete",expected=receipt["snapshot"],id=receipt["inserted"][0])["snapshot"]
assert pv("node","commit_idempotent",**request)==receipt
assert pv("node","snapshot")["snapshot"]==sid
assert pv("python","stats")["records"]==1
assert pv("node","update_opening_cache_selection",starts=["Standard"])["positions"]==1
assert pv("python","opening",query=q)==cached
assert pv("python","update_opening_cache_selection",starts=[])["positions"]==0
sid=pv("node","snapshot")["snapshot"]
execute("node",preview,{"preview":True,"op":"fragment","look":"Pe4","cancelled":True},True)
dst=work/"public-export.jsonl"
assert pv("python","export_file",destination=str(dst))["bytes"]==dst.stat().st_size
other=work/"public-import.pbtest"
def ov(lang,op,**kw):return execute(lang,other,{"op":op,"preview":True,**kw})
ov("node","create",preset={"metadata":True,"exact_positions":False,"advanced_search":True})
assert ov("python","import_file",source=str(dst),batch=1)["committed"]==1
assert ov("node","record",id=1)==pv("python","record",id=1)
assert ov("python","verify")["count"]==1
assert pv("node","rebuild_indexes",expected=sid)["snapshot"]["source"]==sid["source"]
# Map bounds and cancellation at the installed transport boundary.
bad=work/"invalid-map.pbtest"
execute("python",bad,{"preview":True,"op":"create","preset":"compact","map_bytes":1048577},True)
assert not bad.exists()
bounded=work/"bounded.pbtest"
def bv(lang,op,**kw):return execute(lang,bounded,{"op":op,"preview":True,"map_bytes":64*1024*1024,**kw})
bv("node","create",preset="compact")
pgn_file=work/"streamed.pgn"
pgn_file.write_text('[White "Streamed"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 e5 *\n',encoding="utf-8")
assert bv("python","import_file",source=str(pgn_file),batch=1)["committed"]==1
assert bv("node","stats")["records"]==1
execute("node",bounded,{"preview":True,"op":"fragment","look":"Pe4","deadline_ms":0},True)
execute("python",bounded,{"preview":True,"op":"import_file","source":str(pgn_file),"batch":2049},True)
execute("node",bounded,{"preview":True,"op":"delete","id":1,"read_only":True},True)
assert bv("python","verify")["count"]==1
# Export the streamed PGN and validate a second streamed import using the
# ordinary API. Strict PGN export can reject metadata not representable
# in PGN; this minimal record is deliberately representable.
pgn_dest=work/"streamed-export.pgn"
assert bv("node","export_file",destination=str(pgn_dest))["bytes"]==pgn_dest.stat().st_size
execute("python",bounded,{"preview":True,"op":"export_file","destination":str(pgn_dest)},True)
assert bv("python","verify")["count"]==1
# Reuse the hash-verified public native corpus produced by the fixture job.
# Both installed languages execute the same native Rust importer.
native=pathlib.Path(sys.argv[3]).resolve() if len(sys.argv)>3 else None
native_imports={}
if native is not None:
    registered=json.loads((repo/"benchmarks/upstream/native-manifest.json").read_text())["tiers"]["smoke"]
    for name,member in registered["members"].items():
        assert (native/name).stat().st_size==member["bytes"]
        assert hash(native/name)==member["sha256"]
    for fmt,lang in (("cbh","python"),("2cbh","node")):
        dest=work/(fmt+"-public-import.pbtest")
        execute(lang,dest,{"preview":True,"op":"create","preset":"compact"})
        t=time.monotonic()
        result=execute(lang,dest,{"preview":True,"op":"import_file","source":str(native/(registered["stem"]+"."+fmt)),"batch":128})
        import_seconds=time.monotonic()-t
        assert result["committed"]==registered["games"]
        otherlang="node" if lang=="python" else "python"
        assert execute(otherlang,dest,{"preview":True,"op":"verify"})["count"]==registered["games"]
        first=execute(otherlang,dest,{"preview":True,"op":"page","query":q,"page":page})
        native_imports[fmt]={"committed":result["committed"],"initial_total":first["exact_total"],"writer":lang,"reader":otherlang,"import_seconds":import_seconds}
    assert native_imports["cbh"]["initial_total"]==native_imports["2cbh"]["initial_total"]
# Optionally verify images produced by other architectures using installed packages.
# A second matrix can reuse the exact wheel and tarball rather than rebuild.
shutil.copyfile(wheel,out/wheel.name)
shutil.copyfile(tgz,out/tgz.name)
report={"native_imports":native_imports,"native_version":"1.0.3","scenario_sha256":hash(fixture/"binding-scenario.json"),"games":len(scenario["games"]),"queries":len(scenario["queries"]),"advanced_queries":len(scenario["advanced"]),"operation_counts":counts,"public_preview_verified":True,"rollback_verified":True,"read_only_compact_verified":True,"pagination_verified":True,"pre_cancel_verified":True,"stale_generation_rejected":True,"wheel_sha256":hash(wheel),"npm_sha256":hash(tgz),"sealed_sha256":{lang:hash(out/(lang+"-sealed.pbtest")) for lang in ("python","node")},"qualification":"incremental native split records and P3 posting deltas; packages not published"}
(out/"report.json").write_text(json.dumps(report,indent=2))
shutil.rmtree(work)
