#!/usr/bin/env python3
"""Assemble verified per-platform build outputs into one versioned release bundle."""
import hashlib,json,pathlib,shutil,subprocess,sys,tarfile,tomllib,zipfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
inputs=pathlib.Path(sys.argv[1]).resolve();out=pathlib.Path(sys.argv[2]).resolve();out.mkdir()
version=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"]
platforms={"linux-x64":"linux-x64","linux-arm64":"linux-arm64","mac-x64":"darwin-x64","mac-arm64":"darwin-arm64","win-x64":"win32-x64","win-arm64":"win32-arm64"}
npm=out/"npm-src";npm.mkdir()
(npm/"package.json").write_text(json.dumps({"name":"plybyte","version":version,"description":"Experimental native chess database library","main":"index.cjs","license":"MIT AND Apache-2.0 AND OLDAP-2.8","repository":{"type":"git","url":"git+https://github.com/itshak/plybyte.git"},"engines":{"node":">=22.14.0"},"files":["index.cjs","node-integers.cjs","native","README.md","LICENSE"],"publishConfig":{"access":"public","tag":"preview"}},indent=2))
(npm/"index.cjs").write_text('const path = require("node:path");\nconst supported = ["linux-x64","linux-arm64","darwin-x64","darwin-arm64","win32-x64","win32-arm64"];\nconst target = process.platform + "-" + process.arch;\nif (!supported.includes(target)) throw new Error("Unsupported PlyByte platform: " + target);\nconst native = require(path.join(__dirname,"native",target,"index.node"));\nconst {parseLossless,stringifyLossless} = require("./node-integers.cjs");\nmodule.exports = {...native,parseLossless,stringifyLossless,previewExecuteLossless:(path,request)=>parseLossless(native.previewExecute(path,stringifyLossless(request)))};\n')
shutil.copyfile(ROOT/"release/node-integers.cjs",npm/"node-integers.cjs")
shutil.copyfile(ROOT/"release/README.md",npm/"README.md")
shutil.copyfile(ROOT/"LICENSE",npm/"LICENSE")
files=[]
for target,nodeid in platforms.items():
    p=inputs/f"release-platform-{target}"
    lang=p/"language"
    report=json.loads((lang/"report.json").read_text())
    assert report["version"]==version and report["platform"]==target and report["installed_python_and_node_verified"]
    wheel=lang/"wheels"/report["wheel"]
    assert hashlib.sha256(wheel.read_bytes()).hexdigest()==report["wheel_sha256"]
    node=lang/"node"
    assert hashlib.sha256((node/"index.node").read_bytes()).hexdigest()==report["node_sha256"]
    shutil.copytree(node,npm/"native"/nodeid)
    (out/"pypi").mkdir(exist_ok=True);shutil.copyfile(wheel,out/"pypi"/wheel.name)
    # Archives already contain native runtime notices and tested CLI binary.
    z,=p.glob("plybyte-cli-*.zip")
    (out/"github").mkdir(exist_ok=True);shutil.copyfile(z,out/"github"/z.name)
    rust=json.loads((p/"rust-report.json").read_text())
    assert rust["external_archive_install_verified"] and rust["version"]==version
# Cargo artifacts and staged source from one canonical Linux build.
shutil.copytree(inputs/"release-platform-linux-x64"/"cargo",out/"cargo")
(out/"npm").mkdir()
subprocess.run(["npm","pack","--ignore-scripts","--pack-destination",str(out/"npm")],cwd=npm,check=True)
shutil.rmtree(npm)
tgz,=(out/"npm").glob("*.tgz")
with tarfile.open(tgz) as t:
    names=set(t.getnames())
    package=json.load(t.extractfile("package/package.json"))
    assert package["name"]=="plybyte" and package["version"]==version
    assert package["repository"]["url"]=="git+https://github.com/itshak/plybyte.git"
    assert package["license"]=="MIT AND Apache-2.0 AND OLDAP-2.8"
    assert "package/node-integers.cjs" in names
    for platform in platforms.values():
        for name in ("index.node","LICENSE","LICENSE-LMDB","NOTICE-LMDB","LICENSE-HEED","LICENSE-SYS","THIRD-PARTY-LICENSES.txt"):
            assert f"package/native/{platform}/{name}" in names
for f in sorted(out.rglob("*")):
    if f.is_file():files.append({"path":f.relative_to(out).as_posix(),"sha256":hashlib.sha256(f.read_bytes()).hexdigest(),"bytes":f.stat().st_size})
(out/"manifest.json").write_text(json.dumps({"source_revision":subprocess.check_output(["git","rev-parse","HEAD"],text=True,cwd=ROOT).strip(),"version":version,"run_id":sys.argv[3],"files":files},indent=2)+"\n")
