#!/usr/bin/env python3
"""Assemble registry-qualified Rust/CLI artifacts; never transform crate sources."""
import hashlib,json,os,pathlib,shutil,subprocess,sys,tomllib
ROOT=pathlib.Path(__file__).resolve().parents[1]
inputs=pathlib.Path(sys.argv[1]);out=pathlib.Path(sys.argv[2]);out.mkdir()
version=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"]
sha=subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip()
platforms=["linux-x64","linux-arm64","macos-x64","macos-arm64","windows-x64","windows-arm64"]
(out/"cargo").mkdir();(out/"github").mkdir();(out/"receipts").mkdir()
canonical_hashes=None
for platform in platforms:
    p=inputs/f"direct-{platform}"
    r=json.loads((p/"report.json").read_text())
    assert r["source_revision"]==sha and r["version"]==version and r["mode"]=="registry"
    assert r["archive_builds"] and r["external_archive_install_verified"] and r["cargo_link_conflict_verified"] and r["symbol_audit_verified"] and r["clean_api_verified"] and r["cargo_lmdb_coexistence_verified"] and r["dual_lmdb_orders_verified"]
    assert {a["name"] for a in r["packages"]}=={"plybyte-core","plybyte-lmdb-sys","plybyte-heed3","plybyte-index","plybyte-native","plybyte"} and len(r["packages"])==6
    package_hashes={a["name"]:a["sha256"] for a in r["packages"]}
    if canonical_hashes is None:canonical_hashes=package_hashes
    assert package_hashes==canonical_hashes, (platform,package_hashes,canonical_hashes)
    for a in r["packages"]:
        f=p/"cargo"/f'{a["name"]}-{version}.crate'
        assert hashlib.sha256(f.read_bytes()).hexdigest()==a["sha256"]
        if platform=="linux-x64":shutil.copyfile(f,out/"cargo"/f.name)
    assert hashlib.sha256((p/"plybyte-cli.zip").read_bytes()).hexdigest()==r["cli_sha256"]
    shutil.copyfile(p/"plybyte-cli.zip",out/"github"/f"plybyte-cli-{version}-{platform}.zip")
    shutil.copyfile(p/"report.json",out/"receipts"/f"{platform}.json")
files=[{"path":f.relative_to(out).as_posix(),"sha256":hashlib.sha256(f.read_bytes()).hexdigest(),"bytes":f.stat().st_size} for f in sorted(out.rglob("*")) if f.is_file()]
(out/"manifest.json").write_text(json.dumps({"source_revision":sha,"version":version,"run_id":os.environ["GITHUB_RUN_ID"],"scope":"rust-cli-only","files":files},indent=2)+"\n")
