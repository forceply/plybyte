#!/usr/bin/env python3
"""Verify a staging-only set of six exact platform receipts and archives."""
import hashlib
import json
import pathlib
import subprocess
import sys

def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()

def verify(root, revision, upstream):
    platforms=("linux-x64","linux-arm64","macos-x64","macos-arm64","windows-x64","windows-arm64")
    names={"plybyte-core","plybyte-lmdb-sys","plybyte-heed3","plybyte-index","plybyte-native","plybyte"}
    canonical=None
    receipts={}
    for platform in platforms:
        d=root/f"direct-{platform}"
        report=json.loads((d/"report.json").read_text())
        assert report["source_revision"]==revision and report["version"]=="0.3.0"
        assert report["mode"]=="coordinated" and report["exact_staged_upstream"]
        assert report["publication"] is False
        assert all(report[k] for k in ("archive_builds","abi_verified","external_archive_install_verified","cargo_link_conflict_verified","prepared_archive_consumer_verified","exact_staged_consumer_graph_verified"))
        actual={r["name"]:r["sha256"] for r in report["development_upstream_archives"]}
        assert actual=={k:r["sha256"] for k,r in upstream["packages"].items()}
        pkgs={r["name"]:r["sha256"] for r in report["packages"]}
        assert len(report["packages"])==len(names) and set(pkgs)==names
        for name,expected in pkgs.items():
            assert sha(d/"cargo"/f"{name}-0.3.0.crate")==expected
        assert sha(d/"plybyte-cli.zip")==report["cli_sha256"]
        if canonical is None:canonical=pkgs
        assert pkgs==canonical, (platform,pkgs,canonical)
        receipts[platform]={"report_sha256":sha(d/"report.json"),"cli_sha256":report["cli_sha256"]}
    return {"source_revision":revision,"version":"0.3.0","staging_only":True,"publication":False,"packages":canonical,"platforms":receipts,"upstream":upstream["packages"]}

if __name__=="__main__":
    revision=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()
    upstream=json.loads(pathlib.Path("docs/qualification/030-final-inputs/cbvault-receipt.json").read_text())
    result=verify(pathlib.Path(sys.argv[1]),revision,upstream)
    pathlib.Path(sys.argv[2]).write_text(json.dumps(result,indent=2)+"\n")
