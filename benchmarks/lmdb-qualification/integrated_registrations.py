#!/usr/bin/env python3
import sys,json,pathlib,subprocess
src=pathlib.Path("benchmarks/consolidation/registrations-reference.json")
spec=json.loads(src.read_text())
revision=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()
base=spec["engines"]["unified-lmdb"]
for name,e in spec["engines"].items():
    e["revision"]=revision
    e["index"]="p3-streamed-hybrid"
    e["executable"]=sys.argv[1]
spec["engines"]["official-lmdb"]={**base,"storage_config":"official-1.0.3-4k","storage_revision":"d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402","executable":sys.argv[2]}
pairs=[]
for p in spec["pairs"]:
    # One-million-game deep cursor prep and repeated full scans are not
    # equivalent to first-page timing. Retain separate controls at smaller tier.
    if p["metric"]=="deep-page":continue
    p["candidate"]="official-lmdb"
    pairs.append(p)
for p in list(pairs):
    if p["baseline"]=="unified-sqlite":
        pairs.append({**p,"id":p["id"].replace("unified-sqlite","bundled-lmdb"),"baseline":"unified-lmdb"})
if sys.argv[3]=="standard":
    pairs=[p for p in pairs if p["metric"] in ("first-page-total","aggregate") and p["case"]!="position-start-mainline-all" or p["metric"]=="first-page-total"]
    # Independent oracle verifies full results even for this focused matrix.
spec["pairs"]=pairs
pathlib.Path(sys.argv[4]).write_text(json.dumps(spec,indent=2)+"\n")
