#!/usr/bin/env python3
"""Candidate-only pristine native substitution and two-version CLI exchange."""
import hashlib,json,pathlib,shutil,subprocess,sys,tempfile
root=pathlib.Path(__file__).resolve().parents[1]
bench=root/"benchmarks/lmdb-qualification"
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def stage():
    m=json.loads((bench/"upstream-1.0.4.json").read_text())
    dest=root/"vendor/lmdb-master3-sys/lmdb/libraries/liblmdb"
    for name,h in m["files"].items():
        p=bench/"upstream/1.0.4"/name
        assert sha(p)==h,name
        if name!="CHANGES":shutil.copyfile(p,dest/name)
    # Only the isolated runner checkout has candidate guards. Existing Heed
    # commit/abort implementation remains unchanged.
    for p in ("crates/plybyte-native/src/unified_api.rs","crates/plybyte/tests/native_preview.rs","crates/plybyte/examples/preview_multiprocess.rs"):
        f=root/p;s=f.read_text()
        assert "(1, 0, 3)" in s
        f.write_text(s.replace("(1, 0, 3)","(1, 0, 4)").replace("official LMDB 1.0.3 required","official LMDB 1.0.4 required"))
    f=root/"scripts/native-preview-cli.py";f.write_text(f.read_text().replace("native LMDB 1.0.3","native LMDB 1.0.4"))
    print(json.dumps(m))
def run(exe,*args):
    return subprocess.check_output([str(exe),*map(str,args)],text=True,encoding="utf-8")
def js(exe,*args):return json.loads(run(exe,*args))
def export(exe,db,out):
    run(exe,"export",db,out);return sha(out)
def produce(exe,version,out):
    out.mkdir(parents=True,exist_ok=True)
    assert f"native LMDB {version}" in run(exe,"contract")
    with tempfile.TemporaryDirectory() as tmp:
        t=pathlib.Path(tmp);db=t/"source.pb";pgn=t/"fixture.pgn";starts=t/"starts.json"
        pgn.write_text('[Event "Test"]\n[White "Alpha"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 {main comment} (1. d4 d5 {variation comment}) e5 2. Nf3 Nc6 *\n\n[White "Gamma"]\n[Black "Delta"]\n[Result "1-0"]\n\n1. d4 d5 1-0\n',encoding="utf-8")
        starts.write_text('["Standard"]')
        js(exe,"create",db,"reference");js(exe,"import",db,pgn)
        js(exe,"opening-cache",db,starts);js(exe,"verify",db)
        output=out/f"{version}.pb"
        js(exe,"compact",db,output)
        report={"runtime":version,"physical_sha256":sha(output),"logical_sha256":export(exe,output,t/"records.jsonl"),"opening":js(exe,"opening",output),"fragment_rows":js(exe,"fragment",output,"Pd4",1,40,10)["rows"]}
        (out/f"{version}.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
def consume(exe,version,inputs,out):
    assert f"native LMDB {version}" in run(exe,"contract")
    out.mkdir(parents=True,exist_ok=True);rows=[]
    for p in sorted(inputs.glob("producer-*/*.pb")):
        origin=json.loads(p.with_suffix(".json").read_text())
        assert sha(p)==origin["physical_sha256"]
        with tempfile.TemporaryDirectory() as tmp:
            t=pathlib.Path(tmp);db=t/"copy.pb";shutil.copyfile(p,db)
            assert export(exe,db,t/"before.jsonl")==origin["logical_sha256"]
            assert js(exe,"opening",db)==origin["opening"]
            assert js(exe,"fragment",db,"Pd4",1,40,10)["rows"]==origin["fragment_rows"]
            record=js(exe,"get",db,1);original=json.loads(json.dumps(record))
            record["game"]["header"]["white"]["name"]="Cross runtime"
            edit=t/"edit.json";edit.write_text(json.dumps(record),encoding="utf-8")
            js(exe,"replace",db,edit)
            assert js(exe,"get",db,1)==record
            edit.write_text(json.dumps(original),encoding="utf-8")
            js(exe,"replace",db,edit);js(exe,"verify",db)
            compact=t/"compact.pb";js(exe,"compact",db,compact)
            assert export(exe,compact,t/"after.jsonl")==origin["logical_sha256"]
            assert js(exe,"opening",compact)==origin["opening"]
            rows.append({"producer":p.parent.name,"runtime":origin["runtime"],"consumer_runtime":version,"verified":True})
    assert len(rows)==12,rows
    (out/f"consumer-{version}.json").write_text(json.dumps(rows,indent=2)+"\n")
def mixed(binaries,out,controls=False):
    # Use the same legal fixture and workload for all arms. Keep failures
    # separately and continue testing the remaining pairs.
    out.mkdir(parents=True,exist_ok=True)
    pairs=[("1.0.3","1.0.4"),("1.0.4","1.0.3")]
    if controls:
        pairs=[("1.0.3","1.0.3"),("1.0.4","1.0.4")]+pairs
    results=[]
    with tempfile.TemporaryDirectory() as tmp:
        fixture=pathlib.Path(tmp)/"mixed.pgn"
        fixture.write_text('[White "Alpha"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 (1. d4 d5) e5 *\n\n[White "Gamma"]\n[Black "Delta"]\n[Result "*"]\n\n1. d4 d5 *\n',encoding="utf-8")
        for reader,writer in pairs:
            destination=out/f"reader-{reader}-writer-{writer}"
            destination.mkdir(exist_ok=True)
            row={"reader":reader,"writer":writer,"complete":False}
            try:
                proc=subprocess.run([sys.executable,str(root/"scripts/native-preview-multiprocess.py"),
                    str(binaries/f"helper-{reader}.exe"),str(binaries/f"{reader}.exe"),
                    str(fixture),str(destination),str(binaries/f"helper-{writer}.exe")],
                    stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=240)
                (destination/"driver.log").write_text(proc.stdout,encoding="utf-8")
                row["returncode"]=proc.returncode
                if proc.returncode==0:
                    report=json.loads((destination/"report.json").read_text())
                    row["complete"]=bool(report["complete"] and report["held"]["old_reader_unchanged"])
            except (subprocess.TimeoutExpired, OSError, ValueError, KeyError) as exc:
                row["error"]=str(exc)
            results.append(row)
            (destination/"runtime-pair.json").write_text(json.dumps(row,indent=2)+"\n")
            (out/"matrix.json").write_text(json.dumps(results,indent=2)+"\n")
    if not all(r["complete"] for r in results):
        raise RuntimeError("Native runtime coordination failed; see matrix and per-arm evidence")
mode=sys.argv[1]
if mode=="stage":stage()
elif mode=="produce":produce(pathlib.Path(sys.argv[2]).resolve(),sys.argv[3],pathlib.Path(sys.argv[4]).resolve())
elif mode=="consume":consume(pathlib.Path(sys.argv[2]).resolve(),sys.argv[3],pathlib.Path(sys.argv[4]).resolve(),pathlib.Path(sys.argv[5]).resolve())
elif mode in ("mixed","controls"):mixed(pathlib.Path(sys.argv[2]).resolve(),pathlib.Path(sys.argv[3]).resolve(),mode=="controls")
else:raise ValueError(mode)
