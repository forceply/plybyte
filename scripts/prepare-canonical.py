#!/usr/bin/env python3
"""Shared corpus preparation; canonical transport generation is outside timing."""
import hashlib,json,pathlib,shutil,subprocess,sys,tomllib
exe,tier,native,output=sys.argv[1:]
manifest=json.loads(pathlib.Path("benchmarks/upstream/native-manifest.json").read_text())
m=manifest["tiers"][tier]
native=pathlib.Path(native); output=pathlib.Path(output)
output.mkdir(parents=True,exist_ok=False)
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
# Source file hashes are verified by verify-corpus.py before this step.
for name,info in m["members"].items():
    path=native/name
    if path.stat().st_size!=info["bytes"] or sha(path)!=info["sha256"]:
        raise SystemExit("native member mismatch: "+name)
if shutil.disk_usage(output).free < max(2*1024**3, m["mainline_plies"]*120):
    raise SystemExit("insufficient scratch for canonical transport")
records=output/"games.jsonl"; mapping=output/"source-ids.csv"
stats=json.loads(subprocess.check_output([exe,str(native/(m["stem"]+".2cbh")),str(records),str(mapping)],text=True))
if stats["games"]!=m["games"] or stats["mainline_plies"]!=m["mainline_plies"]:
    raise SystemExit("canonical source count mismatch")
lock=tomllib.loads(pathlib.Path("Cargo.lock").read_text())
def pinned(name):
    versions={p["version"] for p in lock["package"] if p["name"]==name}
    if len(versions)!=1:raise SystemExit("ambiguous dependency version: "+name)
    return versions.pop()
identity={"contract_version":1,"transport":"plybyte-jsonl-v1","projection":"native-mainline-v1",
    "source_format":"2cbh","tier":tier,"source_archive_sha256":m["sha256"],
    "canonical_sha256":sha(records),"mapping_sha256":sha(mapping),"canonical_bytes":records.stat().st_size,
    "gigachess":pinned("gigachess"),"cbvault":pinned("cbvault"),"record_count":stats["games"],"mainline_plies":stats["mainline_plies"],
    "source_revision":subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()}
(output/"identity.json").write_text(json.dumps(identity,indent=2)+"\n")
print(json.dumps(identity,indent=2))
