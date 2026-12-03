#!/usr/bin/env python3
"""Download only a selected public manifest tier and verify every native member."""
import argparse, json, pathlib, shutil, subprocess, sys
p=argparse.ArgumentParser();p.add_argument("tier");p.add_argument("destination",type=pathlib.Path);a=p.parse_args()
root=pathlib.Path(__file__).resolve().parents[1]
manifest=root/"benchmarks/upstream/native-manifest.json"
m=json.loads(manifest.read_text())["tiers"][a.tier]
a.destination.mkdir(parents=True,exist_ok=False)
needed=sum(x["bytes"] for x in m["members"].values())+3*1024**3
if shutil.disk_usage(a.destination).free<needed:raise SystemExit("insufficient disk for corpus")
archive=a.destination/"fixture.tar.zst"
subprocess.run(["curl","--fail","--location","--retry","3",m["url"],"-o",str(archive)],check=True)
output=subprocess.check_output([sys.executable,str(root/"benchmarks/upstream/native-fixtures.py"),str(archive),m["sha256"],m["stem"],str(a.destination/"native")],text=True)
if json.loads(output)!=m["members"]:raise SystemExit("member checksum mismatch")
(a.destination/"verified.json").write_text(output)
archive.unlink()
