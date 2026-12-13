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
CB="d730ef5563f7206377b0dab7c335e4249f913e22"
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
 "cbvault-format":("0.6.0",CB,"8e05466487a800f23fb70a2986ffdc9dc987890465facadac1f7c1575792e321"),
 "cbvault-chess":("0.6.0",CB,"b2808d303f1b663a76af819fd4ebadc4acc3199aac37973bd088a440fd41b682"),
 "cbvault":("0.6.0",CB,"324f2845362aab89c7e8c1cb6b45b509dbbe5fb5fa2687fc6461e6866523697d"),
 "cbvault-cli":("0.6.0",CB,"86ccb958207822be484aa7c63de3cc913f007b33cd16fd52ee4a70234c2f157f"),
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
