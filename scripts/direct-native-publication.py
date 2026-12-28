#!/usr/bin/env python3
"""Direct Cargo archive qualification. No crate source/manifest transformations."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys as python_runtime
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
ORDER = ["plybyte-core", "plybyte-lmdb-sys", "plybyte-heed3", "plybyte-index",
         "plybyte-native", "plybyte"]
CHESSDB_ORDER = ["chessdb", "chessdb-exec", "chessdb-conformance"]
PGN_ORDER = ["pgnvault-core", "pgnvault-driver"]
CB_ORDER = ["cbvault-format", "cbvault-chess", "cbvault", "cbvault-cli"]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def run(args, cwd=ROOT, *, env=None, capture=False):
    print("+", " ".join(map(str, args)), flush=True)
    return subprocess.run(list(map(str, args)), cwd=cwd, env=env, check=True,
                          text=True, stdout=subprocess.PIPE if capture else None).stdout


def metadata(cwd=ROOT):
    return json.loads(run(["cargo", "metadata", "--locked", "--format-version", "1"],
                          cwd, capture=True))


def index_path(name):
    name = name.lower()
    if len(name) <= 2:
        return Path(str(len(name))) / name
    if len(name) == 3:
        return Path("3") / name[0] / name
    return Path(name[:2]) / name[2:4] / name


def index_write(registry, record):
    path = registry / "index" / index_path(record["name"])
    path.parent.mkdir(parents=True, exist_ok=True)
    rows = [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []
    old = [x for x in rows if x["vers"] == record["vers"]]
    if old:
        assert old[0]["cksum"] == record["cksum"], (record["name"], record["vers"])
        return
    with path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(record) + "\n")


def register_archive(path, registry):
    """Use Cargo's normalized archive manifest to describe the *actual* crate in a local registry."""
    with tarfile.open(path) as t:
        top = t.getmembers()[0].name.split("/")[0]
        m = tomllib.loads(t.extractfile(top + "/Cargo.toml").read().decode())
    p = m["package"]
    deps = []
    for target, container in [(None, m), *m.get("target", {}).items()]:
        for section, kind in [("dependencies", "normal"), ("build-dependencies", "build"),
                              ("dev-dependencies", "dev")]:
            for alias, value in container.get(section, {}).items():
                v = {"version": value} if isinstance(value, str) else value
                assert not ({"path", "git", "workspace", "registry"} & v.keys()), (p["name"], alias, v)
                deps.append(dict(name=alias, req=v["version"], features=v.get("features", []),
                                 optional=v.get("optional", False),
                                 default_features=v.get("default-features", True),
                                 target=target, kind=kind, registry=None, package=v.get("package")))
    index_write(registry, dict(name=p["name"], vers=p["version"], deps=deps,
                              cksum=hashlib.sha256(path.read_bytes()).hexdigest(), features={},
                              features2=m.get("features", {}), yanked=False,
                              links=p.get("links"), rust_version=p.get("rust-version"), v=2))
    shutil.copyfile(path, registry / path.name)
    return m


def mirror_locked(lockfiles, registry):
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    for lock in lockfiles:
        for p in tomllib.loads(lock.read_text())["package"]:
            if p.get("source") != REGISTRY:
                continue
            name, ver = p["name"], p["version"]
            rel = index_path(name)
            for cache in (home / "registry/index").glob("*"):
                sparse = cache / ".cache" / rel
                archive = home / "registry/cache" / cache.name / f"{name}-{ver}.crate"
                if not sparse.exists() or not archive.exists():
                    continue
                records = [json.loads(x) for x in sparse.read_bytes().split(b"\0")
                           if x.startswith(b'{"name"')]
                record = next(x for x in records if x["vers"] == ver)
                assert record["cksum"] == p["checksum"] == hashlib.sha256(archive.read_bytes()).hexdigest()
                index_write(registry, record)
                dst = registry / archive.name
                if not dst.exists():
                    shutil.copyfile(archive, dst)
                break
            else:
                raise RuntimeError(f"Locked registry archive missing: {name} {ver}")


