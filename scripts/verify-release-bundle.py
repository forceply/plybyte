#!/usr/bin/env python3
"""Fail closed before giving registry credentials to any publish job."""
import os,json,subprocess,pathlib,hashlib,re,tomllib
root=pathlib.Path(__file__).resolve().parents[1]
version=tomllib.loads((root/"Cargo.toml").read_text())["workspace"]["package"]["version"]
tag="v"+version
assert os.environ["GITHUB_REF"]=="refs/tags/"+tag
assert os.environ["CONFIRMATION"]=="publish "+tag
rid=os.environ["RUN_ID"];assert re.fullmatch(r"[0-9]+",rid)
sha=subprocess.check_output(["git","rev-parse","HEAD"],text=True,cwd=root).strip()
run=json.loads(subprocess.check_output(["gh","api",f"repos/forceply/plybyte/actions/runs/{rid}"]))
assert run["path"].split("@")[0]==".github/workflows/release-prepare.yml"
assert run["event"]=="workflow_dispatch" and run["conclusion"]=="success"
assert run["head_sha"]==sha and run["head_repository"]["full_name"].lower()=="forceply/plybyte"
subprocess.run(["gh","run","download",rid,"--repo","forceply/plybyte","--name","release-bundle","--dir","bundle"],check=True)
d=pathlib.Path("bundle");m=json.loads((d/"manifest.json").read_text())
assert m["source_revision"]==sha and m["version"]==version and m["run_id"]==rid
expected=set()
for f in m["files"]:
    p=pathlib.PurePosixPath(f["path"])
    assert not p.is_absolute() and ".." not in p.parts
    path=d/p;assert path.is_file() and not path.is_symlink()
    assert path.stat().st_size==f["bytes"] and hashlib.sha256(path.read_bytes()).hexdigest()==f["sha256"],p
    expected.add(str(p))
assert expected=={p.relative_to(d).as_posix() for p in d.rglob("*") if p.is_file() and p.name!="manifest.json"}
assert {p.name for p in (d/"cargo").glob("*.crate")}=={f"{n}-{version}.crate" for n in ("plybyte-core","plybyte-lmdb-sys","plybyte-heed3","plybyte-index","plybyte-native","plybyte")}
assert m["scope"]=="rust-cli-only" and not (d/"pypi").exists() and not (d/"npm").exists()
assert len(list((d/"github").glob("*.zip")))==6
assert len(list((d/"receipts").glob("*.json")))==6
print("Qualified bundle verified",version,sha,rid)
