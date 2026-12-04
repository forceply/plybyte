#!/usr/bin/env python3
import sys,json,pathlib,subprocess,copy
s=json.loads(pathlib.Path("benchmarks/consolidation/registrations-reference.json").read_text())
rev=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()
for e in s["engines"].values():
    e["revision"]=rev;e["index"]="p3-streamed-hybrid-optimized";e["executable"]=sys.argv[1]
official={**s["engines"]["unified-lmdb"],"storage_config":"official-1.0.3-4k","storage_revision":"d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402","executable":sys.argv[2]}
s["engines"]["official-lmdb"]=official
original=copy.deepcopy(official);original["index"]="p3-streamed-hybrid-original-aggregate";original["args"][1]="unified-disk-baseline"
s["engines"]["official-original"]=original
pairs=[]
for case in ("position-numeric-professional","position-professional"):
    for baseline in ("official-original","unified-sqlite","split-packed"):
        pairs.append({"id":case+"-"+baseline,"mode":"index" if baseline=="official-original" else "combined","baseline":baseline,"candidate":"official-lmdb","case":case,"metric":"aggregate","timeout_seconds":900})
s["pairs"]=pairs
pathlib.Path(sys.argv[3]).write_text(json.dumps(s,indent=2)+"\n")
