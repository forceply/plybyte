#!/usr/bin/env python3
"""Only called by explicitly authorized release-publish.yml."""
import os,pathlib,subprocess,sys,json,tarfile,tempfile
assert os.environ.get("GITHUB_WORKFLOW")=="Explicitly approved publication"
assert os.environ.get("CARGO_REGISTRY_TOKEN"),"registry authentication missing"
bundle=pathlib.Path(sys.argv[1]).resolve()
version=json.loads((bundle/"manifest.json").read_text())["version"]
names=["plybyte-lmdb-sys","plybyte-heed3","plybyte-core","plybyte-index","plybyte-native","plybyte","plybyte-cli"]
with tempfile.TemporaryDirectory() as tmp:
    root=pathlib.Path(tmp)
    with tarfile.open(bundle/"cargo/staged-source.tar.gz") as t:t.extractall(root,filter="data")
    for name in names:
        # No silent skip or token fallback after an ambiguous registry failure.
        # Cargo will wait for the index to contain each newly published version.
        subprocess.run(["cargo","publish","--locked","--no-verify","--allow-dirty","--manifest-path",str(root/"Cargo.toml"),"-p",name],check=True)
    # Registry-only smoke check, no patches or unpublished local dependencies.
    c=root/"consumer";(c/"src").mkdir(parents=True)
    (c/"Cargo.toml").write_text('[package]\nname="registry-check"\nversion="0.0.0"\nedition="2021"\n[dependencies]\nplybyte={version="='+version+'",features=["cbvault"]}\n')
    (c/"src/main.rs").write_text('fn main(){assert_eq!(plybyte::NativeDatabase::runtime_version(),(1,0,3));}')
    subprocess.run(["cargo","run","--manifest-path",str(c/"Cargo.toml")],check=True)
