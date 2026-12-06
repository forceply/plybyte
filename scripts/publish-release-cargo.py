#!/usr/bin/env python3
"""Publish only the approved ordinary workspace, in dependency order."""
import os,pathlib,subprocess,sys,json,tempfile,tomllib
assert os.environ.get("GITHUB_WORKFLOW")=="Explicitly approved publication"
assert os.environ.get("CARGO_REGISTRY_TOKEN"),"registry authentication missing"
root=pathlib.Path(__file__).resolve().parents[1]
bundle=pathlib.Path(sys.argv[1]).resolve()
m=json.loads((bundle/"manifest.json").read_text())
version=m["version"]
assert m["scope"]=="rust-cli-only"
assert subprocess.check_output(["git","rev-parse","HEAD"],cwd=root,text=True).strip()==m["source_revision"]
assert not tomllib.loads((root/"Cargo.toml").read_text()).get("patch")
assert not any(p.get("source","").startswith("git+") for p in tomllib.loads((root/"Cargo.lock").read_text())["package"])
names=["plybyte-lmdb-sys","plybyte-heed3","plybyte-core","plybyte-index","plybyte-native","plybyte","plybyte-cli"]
for name in names:
    subprocess.run(["cargo","publish","--locked","--no-verify","-p",name],cwd=root,check=True)
with tempfile.TemporaryDirectory() as tmp:
    c=pathlib.Path(tmp);(c/"src").mkdir()
    (c/"Cargo.toml").write_text('[package]\nname="registry-check"\nversion="0.0.0"\nedition="2021"\n[dependencies]\nplybyte={version="='+version+'",features=["cbvault"]}\n')
    (c/"src/main.rs").write_text('fn main(){assert_eq!(plybyte::NativeDatabase::runtime_version(),(1,0,3));}')
    subprocess.run(["cargo","run"],cwd=c,check=True)
    subprocess.run(["cargo","install","--locked","--version","="+version,"--root",str(c/"installed"),"plybyte-cli"],cwd=c,check=True)
