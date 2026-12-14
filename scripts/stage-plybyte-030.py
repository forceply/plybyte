#!/usr/bin/env python3
"""Use immutable upstream archive bytes; never rebuild them from git."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT=Path(__file__).resolve().parents[1]
CB="53db757c37c918bf07bf147ea8cd08dd3519a87b"
FOUNDATION="86bdaeb75f037595f6a580a410e8b636ea8bb2b3"

def main():
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument("--bundle",type=Path,required=True)
 p.add_argument("--helpers",type=Path,required=True)
 p.add_argument("--output",type=Path)
 p.add_argument("--lock-only",action="store_true")
 a=p.parse_args()
 assert a.lock_only or a.output
 spec=importlib.util.spec_from_file_location("unified",a.helpers.resolve())
 u=importlib.util.module_from_spec(spec);spec.loader.exec_module(u)
 bundle=a.bundle.resolve()
 receipt=json.loads((bundle/"receipt.json").read_text())
 u.require(receipt["passed"] and receipt["registry_only"] and receipt["source"]==CB and receipt["foundation_run"]==49159261751,"upstream receipt")
 expected={
 "gigachess":("0.5.1","76dab009047e4e852b204f230fa4eb25ac49e82c","22c969da2e614fc4d78290ac210ccd406aa9c7d739896bdca9e9d16819118c5c"),
 "chessdb":("0.4.0",FOUNDATION,"414dad2a1bce899dd3c95665aa1a43255601736b22d05b665ea32795d511f119"),
 "chessdb-exec":("0.4.0",FOUNDATION,"f5621c91bc37b9afe07a6db670b26c59b5fae70af28036591ce9cf7d5c356d3a"),
 "chessdb-conformance":("0.4.0",FOUNDATION,"4f18927bac090b9e799236d9689ad2971c7871d55e55cf2ab738d54f5c44d5f0"),
 "cbvault-format":("0.6.0",CB,"f472f3687039e5a7c249a5150b022c680a29101a9a1a8209de09bf498bfadf1d"),
 "cbvault-chess":("0.6.0",CB,"726fc6472adb2036e5f3c1b69aa42e0860a9e167aa871eb3c0d28b3f0cb37016"),
 "cbvault":("0.6.0",CB,"bc1702e09605593801637aa38fdb99445244b96136d019e35fe2e16c122a2aff"),
 "cbvault-cli":("0.6.0",CB,"cc3d8e789ba54e4b283f808fbf07738dba836a0a7d5ddd2f129eab3bea540ff3"),
 }
 u.require(set(receipt["packages"])==set(expected),"upstream archive set")
 entries={};paths={}
 for n,(v,s,h) in expected.items():
  item=receipt["packages"][n]
  u.require((item["version"],item["source"],item["sha256"])==(v,s,h),n)
  f=bundle/"archives"/item["archive"]
  e,_,_=u.archive_record(f,n,v,item)
  entries[u.index_path(n)]=e;paths[n,v]=f
 u.require(u.cross_archive_lock_audit(paths,receipt["packages"])["passed"],"upstream locks")
 with tempfile.TemporaryDirectory(prefix="pb-staged-") as tmp,u.sparse_registry(entries,paths) as url:
  home=Path(tmp)
  (home/"config.toml").write_text('[source.crates-io]\nreplace-with="staged"\n[source.staged]\nregistry='+json.dumps(url)+'\n')
  env={**os.environ,"CARGO_HOME":str(home),"CARGO_INCREMENTAL":"0","CARGO_BUILD_JOBS":"2"}
  for key in tuple(env):
   if key.startswith("CARGO_REGISTRY") or key.startswith("CARGO_SOURCE"):env.pop(key)
  if a.lock_only:
   subprocess.run(["cargo","+1.97.1","update","--workspace"],cwd=ROOT,env=env,check=True)
   subprocess.run(["cargo","+1.97.1","update","-p","serde","--precise","1.0.230"],cwd=ROOT,env=env,check=True)
  else:
   import sys
   subprocess.run([sys.executable,str(ROOT/"scripts/direct-native-publication.py"),str(a.output.resolve()),"--mode","staged","--upstream-bundle",str(bundle),"--msrv","1.88.0"],cwd=ROOT,env=env,check=True)
if __name__=="__main__":main()
