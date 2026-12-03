#!/usr/bin/env python3
"""Check direct, borrowed mainline projection across the two pinned native formats."""
import hashlib,json,pathlib,subprocess,sys
exe,tier,directory,output=sys.argv[1:]
m=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())["tiers"][tier]
reports={}
for ext in ("cbh","2cbh"):
    proc=subprocess.Popen([exe,str(pathlib.Path(directory)/f'{m["stem"]}.{ext}')],stdout=subprocess.PIPE)
    h=hashlib.sha256();games=plies=0
    for line in proc.stdout:
        row=json.loads(line)
        games+=1;plies+=len(row["moves"])
        h.update(line)
    if proc.wait():raise SystemExit(f"{ext} native stream failed")
    reports[ext]={"games":games,"plies":plies,"projection_sha256":h.hexdigest()}
    if games!=m["games"] or plies!=m["mainline_plies"]:raise SystemExit(f"{ext}: count mismatch {reports[ext]}")
pathlib.Path(output).write_text(json.dumps(reports,indent=2)+"\n")
if reports["cbh"]!=reports["2cbh"]:raise SystemExit("mainline projection discrepancy")
