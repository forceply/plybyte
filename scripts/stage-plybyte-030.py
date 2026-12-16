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
CB="39bddee01a6045bf4784da4d42662327d44fe536"
FOUNDATION="2a74b52f05875c183d76fad8fdcc6e0647fd59b0"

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
 u.require(receipt["passed"] and receipt["registry_only"] and receipt["source"]==CB and receipt["foundation_run"]==49688757221,"upstream receipt")
 expected={
 "gigachess":("0.6.0","a3059a2fa81316e9c7fec5fb15c30c68adf66e0c","3b09ff077ebd66cddb3a28e73fc522fce514b41f7322c371d50dd74d60deca77"),
 "chessdb":("0.5.0",FOUNDATION,"24e2f57de6b29ffaa7cb43b5bca9afb8718a28c8cc5dbad07f354d1e3bb84682"),
 "chessdb-exec":("0.5.0",FOUNDATION,"7fd47a9470be60814ac747e17b1b5e9159c1db768ea7efa244cede871b01855a"),
 "chessdb-conformance":("0.5.0",FOUNDATION,"1ef69a871808918c4cbe0e649ad4010666a0bbf509579be7f9f5565f4b48362c"),
 "cbvault-format":("0.7.0",CB,"d8f877d5837222c97c6f2c0c8dc132ed0b8e4c9e9903a44868f706f12c71becb"),
 "cbvault-chess":("0.7.0",CB,"e13507584eff611b7d82291986b457f259bdbbb43a539603e113b2bc6de19e3c"),
 "cbvault":("0.7.0",CB,"0cecbc4d5ae32d45d19467ba09efbdea18cdadc5dc85a8a4328979c9258cd875"),
 "cbvault-cli":("0.7.0",CB,"7b1b2f1b6f18d1f379019ea721141e2fec7745e2376898daa5a0d94328ef79d0"),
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
