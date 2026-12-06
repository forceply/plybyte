#!/usr/bin/env python3
"""Stage exact coordinated sources as registry-shaped packages. No publication.

The stage is a rehearsal workspace, not a release authorization. Runtime
dependencies are versioned path siblings for pre-publication testing; Cargo
strips path keys from archive manifests. Use an independently validated lock
and six-platform package/consumer rehearsal before authorizing upload.
"""
import argparse
import importlib.util
import json
import pathlib
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]
PLAN = json.loads((ROOT / "release/coordinated-0.3.0-plan.json").read_text())
PINS = PLAN["pins"]
VERSIONS = PLAN["versions"]
ORDER = PLAN["cargo_order"]
spec = importlib.util.spec_from_file_location("stage", ROOT / "scripts/stage-release-rust.py")
stage = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stage)


def archive(repo, rev, destination, paths):
    destination.mkdir(parents=True, exist_ok=False)
    # No working-tree files or private fixture data are admitted.
    with subprocess.Popen(["git", "-C", str(repo), "archive", rev, "--", *paths],
                          stdout=subprocess.PIPE) as proc:
        with tarfile.open(fileobj=proc.stdout, mode="r|") as t:
            t.extractall(destination, filter="data")
        if proc.wait():
            raise RuntimeError(f"archive failed: {rev}")


def read_manifest(path):
    return tomllib.loads(path.read_text())


def normalize_deps(m, root, versions):
    for container in [m, *m.get("target", {}).values()]:
        container.pop("dev-dependencies", None)
        for section in ("dependencies", "build-dependencies"):
            for key, dep in list(container.get(section, {}).items()):
                if isinstance(dep, dict) and dep.get("workspace"):
                    base = root["dependencies"][key]
                    dep = ({"version": base} if isinstance(base, str) else dict(base)) | {
                        k: v for k, v in dep.items() if k != "workspace"
                    }
                package = dep.get("package", key) if isinstance(dep, dict) else key
                if package == "chessdb-core-poc":
                    package = "chessdb-core"
                if package in versions:
                    dep = dict(dep) if isinstance(dep, dict) else {}
                    for field in ("git", "rev", "tag", "branch", "registry"):
                        dep.pop(field, None)
                    dep.update(path="../" + package, version="=" + versions[package])
                    if package != key:
                        dep["package"] = package
                container[section][key] = dep


def stage_cb(source, dest, versions):
    workspace = read_manifest(source / "Cargo.toml")["workspace"]
    for name in ("cbvault-format", "cbvault-chess", "cbvault", "cbvault-cli"):
        src = source / "crates" / name
        dst = dest / name
        dst.mkdir()
        shutil.copytree(src / "src", dst / "src")
        shutil.copyfile(src / "README.md", dst / "README.md")
        shutil.copyfile(source / "LICENSE", dst / "LICENSE")
        if (src / "build.rs").exists():
            shutil.copyfile(src / "build.rs", dst / "build.rs")
        m = read_manifest(src / "Cargo.toml")
        for key, value in list(m["package"].items()):
            if isinstance(value, dict) and value.get("workspace"):
                m["package"][key] = workspace["package"][key]
        m["package"].update(version=versions[name], autoexamples=False,
                            autotests=False, autobenches=False)
        for key in ("example", "test", "bench"):
            m.pop(key, None)
        m["lints"] = workspace["lints"]
        normalize_deps(m, workspace, versions)
        stage.dump(dst / "Cargo.toml", m)


def stage_common(source, dest, versions):
    src = source / "research/shared-api-poc"
    dst = dest / "chessdb-core"
    dst.mkdir()
    shutil.copytree(src / "src", dst / "src")
    shutil.copyfile(src / "LICENSE", dst / "LICENSE")
    shutil.copyfile(src / "README.md", dst / "README.md")
    m = read_manifest(src / "Cargo.toml")
    m["package"].update(name="chessdb-core", version=versions["chessdb-core"])
    m["package"].pop("publish", None)
    m.pop("workspace", None)
    normalize_deps(m, {}, versions)
    stage.dump(dst / "Cargo.toml", m)
    with (dst / "README.md").open("a") as f:
        f.write("\n## Coordinated preview\n\nPublic package: chessdb-core. "
                "Use identical crate versions in both database consumers. "
                "The API is experimental; backend capabilities and source inventory "
                "requirements are explicit.\n")


