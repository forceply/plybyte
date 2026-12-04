#!/usr/bin/env python3
"""Isolate physical layout changes: same official runtime, input and summary.
No CBVault performance rerun, no additional summary profiles.
"""
import argparse,hashlib,json,pathlib,subprocess

def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def main():
    p=argparse.ArgumentParser()
    for k in ("canonical","mapping","before","after","before-probe","after-probe","scratch","out"):
        p.add_argument("--"+k,type=pathlib.Path,required=True)
    p.add_argument("--games",type=int,required=True)
    a=p.parse_args();a.out.mkdir(parents=True,exist_ok=True);a.scratch.mkdir()
    with a.mapping.open() as f:
        count=0
        for count,line in enumerate(f,1):
            assert line.strip()==f"{count},{count}",count
        assert count==a.games
    expected=sha(a.canonical)
    report={"games":a.games,"canonical_sha256":expected,"mapping_sha256":sha(a.mapping),
            "summary_profile":"sparse-early32-terminal","arms":{},"complete":False}
    def save():(a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    def run(exe,*args):
        proc=subprocess.run([str(exe),*map(str,args)],check=True,capture_output=True,text=True,timeout=9000)
        return json.loads(proc.stdout)
    for arm,exe,probe in (("before",a.before,a.before_probe),("after",a.after,a.after_probe)):
        path=a.scratch/(arm+".db")
        resource=a.out/(arm+".build.resources.txt")
        proc=subprocess.run(["/usr/bin/time","-v","-o",str(resource),str(exe),"create",str(path),str(a.canonical),"sparse-early32-terminal"],check=True,capture_output=True,text=True,timeout=9000)
        build=json.loads(proc.stdout)
        assert build["native_version"]=="1.0.3" and build["games"]==a.games
        compact=pathlib.Path(build["compact_path"])
        assert compact.stat().st_size==build["physical_bytes"]
        path.unlink();lock=pathlib.Path(str(path)+"-lock")
        if lock.exists():lock.unlink()
        r=report["arms"][arm]={"build":build,"binary_sha256":sha(exe),"probe_sha256":sha(probe)}
        r["logical"]=run(probe,compact)
        assert r["logical"]["games"]==a.games and r["logical"]["logical_sha256"]==expected
        assert r["logical"]["snapshot"]==build["snapshot"]
        r["exact"]=run(exe,"exact-regression",compact)
        save()
        r["edits"]=run(exe,"repeated-edits",compact)
        assert r["edits"]["pinned_reader_verified"]
        r["restored"]=run(probe,compact)
        assert r["restored"]["games"]==a.games and r["restored"]["logical_sha256"]==expected
        save()
        compact.unlink();lock=pathlib.Path(str(compact)+"-lock")
        if lock.exists():lock.unlink()
    before,after=(report["arms"][k] for k in ("before","after"))
    assert before["build"]["summary_bytes"]==after["build"]["summary_bytes"]
    assert before["build"]["early_bytes"]==after["build"]["early_bytes"]
    def identities(r):return [(c["case"],c["total"],c["sha256"]) for c in r["exact"]["cases"]]
    assert identities(before)==identities(after)
    report["physical_delta_bytes"]=after["build"]["physical_bytes"]-before["build"]["physical_bytes"]
    report["physical_savings_percent"]=100*(1-after["build"]["physical_bytes"]/before["build"]["physical_bytes"])
    report["complete"]=True;save()
if __name__=="__main__":main()