def package(cwd, dest, names, config=None):
    cmd = ["cargo", "package", "--locked", "--no-verify", "--target-dir", dest]
    if config:
        cmd += ["--registry", "crates-io", "--config", config]
    for n in names:
        cmd += ["-p", n]
    run(cmd, cwd)
    return dest / "package"


def audit(path, expected, output):
    with tarfile.open(path) as t:
        t.extractall(output, filter="data")
    root = output / path.name.removesuffix(".crate")
    m = tomllib.loads((root / "Cargo.toml").read_text())
    assert m["package"]["name"] == expected
    assert m["package"]["version"] == VERSION
    assert m["package"]["rust-version"] == tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["rust-version"]
    assert (root / "README.md").is_file() and any(root.glob("LICENSE*"))
    for c in [m, *m.get("target", {}).values()]:
        for section in ("dependencies", "build-dependencies"):
            for v in c.get(section, {}).values():
                if isinstance(v, dict):
                    assert not ({"git", "path", "workspace", "registry"} & v.keys()), (expected,v)
    return {"name":expected,"sha256":hashlib.sha256(path.read_bytes()).hexdigest(),
            "bytes":path.stat().st_size,"license":m["package"]["license"],
            "rust_version":m["package"]["rust-version"]},root


def config_for(path, registry):
    path.write_text('[source.crates-io]\nreplace-with="qualification"\n'
                    '[source.qualification]\nlocal-registry='+json.dumps(registry.as_posix())+'\n')


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("output",type=Path)
    ap.add_argument("--mode",choices=["coordinated","registry","staged"],required=True)
    ap.add_argument("--msrv",default="1.89.0")
    ap.add_argument("--archive-only",action="store_true")
    ap.add_argument("--upstream-bundle",type=Path)
    a=ap.parse_args()
    out=a.output.resolve()
    out.mkdir(parents=True,exist_ok=False)
    cargo_out=out/"cargo"; cargo_out.mkdir()
    unpack=out/"unpacked"; unpack.mkdir()
    registry=out/"registry"; registry.mkdir()
    cfg=out/"local-registry.toml";config_for(cfg,registry)
    run(["cargo","fetch","--locked"])
    meta=metadata()
    sources={p["name"]:p["source"] for p in meta["packages"] if p["name"] in CB_ORDER+CHESSDB_ORDER+["gigachess"]}
    lockfiles=[ROOT/"Cargo.lock"]
    if a.mode=="coordinated":
        # Rehearse the *real* package archives of any not-yet-published
        # coordinated dependencies in topological order. Use only the
        # sources selected by the committed development lock.
        upstream_roots = {}
        for name in ("gigachess", "chessdb", "cbvault"):
            pkg = next(p for p in meta["packages"] if p["name"] == name)
            if pkg["source"] == REGISTRY:
                continue
            assert pkg["source"].startswith("git+"), pkg
            source = Path(pkg["manifest_path"]).parent
            if name == "cbvault":
                source = source.parents[1]
            revision = run(["git","rev-parse","HEAD"],source,capture=True).strip()
            assert pkg["source"].endswith("#"+revision), (name,revision)
            dest = out / ("source-" + name)
            dest.mkdir()
            # GigaChess retains large historical benchmark evidence outside
            # its published include list. Select committed package-relevant
            # top-level files, not the unrelated archive of old experiments.
            paths = []
            if name == "gigachess":
                top = set(run(["git","ls-tree","--name-only",revision],source,capture=True).splitlines())
                paths = sorted(top & {"Cargo.toml","Cargo.lock","src","tests","examples",
                    "benches","scripts","build.rs","README.md","docs","CHANGELOG.md",
                    "MIGRATION.md","LICENSE","assets"})
                assert {"Cargo.toml","Cargo.lock","src"}.issubset(paths)
            with subprocess.Popen(["git","-C",str(source),"archive",revision,*paths],stdout=subprocess.PIPE) as proc:
                with tarfile.open(fileobj=proc.stdout,mode="r|") as t:
                    t.extractall(dest,filter="data")
                assert proc.wait()==0
            run(["cargo","fetch","--locked"],dest)
            lockfiles.append(dest/"Cargo.lock")
            upstream_roots[name] = (dest,pkg["version"])
        mirror_locked(lockfiles,registry)
        upstream_reports = []
        for name in ("gigachess","chessdb","cbvault"):
            if name not in upstream_roots:
                continue
            source,version = upstream_roots[name]
            names = CB_ORDER if name == "cbvault" else CHESSDB_ORDER if name == "chessdb" else [name]
            for crate in names:
                archives = package(source,out/("target-"+name),[crate],cfg)
                archive = archives/f"{crate}-{version}.crate"
                register_archive(archive,registry)
                upstream_reports.append({"name":crate,"version":version,
                    "sha256":hashlib.sha256(archive.read_bytes()).hexdigest()})
    else:
        # Deliberately fail closed if the coordinated development override remains.
        rootm=tomllib.loads((ROOT/"Cargo.toml").read_text())
        assert not rootm.get("patch"),"remove coordinated source overrides before registry release"
        assert not any((p["source"] or "").startswith("git+") for p in meta["packages"]),sources
        assert all(s==REGISTRY for s in sources.values()),sources
        # P0 owns final upstream version selection. Do not accept old public contracts.
        assert next(p["version"] for p in meta["packages"] if p["name"]=="chessdb") == "0.5.0"
        assert next(p["version"] for p in meta["packages"] if p["name"]=="gigachess") == "0.6.0"
        for name in PGN_ORDER:
            current = [p for p in meta["packages"] if p["name"] == name and p["version"] == "0.3.0"]
            assert len(current) == 1 and current[0]["source"] == REGISTRY, (name, current)
        # CBVault 0.9.1 can pull its older 0.2.0 core transitively when enabled;
        # that is not PlyByte's PGN implementation or a second nominal Game.
        sources.update({p["name"] + "@" + p["version"]: p["source"]
                        for p in meta["packages"] if p["name"] in PGN_ORDER})
        assert all(s == REGISTRY for s in sources.values()), sources
    if a.mode in ("registry","staged"):
        mirror_locked(lockfiles,registry)
    staged_upstream = None
    if a.mode=="staged":
        assert a.upstream_bundle is not None
        bundle=a.upstream_bundle.resolve()
        staged_upstream=json.loads((bundle/"receipt.json").read_text())
        assert staged_upstream["passed"] and staged_upstream["registry_only"]
        expected=staged_upstream["packages"]
        assert set(expected)==set(["gigachess"]+CHESSDB_ORDER+CB_ORDER)
        root_lock=tomllib.loads((ROOT/"Cargo.lock").read_text())
        for name,item in expected.items():
            path=bundle/"archives"/item["archive"]
            assert hashlib.sha256(path.read_bytes()).hexdigest()==item["sha256"],name
            with tarfile.open(path) as t:
                vcs=json.load(t.extractfile(path.name.removesuffix(".crate")+"/.cargo_vcs_info.json"))
                assert vcs["git"]["sha1"]==item["source"] and not vcs["git"].get("dirty"),name
            register_archive(path,registry)
            if name=="cbvault-cli":continue
            rows=[x for x in root_lock["package"] if x["name"]==name]
            assert len(rows)==1 and rows[0].get("source")==REGISTRY and rows[0]["checksum"]==item["sha256"],(name,rows)

    # Package ordinary workspace members in dependency order against a
    # checksum-verified local registry; never synthesize a release workspace.
    for n in ORDER:
        archives=package(ROOT,out/"target",[n],cfg)
        src=archives/f"{n}-{VERSION}.crate"
        shutil.copyfile(src,cargo_out/src.name)
        register_archive(src,registry)
    # CLI is a binary distribution, not a seventh release registry archive.
    # Stage its normal archive only in the private rehearsal registry.
    archives=package(ROOT,out/"target",["plybyte-cli"],cfg)
    cli_archive=archives/f"plybyte-cli-{VERSION}.crate"
    register_archive(cli_archive,registry)
    reports=[];paths={}
    for n in ORDER:
        report,paths[n]=audit(cargo_out/f"{n}-{VERSION}.crate",n,unpack)
        reports.append(report)
    sys=paths["plybyte-lmdb-sys"]
    sysm=tomllib.loads((sys/"Cargo.toml").read_text())
    assert sysm["package"]["links"]=="pg_mdb" and "bindgen" not in sysm.get("build-dependencies",{})
    assert (sys/"src/bindings.rs").is_file() and (sys/"pg_mdb_namespace.h").is_file()
    for f in ("mdb.c","midl.c","module.c","lmdb.h","midl.h","LICENSE"):
        assert (sys/"lmdb/libraries/liblmdb"/f).read_bytes()==(ROOT/"benchmarks/lmdb-qualification/upstream/1.0.3"/f).read_bytes(),f
    report={"mode":a.mode,"source_revision":run(["git","rev-parse","HEAD"],capture=True).strip(),
            "upstream_sources":sources,"version":VERSION,"packages":reports,
            "archive_builds":False,"publication":False,
            "private_cli_archive_sha256":hashlib.sha256(cli_archive.read_bytes()).hexdigest(),
            "development_upstream_archives":upstream_reports if a.mode=="coordinated" else []}
    if staged_upstream is not None:
        report["staged_upstream"]=staged_upstream
        report["strict_staged_registry"]=True
        report["live_registry_qualification"]=False
        # Check all archived Cargo.lock identities, including the private CLI.
        expected={**staged_upstream["packages"],**{r["name"]:{"version":VERSION,"sha256":r["sha256"]} for r in reports}}
        for archive in [*cargo_out.glob("*.crate"),cli_archive]:
            with tarfile.open(archive) as t:
                lock=tomllib.loads(t.extractfile(archive.name.removesuffix(".crate")+"/Cargo.lock").read().decode())
                for dep in lock["package"]:
                    if dep["name"] not in expected or dep["name"]==archive.name.removesuffix("-"+VERSION+".crate"):
                        continue
                    item=expected[dep["name"]]
                    assert dep["version"]==item["version"] and dep.get("source")==REGISTRY and dep.get("checksum")==item["sha256"],(archive.name,dep)
    receipt=out/"report.json"
    receipt.write_text(json.dumps(report,indent=2)+"\n")
    if a.archive_only:return
    # A separate project, resolving the *actual archives* from the local registry.
    consumer=out/"consumer";(consumer/"src").mkdir(parents=True);(consumer/"tests").mkdir()
    (consumer/"src/main.rs").write_text("fn main() {}\n")
    test=(ROOT/"crates/plybyte/tests/native_preview.rs").read_text()
    test=test.replace('#![cfg(feature = "native")]\n','').replace("chessdb_core_poc::","chessdb::")
    (consumer/"tests/native.rs").write_text(test)
    canonical=(ROOT/"crates/plybyte/tests/canonical_native.rs").read_text().replace('#![cfg(feature = "native")]\n','')
    (consumer/"tests/canonical.rs").write_text(canonical)
    portfolio=(ROOT/"crates/plybyte/tests/portfolio_profiles.rs").read_text().replace('#![cfg(feature = "native")]\n','')
    (consumer/"tests/portfolio.rs").write_text(portfolio)
    cbver=next(p["version"] for p in meta["packages"] if p["name"]=="cbvault")
    cdver=next(p["version"] for p in meta["packages"] if p["name"]=="chessdb")
    gcver=next(p["version"] for p in meta["packages"] if p["name"]=="gigachess")
    (consumer/"Cargo.toml").write_text(f'''[package]
name="plybyte-direct-consumer"
version="0.0.0"
edition="2021"
[workspace]
[dependencies]
plybyte={{version="={VERSION}",features=["cbvault"]}}
plybyte-lmdb-sys="={VERSION}"
plybyte-core="={VERSION}"
cbvault="={cbver}"
chessdb="={cdver}"
gigachess="={gcver}"
serde_json="1"
sha2="=0.10.9"
[dev-dependencies]
chessdb-conformance="={cdver}"
[features]
research=["plybyte/research"]
[[test]]
name="native"
required-features=["research"]
[build-dependencies]
cc="1"
''')
    spec=importlib.util.spec_from_file_location("abi",ROOT/"scripts/lmdb-abi-probe.py")
    abi=importlib.util.module_from_spec(spec);spec.loader.exec_module(abi)
    report["abi"]=abi.generate(consumer,sys)
    env=dict(os.environ,RUSTUP_TOOLCHAIN=a.msrv,CARGO_TARGET_DIR=str(out/"consumer-target"),
             LIBCLANG_PATH=str(out/"no-libclang"),CARGO_INCREMENTAL="0",CARGO_BUILD_JOBS="2")
    def cr(*args,cwd=consumer,capture=False):
        return run(["cargo","--config",cfg,*args],cwd,env=env,capture=capture)
    cr("generate-lockfile")
    graph=cr("tree","--locked",capture=True)
    (out/"consumer-tree.txt").write_text(graph)
    assert "bindgen v" not in graph and "clang-sys v" not in graph and "redb v" not in graph
    cr("test","--locked","--test","abi","--","--nocapture")
    report["abi_verified"]=True
    receipt.write_text(json.dumps(report,indent=2)+"\n")
    cr("test","--locked","--test","canonical","--","--nocapture")
    cr("test","--locked","--test","portfolio","--","--nocapture")
    cr("test","--locked","--features","research","--test","native","--","--nocapture")
    shutil.copyfile(consumer/"Cargo.lock",out/"consumer-Cargo.lock")
    if staged_upstream is not None:
        lock=tomllib.loads((consumer/"Cargo.lock").read_text())
        for name,item in expected.items():
            if name in ("cbvault-cli","chessdb-conformance"):continue
            rows=[x for x in lock["package"] if x["name"]==name]
            assert len(rows)==1 and rows[0]["version"]==item["version"] and rows[0].get("source")==REGISTRY and rows[0].get("checksum")==item["sha256"],(name,rows)

    cr("install","--locked","--registry","crates-io","--version","="+VERSION,"--root",out/"installed","plybyte-cli")
    exe=out/"installed/bin/plybyte"
    if not exe.exists():exe=exe.with_suffix(".exe")
    run([python_runtime.executable,ROOT/"scripts/native-preview-cli.py",exe])
    # Audit compiled libpg_mdb.a/pg_mdb.lib and installed plybyte-cli binary for zero unprefixed LMDB symbols.
    sym_lib=run([python_runtime.executable,ROOT/"scripts/check-lmdb-symbols.py","--target-dir",out/"consumer-target"],capture=True)
    sym_cli=run([python_runtime.executable,ROOT/"scripts/check-lmdb-symbols.py","--artifact",exe,"--no-require-all"],capture=True)
    (out/"symbol-audit.txt").write_text(sym_lib+"\n"+sym_cli,encoding="utf-8")
    report["symbol_audit_verified"]=True
    # Clean-slate default-feature external consumer + compile-fail checks against unpacked archives.
    clean_api=run([python_runtime.executable,ROOT/"scripts/check-clean-api.py","--config",cfg,"--version",VERSION,"--msrv",a.msrv],capture=True)
    (out/"clean-api-audit.txt").write_text(clean_api,encoding="utf-8")
    report["clean_api_verified"]=True
    report["archive_builds"]=True
    report["msrv"]=a.msrv
    report["external_archive_install_verified"]=True
    # A second native package with the same links="pg_mdb" identity must be rejected.
    conflict=out/"conflict";(conflict/"src").mkdir(parents=True);(conflict/"other/src").mkdir(parents=True)
    (conflict/"src/main.rs").write_text("fn main(){}\n")
    (conflict/"other/src/lib.rs").write_text("")
    (conflict/"other/build.rs").write_text("fn main(){}\n")
    (conflict/"other/Cargo.toml").write_text('[package]\nname="another-pg-mdb"\nversion="0.0.0"\nedition="2021"\nlinks="pg_mdb"\n')
    (conflict/"Cargo.toml").write_text(f'[package]\nname="conflict"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[dependencies]\nplybyte-lmdb-sys="={VERSION}"\nanother-pg-mdb={{path="other"}}\n')
    p=subprocess.run(["cargo","--config",str(cfg),"metadata","--format-version","1"],cwd=conflict,env=env,text=True,capture_output=True)
    (out/"link-conflict.txt").write_text(p.stderr)
    assert p.returncode and "links" in p.stderr and "pg_mdb" in p.stderr,p.stderr
    report["cargo_link_conflict_verified"]=True
    # A crate declaring links="lmdb" must coexist cleanly with links="pg_mdb".
    coex=out/"coex-lmdb";(coex/"src").mkdir(parents=True);(coex/"other/src").mkdir(parents=True)
    (coex/"src/main.rs").write_text("fn main(){}\n")
    (coex/"other/src/lib.rs").write_text("")
    (coex/"other/build.rs").write_text("fn main(){}\n")
    (coex/"other/Cargo.toml").write_text('[package]\nname="other-lmdb"\nversion="0.0.0"\nedition="2021"\nlinks="lmdb"\n')
    (coex/"Cargo.toml").write_text(f'[package]\nname="coex"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[dependencies]\nplybyte-lmdb-sys="={VERSION}"\nother-lmdb={{path="other"}}\n')
    p2=subprocess.run(["cargo","--config",str(cfg),"metadata","--format-version","1"],cwd=coex,env=env,text=True,capture_output=True)
    assert p2.returncode==0,p2.stderr
    report["cargo_lmdb_coexistence_verified"]=True
    # Genuine dual-LMDB coexistence against unpacked .crate archives in BOTH link orders.
    dual=run([python_runtime.executable,ROOT/"scripts/check-dual-lmdb.py","--unpacked",unpack,"--version",VERSION,"--msrv",a.msrv],capture=True)
    (out/"real-link-collision.txt").write_text(dual,encoding="utf-8")
    assert "DUAL_LMDB_COEXISTENCE_OK order=plybyte-first" in dual and "DUAL_LMDB_COEXISTENCE_OK order=other-first" in dual,dual
    report["dual_lmdb_orders_verified"]=True
    report["real_link_probe"]="isolated pg_mdb (1.0.3) + lmdb-master-sys (0.9.70) coexisted cleanly in both link orders"
    receipt.write_text(json.dumps(report,indent=2)+"\n")
    # CLI distribution contains all explicit notices and a dependency inventory.
    cli=out/"cli";(cli/"bin").mkdir(parents=True)
    shutil.copy2(exe,cli/"bin"/exe.name)
    for name,p in [("LICENSE",ROOT/"LICENSE"),("LICENSE-HEED",paths["plybyte-heed3"]/"LICENSE"),
                   ("LICENSE-SYS",sys/"LICENSE-APACHE"),("LICENSE-LMDB",sys/"LICENSE-LMDB"),
                   ("NATIVE-PROVENANCE.md",sys/"NATIVE-PROVENANCE.md"),
                   ("README.md",ROOT/"crates/plybyte-cli/README.md")]:
        shutil.copyfile(p,cli/name)
    source=sys/"lmdb/libraries/liblmdb"
    (cli/"NOTICE-LMDB").write_text("\n\n".join(n+"\n"+(source/n).read_text().split("*/",1)[0]+"*/"
                                               for n in ("mdb.c","midl.c","module.c","lmdb.h","midl.h")))
    run([python_runtime.executable,ROOT/"scripts/dependency-notices.py",ROOT/"crates/plybyte-cli/Cargo.toml",cli])
    shutil.make_archive(str(out/"plybyte-cli"),"zip",root_dir=cli)
    report["cli_sha256"]=hashlib.sha256((out/"plybyte-cli.zip").read_bytes()).hexdigest()
    receipt.write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))


if __name__=="__main__":
    main()
