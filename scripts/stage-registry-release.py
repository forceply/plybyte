#!/usr/bin/env python3
"""Final seven-crate release staging, after CBVault publication. No upload.

The eleven-crate rehearsal is not a substitute for this gate. Use exact
published upstream dependencies, and generate/review both locks before
the manually approved release preparation workflow.
"""
import argparse
import importlib.util
import json
import pathlib
import shutil
import subprocess
import tomllib
import urllib.request

ROOT=pathlib.Path(__file__).resolve().parents[1]
def load(name, path):
    spec=importlib.util.spec_from_file_location(name, ROOT/path)
    module=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module
stage=load("stage", "scripts/stage-release-rust.py")
binding=load("binding", "scripts/stage-coordinated-language.py")
plan=json.loads((ROOT/"release/coordinated-0.3.0-plan.json").read_text())
REGISTRY="registry+https://github.com/rust-lang/crates.io-index"
UPSTREAM={"gigachess":"0.4.0","chessdb":"0.1.0","cbvault-format":"0.5.0",
          "cbvault-chess":"0.5.0","cbvault":"0.5.0","cbvault-cli":"0.5.0"}

def verify_upstream():
    # Read-only exact registry checks; fail on missing/yanked prerequisites.
    for name, version in UPSTREAM.items():
        req=urllib.request.Request(f"https://crates.io/api/v1/crates/{name}/{version}",
                                    headers={"User-Agent":"PlyByte release preparation (https://github.com/itshak/plybyte)"})
        with urllib.request.urlopen(req,timeout=15) as response:
            record=json.load(response)["version"]
        assert record["num"]==version and not record["yanked"],name
        if name=="chessdb":
            assert record["checksum"]==plan["published_dependencies"][name]["checksum"]
    manifest=tomllib.loads((ROOT/"crates/plybyte/Cargo.toml").read_text())
    for name in ("cbvault","cbvault-format"):
        dep=manifest["dependencies"][name]
        assert dep["version"]=="=0.5.0" and not ({"git","rev","path"} & dep.keys()),name

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("destination",type=pathlib.Path)
    p.add_argument("--generate-locks",action="store_true",
                   help="Generate reviewed candidate locks after all upstream versions exist.")
    args=p.parse_args()
    verify_upstream()
    dest=args.destination.resolve()
    assert not dest.exists(),dest
    stage.stage(dest,validate=not args.generate_locks)
    if args.generate_locks:
        shutil.copyfile(ROOT/"Cargo.lock",dest/"Cargo.lock")
        subprocess.run(["cargo","update","--workspace","--manifest-path",str(dest/"Cargo.toml")],check=True)
    metadata=json.loads(subprocess.check_output(["cargo","metadata","--locked","--format-version","1","--manifest-path",str(dest/"Cargo.toml")]))
    for name, version in UPSTREAM.items():
        if name=="cbvault-cli":continue
        packages=[p for p in metadata["packages"] if p["name"]==name]
        assert len(packages)==1 and packages[0]["version"]==version and packages[0]["source"]==REGISTRY,(name,packages)
    assert not any(p["source"] and p["source"].startswith("git+") for p in metadata["packages"])
    version=plan["versions"]["plybyte"]
    versions={n:version for _,n in stage.ORDER}|UPSTREAM
    report={"scope":"final-registry","pins":plan["pins"],"versions":versions,
            "order":[n for _,n in stage.ORDER],"publication":False,
            "source_revision":subprocess.check_output(["git","-C",str(ROOT),"rev-parse","HEAD"],text=True).strip()}
    (dest/"preflight.json").write_text(json.dumps(report,indent=2)+"\n")
    if args.generate_locks:
        b=binding.stage_binding(dest.with_name(dest.name+"-binding"),dest,generate_lock=True)
        print("Review and commit the generated locks:")
        print(dest/"Cargo.lock","-> release/Cargo.lock")
        print(b/"Cargo.lock","-> release/registry-language-Cargo.lock")
    print(json.dumps(report,indent=2))

if __name__=="__main__":
    main()
