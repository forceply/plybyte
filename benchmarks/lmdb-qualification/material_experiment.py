#!/usr/bin/env python3
"""Matched native material arms and pinned corrected CBVault comparison."""
import hashlib,json,pathlib,statistics,subprocess,sys,shutil,time,os,signal
root=pathlib.Path(sys.argv[1]);tier=sys.argv[2]
manifest=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())["tiers"][tier]
source=root/"corpus"/"native"/(manifest["stem"]+".2cbh")
db=root/"material.db";copy=root/"material.compacted"
out=pathlib.Path("evidence")
combined_only="--combined-only" in sys.argv[3:]
combined=(root/"native-combined").is_file()
def run(name,cmd):
    with (out/(name+".json")).open("w") as f:
        proc=subprocess.Popen(["/usr/bin/time","-v","-o",str(out/(name+".resources.txt")),*map(str,cmd)],stdout=f,start_new_session=True)
        while proc.poll() is None:
            if shutil.disk_usage(root).free<512*1024**2:
                os.killpg(proc.pid,signal.SIGTERM);proc.wait()
                raise RuntimeError("disk floor")
            time.sleep(.25)
        if proc.returncode:raise subprocess.CalledProcessError(proc.returncode,cmd)
    return json.loads((out/(name+".json")).read_text())
assert shutil.disk_usage(root).free>4*1024**3
build=run("build",[root/"builder",source,db,copy,"personal","fresh"])
assert build["measurement"]["records"]==manifest["games"]
db.unlink()
lock=pathlib.Path(str(db)+"-lock")
if lock.exists():lock.unlink()
if combined_only:
    assert combined
    d=run("combined",[root/"native-combined",copy,tier])
    assert d["complete"] and d["games"]==manifest["games"]
    (out/"report.json").write_text(json.dumps({"complete":True,"tier":tier,"archive_sha256":manifest["sha256"],"build":build,"combined":d},indent=2)+"\n")
    copy.unlink()
    lock=pathlib.Path(str(copy)+"-lock")
    if lock.exists():lock.unlink()
    sys.exit(0)
native=run("native",[root/"native-material",copy,tier])
assert native["complete"] and native["games"]==manifest["games"]
cases={
"rook":["--white-material","Q0 R1 M0","--black-material","Q0 R1 M0"],
"pawn_end":["--white-material","Q0 R0 M0","--black-material","Q0 R0 M0"],
"backward":["--white-material","Q0 R0 M0","--black-material","Q0 R0 M0","--white-pawns","backward","--material-flags","ignore-colours"],
"passed":["--white-pawns","passed,!doubled","--material-length","3"],
"difference":["--white-material","R2","--black-material","R-1 P1","--material-flags","difference,ignore-colours"],
"total":["--white-material","Q0 T4","--material-flags","total"],
"early":["--white-material","P7","--material-last","1"],
"symmetry":["--material-flags","symmetric,both-wings","--material-length","5"],
}
report={"complete":False,"tier":tier,"archive_sha256":manifest["sha256"],"build":build,"native":native,"cbvault":[]}
def save():(out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
save()
for r in native["rows"]:
    if r["occurrences"]!="FirstPerGame":continue
    timings=[]
    for rep in range(4):
        d=run(f'cbvault-{r["id"]}-{rep}',[root/"cbvault-cli","search",source,*cases[r["id"]],"--threads","1","--ids-only","--limit","0","--json"])
        assert d["complete"] and d["failed"]==0 and d["records"]==manifest["games"]
        assert d["ids"]==sorted(set(d["ids"]))
        h=hashlib.sha256(b"".join(i.to_bytes(4,"little") for i in d["ids"])).hexdigest()
        assert (d["matches"],h)==(r["identity"]["matches"],r["identity"]["ids_sha256"]),(r["id"],"CBVault membership mismatch")
        if rep:timings.append(d["seconds"])
    report["cbvault"].append({"id":r["id"],"median_seconds":statistics.median(timings),"samples":timings});save()
if combined:
    d=run("combined",[root/"native-combined",copy,tier])
    assert d["complete"] and d["games"]==manifest["games"]
    report["combined"]=d
report["complete"]=True;save()
copy.unlink()
lock=pathlib.Path(str(copy)+"-lock")
if lock.exists():lock.unlink()
