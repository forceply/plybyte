#!/usr/bin/env python3
"""Paired external OCGDB vs packed PGN import/export. Only rank verified common
standard mainline + result semantics; do not claim annotation or metadata
fidelity. Output is ordinary PGN. No competitor code embedded in PlyByte.
"""
import hashlib,json,pathlib,shutil,subprocess,sys,time,statistics
helper,ocgdb,source,root,report=map(pathlib.Path,sys.argv[1:])
root.mkdir()
def run(args,log):
    t=time.perf_counter_ns()
    with log.open("wb") as f:
        subprocess.run([str(x) for x in args],stdout=f,stderr=subprocess.STDOUT,check=True,timeout=300)
    return time.perf_counter_ns()-t
def identity(p):
    return json.loads(subprocess.check_output([str(helper),"digest",str(p)],timeout=300))
pgn=root/"common.pgn"
run([helper,"prepare",source,pgn],root/"prepare.json")
expected=json.loads((root/"prepare.json").read_text())
d=expected["selected"];assert d["games"]>0
results={"selection":expected,"scope":"fresh subprocess wall time; same PGN; ordered canonical mainline/result digest; no annotation/metadata equivalence claim; single worker; close files before timing export","input_bytes":pgn.stat().st_size,"input_sha256":hashlib.file_digest(pgn.open("rb"),"sha256").hexdigest(),"runs":[]}
def save():report.write_text(json.dumps(results,indent=2)+"\n")
save()
for rep in range(5):
    for mode in (["packed","ocgdb"] if rep%2==0 else ["ocgdb","packed"]):
        scratch=root/f"{rep}-{mode}";scratch.mkdir()
        db=scratch/("db.ocgdb.db3" if mode=="ocgdb" else "db")
        output=scratch/"out.pgn"
        entry={"mode":mode,"pair":rep,"status":"running"}
        results["runs"].append(entry);save()
        try:
            if mode=="packed":
                entry["import_ns"]=run([helper,"import",pgn,db,str(d["games"])],scratch/"import.log")
                entry["bytes"]=sum(p.stat().st_size for p in db.rglob("*") if p.is_file())
                entry["export_ns"]=run([helper,"export",db,output],scratch/"export.log")
            else:
                entry["import_ns"]=run([ocgdb,"-create","-pgn",pgn,"-db",db,"-cpu","1","-o","moves2"],scratch/"import.log")
                entry["bytes"]=sum(p.stat().st_size for p in scratch.glob("db.ocgdb.db3*") if p.is_file())
                entry["export_ns"]=run([ocgdb,"-export","-db",db,"-pgn",output],scratch/"export.log")
            entry["actual"]=identity(output)
            if entry["actual"]!=d:raise ValueError("ordered move/result digest mismatch")
            entry["status"]="ok"
        except Exception as e:
            entry["status"]="failed";entry["error"]=str(e)
            for f in ("import.log","export.log"):
                p=scratch/f
                if p.exists():entry[f]=p.read_text(errors="replace")[-4000:]
            save()
            raise
        finally:
            # Exact fresh scratch child; never delete original fixture.
            shutil.rmtree(scratch)
        save()
results["medians"]={m:{k:statistics.median(r[k] for r in results["runs"] if r["mode"]==m) for k in ("import_ns","export_ns","bytes")} for m in ("packed","ocgdb")}
save()
