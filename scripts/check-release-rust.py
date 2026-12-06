#!/usr/bin/env python3
"""Validate unpacked Cargo archives from outside the workspace.
Only the not-yet-published package names are patched locally.
"""
import json,pathlib,subprocess,sys,tarfile,tomllib,hashlib,shutil
ROOT=pathlib.Path(__file__).resolve().parents[1]
stage=pathlib.Path(sys.argv[1]).resolve();out=pathlib.Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=False)
archives=stage/"target/package"
version=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"]
names=["plybyte-lmdb-sys","plybyte-heed3","plybyte-core","plybyte-index","plybyte-native","plybyte","plybyte-cli"]
unpacked=out/"unpacked";unpacked.mkdir()
report=[]
for name in names:
    p=archives/f"{name}-{version}.crate"
    with tarfile.open(p) as t:
        t.extractall(unpacked,filter="data")
    d=unpacked/f"{name}-{version}"
    m=tomllib.loads((d/"Cargo.toml").read_text())
    assert m["package"]["name"]==name and m["package"]["version"]==version
    assert m["package"]["repository"]=="https://github.com/itshak/plybyte"
    assert m["package"]["license"]==("Apache-2.0 AND OLDAP-2.8" if name=="plybyte-lmdb-sys" else "MIT")
    for container in [m,*m.get("target",{}).values()]:
        for section in ("dependencies","build-dependencies"):
            for key,v in container.get(section,{}).items():
                if isinstance(v,dict):
                    assert "path" not in v and "git" not in v
                    dep=v.get("package",key)
                    if dep in names:
                        assert v.get("version")=="="+version and names.index(dep)<names.index(name),(name,dep,v)
    assert (d/"README.md").is_file()
    assert any(x.name.startswith("LICENSE") for x in d.iterdir())
    report.append({"name":name,"archive":p.name,"sha256":hashlib.sha256(p.read_bytes()).hexdigest(),"bytes":p.stat().st_size})
c=out/"consumer";c.mkdir();(c/"src").mkdir();(c/"tests").mkdir()
(c/"src/main.rs").write_text("fn main() {}\n")
(c/"tests/native.rs").write_text((ROOT/"crates/plybyte/tests/native_preview.rs").read_text().replace('#![cfg(feature = "native")]',''))
(c/"Cargo.toml").write_text('[package]\nname="release-consumer"\nversion="0.0.0"\nedition="2021"\n[dependencies]\nplybyte={version="='+version+'",features=["cbvault"]}\n[dev-dependencies]\nserde_json="1"\n[patch.crates-io]\n'+'\n'.join(f'{n}={{path={json.dumps(str(unpacked/f"{n}-{version}"))}}}' for n in names)+'\n')
# Seed the external resolution with the audited release lock.
shutil.copyfile(stage/"Cargo.lock",c/"Cargo.lock")
def run(*args):subprocess.run(list(map(str,args)),cwd=c,check=True)
run("cargo","metadata","--format-version","1","--manifest-path",c/"Cargo.toml")
run("cargo","test","--locked","--manifest-path",c/"Cargo.toml")
# Install the actual unpacked CLI. Source patches are only for unpublished
# support crates; ordinary external registry-only resolution is post-upload.
config=c/".cargo";config.mkdir()
(config/"config.toml").write_text('[patch.crates-io]\n'+'\n'.join(f'{n}={{path={json.dumps(str(unpacked/f"{n}-{version}"))}}}' for n in names if n!="plybyte-cli")+'\n')
cli=unpacked/f"plybyte-cli-{version}"
shutil.copyfile(stage/"Cargo.lock",cli/"Cargo.lock")
run("cargo","metadata","--config",config/"config.toml","--format-version","1","--manifest-path",cli/"Cargo.toml")
run("cargo","install","--locked","--config",config/"config.toml","--path",cli,"--root",out/"installed")
exe=out/"installed/bin/plybyte"
if not exe.exists():exe=exe.with_suffix(".exe")
assert subprocess.check_output([str(exe),"--version"],text=True).strip()=="plybyte "+version
run(sys.executable,ROOT/"scripts/native-preview-cli.py",exe)
(out/"report.json").write_text(json.dumps({"version":version,"packages":report,"external_archive_install_verified":True,"registry_only_resolution":"requires authorized initial publication"},indent=2)+"\n")
