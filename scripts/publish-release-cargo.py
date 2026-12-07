#!/usr/bin/env python3
"""Publish only the approved ordinary workspace, in dependency order."""
import os,pathlib,subprocess,sys,json,tempfile,tomllib,hashlib,time,urllib.request,urllib.error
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
def registry_version(name):
    req=urllib.request.Request(f"https://crates.io/api/v1/crates/{name}/{version}",
        headers={"User-Agent":"PlyByte publication (https://github.com/forceply/plybyte)"})
    try:
        with urllib.request.urlopen(req,timeout=20) as response:
            return json.load(response)["version"]
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        raise

def verify_registry(name,archive,checksum):
    for _ in range(30):
        info=registry_version(name)
        if info is not None:
            assert not info["yanked"] and info["checksum"]==checksum,(name,info["checksum"],checksum)
            url=f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
            with urllib.request.urlopen(url,timeout=30) as response:
                published=response.read()
            assert hashlib.sha256(published).hexdigest()==checksum
            assert published==archive.read_bytes()
            # Cargo must resolve the published version, not a stale index.
            subprocess.run(["cargo","info",f"{name}@{version}","--registry","crates-io"],cwd=root,check=True)
            print(f"Verified published {name} {version}: {checksum}",flush=True)
            return
        time.sleep(5)
    raise RuntimeError(f"Registry did not expose {name} {version}")

for name in names:
    archive=bundle/"cargo"/f"{name}-{version}.crate"
    checksum=hashlib.sha256(archive.read_bytes()).hexdigest()
    existing=registry_version(name)
    if existing is not None:
        verify_registry(name,archive,checksum)
        continue
    subprocess.run(["cargo","package","--locked","--no-verify","-p",name],cwd=root,check=True)
    local=root/"target/package"/archive.name
    assert local.read_bytes()==archive.read_bytes(),f"{name}: generated archive differs from approved artifact"
    subprocess.run(["cargo","publish","--locked","--no-verify","-p",name],cwd=root,check=True)
    verify_registry(name,archive,checksum)
with tempfile.TemporaryDirectory() as tmp:
    c=pathlib.Path(tmp);(c/"src").mkdir()
    (c/"Cargo.toml").write_text('[package]\nname="registry-check"\nversion="0.0.0"\nedition="2021"\n[dependencies]\nplybyte={version="='+version+'",features=["cbvault"]}\n')
    (c/"src/main.rs").write_text('fn main(){assert_eq!(plybyte::NativeDatabase::runtime_version(),(1,0,3));}')
    subprocess.run(["cargo","run"],cwd=c,check=True)
    subprocess.run(["cargo","install","--locked","--version","="+version,"--root",str(c/"installed"),"plybyte-cli"],cwd=c,check=True)