def verify_graph(dest, versions):
    graph = {}
    for name in ORDER:
        m = read_manifest(dest / name / "Cargo.toml")
        assert m["package"]["name"] == name
        assert m["package"]["version"] == versions[name]
        assert m["package"].get("publish") is not False
        deps = set()
        for container in [m, *m.get("target", {}).values()]:
            for section in ("dependencies", "build-dependencies"):
                for key, dep in container.get(section, {}).items():
                    if isinstance(dep, dict):
                        assert "git" not in dep and "workspace" not in dep, (name, key)
                        package = dep.get("package", key)
                        if "path" in dep:
                            assert package in versions, (name, key, dep)
                            assert dep["version"] == "=" + versions[package]
                            assert dep["path"] == "../" + package
                            deps.add(package)
        assert all(ORDER.index(d) < ORDER.index(name) for d in deps), (name, deps)
        assert (dest / name / "README.md").is_file(), name
        assert any(p.name.startswith("LICENSE") for p in (dest / name).iterdir()), name
        graph[name] = sorted(deps)
    return graph


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=pathlib.Path)
    parser.add_argument("--plybyte", type=pathlib.Path, default=ROOT)
    parser.add_argument("--cbvault", type=pathlib.Path, required=True)
    parser.add_argument("--gigachess", type=pathlib.Path, required=True)
    parser.add_argument("--generate-lock", action="store_true",
                        help="Create a candidate rehearsal lock; review before committing it.")
    args = parser.parse_args()
    dest = args.destination.resolve()
    assert not dest.exists(), dest
    versions = {n: VERSIONS["plybyte"] for n in ORDER if n.startswith("plybyte")}
    versions.update({n: VERSIONS["cbvault"] for n in ORDER if n.startswith("cbvault")})
    versions.update({n: VERSIONS[n] for n in ("gigachess", "chessdb-core")})
    with tempfile.TemporaryDirectory(prefix="coordinated-source-", dir=dest.parent) as td:
        tmp = pathlib.Path(td)
        archive(args.plybyte, PINS["plybyte"], tmp / "pb",
                ["Cargo.toml", "Cargo.lock", "crates", "vendor", "LICENSE",
                 "benchmarks/lmdb-qualification/upstream/1.0.3"])
        archive(args.plybyte, PINS["common"], tmp / "common",
                ["research/shared-api-poc"])
        archive(args.cbvault, PINS["cbvault"], tmp / "cb",
                ["Cargo.toml", "LICENSE", "crates"])
        # Version-aligned package staging is source-identical to qualified
        # consumer source. Refuse unnoticed chess runtime/test changes.
        subprocess.run(["git", "-C", str(args.gigachess), "diff", "--quiet",
                        PINS["gigachess_consumer"], PINS["gigachess_package"], "--",
                        "src", "tests", "build.rs"], check=True)
        stage.ROOT = tmp / "pb"
        external = {n: (n, versions[n]) for n in
                    ("gigachess", "cbvault", "cbvault-format", "cbvault-chess")}
        external["chessdb-core-poc"] = ("chessdb-core", versions["chessdb-core"])
        stage.stage(dest, version=VERSIONS["plybyte"], external=external, validate=False)
        stage_common(tmp / "common", dest, versions)
        stage_cb(tmp / "cb", dest, versions)
        archive(args.gigachess, PINS["gigachess_package"], dest / "gigachess",
                ["Cargo.toml", "Cargo.lock", "src", "tests", "benches", "examples",
                 "scripts/own_magics.rs", "build.rs", "README.md",
                 "docs/native-geometry-see.md", "CHANGELOG.md", "MIGRATION.md",
                 "LICENSE", "assets/logo.png"])
        # Cargo owns workspace profiles; native GigaChess runtime is unchanged.
        m = read_manifest(dest / "gigachess/Cargo.toml")
        m.pop("profile", None)
        stage.dump(dest / "gigachess/Cargo.toml", m)
        stage.dump(dest / "Cargo.toml", {"workspace": {"resolver": "3", "members": ORDER}})
        graph = verify_graph(dest, versions)
        lock = ROOT / "release/coordinated-Cargo.lock"
        if args.generate_lock:
            shutil.copyfile(tmp / "pb/Cargo.lock", dest / "Cargo.lock")
            subprocess.run(["cargo", "update", "--workspace", "--manifest-path",
                            str(dest / "Cargo.toml")], check=True)
        else:
            shutil.copyfile(lock, dest / "Cargo.lock")
        meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked",
                                                   "--format-version", "1", "--manifest-path",
                                                   str(dest / "Cargo.toml")]))
        for name in ("gigachess", "chessdb-core", "cbvault"):
            pkgs = [p for p in meta["packages"] if p["name"] == name]
            assert len(pkgs) == 1, (name, [p["id"] for p in pkgs])
            assert pkgs[0]["version"] == versions[name]
        report = {"status": "registry-shaped source and lock resolution passed",
                  "publication": False, "pins": PINS, "versions": versions,
                  "order": ORDER, "runtime_dependency_graph": graph}
        (dest / "preflight.json").write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
