#!/usr/bin/env python3
"""Cross-architecture exchange of actual installed-package incremental schema images."""
import copy,hashlib,json,os,pathlib,shutil,subprocess,sys
mode, platform, artifacts, fixture, out=sys.argv[1:]
root=pathlib.Path(artifacts).resolve();out=pathlib.Path(out).resolve();out.mkdir()
work=out/"scratch";work.mkdir()
scenario=json.loads((pathlib.Path(fixture)/"binding-scenario.json").read_text(encoding="utf-8"))
platforms=("linux-x64","linux-arm64","mac-arm64","mac-x64","win-x64","win-arm64")
own=root/("chess-package-"+platform)
wheel,=own.glob("*.whl");tgz,=own.glob("*.tgz")
os.environ.update(PYTHONUTF8="1",PYTHONIOENCODING="utf-8")
def run(cmd,cwd=None):
    cmd=list(map(str,cmd))
    if cmd[0]=="npm" and os.name=="nt":cmd[0]=shutil.which("npm.cmd") or "npm"
    p=subprocess.run(cmd,cwd=cwd,capture_output=True,encoding="utf-8",errors="replace",timeout=120)
    if p.returncode:raise RuntimeError(f"{cmd[0]} rc={p.returncode}: {p.stderr[-4000:]}")
    return p.stdout
venv=work/"venv";run([sys.executable,"-m","venv",venv]);py=venv/("Scripts/python.exe" if os.name=="nt" else "bin/python")
run([py,"-m","pip","install","--no-deps",wheel])
node=work/"node";node.mkdir();(node/"package.json").write_text('{"name":"consumer","version":"0.0.0","private":true}',encoding="utf-8")
run(["npm","install","--ignore-scripts","--no-audit","--no-fund",tgz],node)
pyr=work/"exec.py";pyr.write_text('import sys,plybyte_chess_probe as p\nassert p.native_version()=="1.0.3"\nprint(p.execute(sys.argv[1],open(sys.argv[2],encoding="utf-8").read()))\n',encoding="utf-8")
jsr=node/"exec.cjs";jsr.write_text('const p=require("plybyte-chess-probe");if(p.nativeVersion()!=="1.0.3")throw Error("version");console.log(p.execute(process.argv[2],require("fs").readFileSync(process.argv[3],"utf8")))\n',encoding="utf-8")
def execute(lang,db,req):
    request=work/"request.json";request.write_text(json.dumps(req),encoding="utf-8")
    print(mode,platform,lang,db.name,req["op"],flush=True)
    return json.loads(run([py,pyr,db,request] if lang=="python" else ["node",jsr,db,request],node))
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def verify(lang,db):
    before=sha(db)
    state=execute(lang,db,{"op":"read","read_only":True})
    assert state["games"]==scenario["after"]
    assert execute(lang,db,{"op":"verify","read_only":True})=={"snapshot":state["snapshot"],"games":len(scenario["after"]),"native_version":"1.0.3"}
    for case in scenario["queries"][::max(1,len(scenario["queries"])//4)]:
        assert execute(lang,db,{"op":"query","query":case["query"],"read_only":True})==case["after"]
    for case in scenario["advanced"]:
        assert execute(lang,db,{"op":"fragment","query":case["query"],"read_only":True})==case["after"]
    assert sha(db)==before
    return state["snapshot"]
report={}
if mode=="consume":
    for producer in platforms:
        source=root/("chess-package-"+producer)
        origin=json.loads((source/"report.json").read_text(encoding="utf-8"))
        assert origin["scenario_sha256"]==sha(pathlib.Path(fixture)/"binding-scenario.json")
        for writer,reader in (("python","node"),("node","python")):
            name=producer+"-"+writer;db=work/(name+".pbtest")
            shutil.copyfile(source/(writer+"-sealed.pbtest"),db)
            original=sha(db);assert original==origin["sealed_sha256"][writer];sid=verify(reader,db)
            replacement=copy.deepcopy(scenario["after"][0]);replacement["line"]["initial_comments"].append("Cross-platform "+platform)
            changed=execute(reader,db,{"op":"apply","expected":sid,"changes":[{"replace":replacement}]})["snapshot"]
            restored=execute(writer,db,{"op":"apply","expected":changed,"changes":[{"replace":scenario["after"][0]}]})["snapshot"]
            assert restored["generation"]==sid["generation"]+2
            dst=out/(name+".pbtest")
            execute(writer,db,{"op":"compact","destination":str(dst)})
            assert verify(reader,dst)==restored
            report[name]={"input_sha256":original,"output_sha256":sha(dst),"snapshot":restored}
            (out/"report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
elif mode=="return":
    for consumer in platforms:
        src=root/("chess-consumer-"+consumer)
        expected=json.loads((src/"report.json").read_text(encoding="utf-8"))
        for lang in ("python","node"):
            name=platform+"-"+lang;db=work/(consumer+"-"+name+".pbtest")
            shutil.copyfile(src/(name+".pbtest"),db)
            assert sha(db)==expected[name]["output_sha256"]
            assert verify(lang,db)==expected[name]["snapshot"]
            report[consumer+"-"+lang]={"sha256":sha(db),"verified":True}
            (out/"report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
else:raise ValueError(mode)
shutil.rmtree(work)
