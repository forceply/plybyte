#!/usr/bin/env python3
"""Stage the provisional Python/N-API binding against exact coordinated sources."""
import argparse
import importlib.util
import json
import pathlib
import shutil
import subprocess
import tempfile
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("coordinated", ROOT/"scripts/stage-coordinated-release.py")
coordinated = importlib.util.module_from_spec(spec)
spec.loader.exec_module(coordinated)

def stage_binding(dest, stage, *, generate_lock=False):
    dest, stage = dest.resolve(), stage.resolve()
    report = json.loads((stage/"preflight.json").read_text())
    assert report["pins"] == coordinated.PINS
    version = report["versions"]["plybyte"]
    assert version == coordinated.VERSIONS["plybyte"]
    with tempfile.TemporaryDirectory(prefix="binding-src-", dir=dest.parent) as td:
        source=pathlib.Path(td)/"tree"
        revision=report["source_revision"] if report.get("scope")=="final-registry" else coordinated.PINS["plybyte"]
        coordinated.archive(ROOT,revision,source,
                            ["research/lmdb-chess-binding-lab"])
        shutil.copytree(source/"research/lmdb-chess-binding-lab",dest)
    m=tomllib.loads((dest/"Cargo.toml").read_text())
    m["package"]["version"]=version
    targets={"plybyte-core":"plybyte-core","plybyte-index-lab":"plybyte-index",
             "plybyte-native":"plybyte-native","plybyte":"plybyte","raw":"plybyte-lmdb-sys"}
    for alias,target in targets.items():
        dep=m["dependencies"][alias]
        dep.update(path=str(stage/target),version="="+version)
        if alias!=target:dep["package"]=target
    coordinated.stage.dump(dest/"Cargo.toml",m)
    p=dest/"pyproject.toml"
    s=p.read_text()
    s=s.replace('version="0.1.0"',f'version="{version}"')
    assert tomllib.loads(s)["project"]["version"]==version
    p.write_text(s)
    lock=ROOT/("release/registry-language-Cargo.lock" if report.get("scope")=="final-registry" else "release/coordinated-language-Cargo.lock")
    if generate_lock:
        subprocess.run(["cargo","update","--workspace","--manifest-path",str(dest/"Cargo.toml")],check=True)
    else:
        shutil.copyfile(lock,dest/"Cargo.lock")
    meta=json.loads(subprocess.check_output(["cargo","metadata","--locked","--features","python,node","--format-version","1","--manifest-path",str(dest/"Cargo.toml")]))
    for name in ("gigachess","chessdb","cbvault","plybyte"):
        matches=[p for p in meta["packages"] if p["name"]==name]
        assert len(matches)==1 and matches[0]["version"]==report["versions"][name]
    return dest

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("destination",type=pathlib.Path)
    p.add_argument("stage",type=pathlib.Path)
    p.add_argument("--generate-lock",action="store_true")
    a=p.parse_args()
    stage_binding(a.destination,a.stage,generate_lock=a.generate_lock)
