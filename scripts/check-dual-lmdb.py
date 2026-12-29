#!/usr/bin/env python3
"""Run dual-LMDB (PlyByte 1.0.3 pg_ + lmdb-master-sys 0.9.70) in both dependency/link orders."""
import argparse
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
PROBE_MAIN = (ROOT / "tools/native-link-probe/src/main.rs").read_text()
ORDER_NAMES = ["plybyte-core", "plybyte-lmdb-sys", "plybyte-heed3", "plybyte-index", "plybyte-native", "plybyte"]


def run(cmd, cwd, env):
    print("+", " ".join(map(str, cmd)), flush=True)
    return subprocess.run(list(map(str, cmd)), cwd=cwd, env=env, text=True,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=True).stdout


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--unpacked", type=pathlib.Path, help="Directory of unpacked <crate>-<version> archives")
    ap.add_argument("--workspace", type=pathlib.Path, help="Workspace root directory (defaults to repository root)")
    ap.add_argument("--version", default="0.4.0")
    ap.add_argument("--msrv", default=None)
    args = ap.parse_args()

    ws = args.workspace.resolve() if args.workspace else ROOT
    probe_main = (ws / "tools/native-link-probe/src/main.rs").read_text()

    env = dict(os.environ)
    if args.msrv:
        env["RUSTUP_TOOLCHAIN"] = args.msrv
    env.setdefault("CARGO_INCREMENTAL", "0")
    env.setdefault("CARGO_BUILD_JOBS", "2")

    outputs = []
    with tempfile.TemporaryDirectory(prefix="plybyte-dual-lmdb-") as tmp:
        base = pathlib.Path(tmp)
        env["LIBCLANG_PATH"] = str(base / "no-libclang")

        if args.unpacked:
            unpacked = args.unpacked.resolve()
            patch_lines = [
                f'{n} = {{ path = {json.dumps((unpacked / f"{n}-{args.version}").as_posix())} }}'
                for n in ORDER_NAMES
            ]
            plybyte_dep = f'plybyte = "={args.version}"'
            sys_dep = f'plybyte-lmdb-sys = "={args.version}"'
            patch_block = "[patch.crates-io]\n" + "\n".join(patch_lines) + "\n"
        else:
            plybyte_dep = f'plybyte = {{ path = {json.dumps((ws / "crates/plybyte").as_posix())} }}'
            sys_dep = f'plybyte-lmdb-sys = {{ path = {json.dumps((ws / "vendor/lmdb-master3-sys").as_posix())} }}'
            patch_block = ""

        # Order A: PlyByte declared before lmdb-master-sys
        # Order B: lmdb-master-sys linked via helper crate first, PlyByte linked via helper crate second
        for order in ("plybyte-first", "other-first"):
            proj = base / order
            (proj / "src").mkdir(parents=True)
            if order == "plybyte-first":
                (proj / "Cargo.toml").write_text(f"""[package]
name = "dual-lmdb-plybyte-first"
version = "0.0.0"
edition = "2021"
[workspace]
[dependencies]
{plybyte_dep}
{sys_dep}
lmdb-master-sys = "=0.2.6"
sha2 = "=0.10.9"
{patch_block}""")
                (proj / "src/main.rs").write_text(probe_main)
            else:
                # Distinct crate-graph order forcing lmdb-master-sys to be resolved and compiled first,
                # plus an explicit links="lmdb" dummy crate proving Cargo allows links="lmdb" alongside links="pg_mdb".
                (proj / "lmdb-links-dummy/src").mkdir(parents=True)
                (proj / "lmdb-links-dummy/build.rs").write_text("fn main() {}\n")
                (proj / "lmdb-links-dummy/src/lib.rs").write_text("pub fn ok() -> bool { true }\n")
                (proj / "lmdb-links-dummy/Cargo.toml").write_text(
                    '[package]\nname = "lmdb-links-dummy"\nversion = "0.0.0"\nedition = "2021"\nlinks = "lmdb"\n'
                )
                (proj / "Cargo.toml").write_text(f"""[package]
name = "dual-lmdb-other-first"
version = "0.0.0"
edition = "2021"
[workspace]
[dependencies]
lmdb-master-sys = "=0.2.6"
lmdb-links-dummy = {{ path = "lmdb-links-dummy" }}
{sys_dep}
{plybyte_dep}
sha2 = "=0.10.9"
{patch_block}""")
                main_rs = probe_main.replace(
                    "fn main() {",
                    "fn main() {\n    assert!(lmdb_links_dummy::ok());",
                    1,
                )
                (proj / "src/main.rs").write_text(main_rs)

            out = run(["cargo", "run", "--", order], proj, env)
            print(out, flush=True)
            assert "PlyByte expected 1.0.3 actual 1.0.3" in out, out
            assert "Other expected 0.9.70 actual 0.9.70" in out, out
            assert f"DUAL_LMDB_COEXISTENCE_OK order={order}" in out, out
            outputs.append(out.strip())

            # Audit compiled libpg_mdb.a / pg_mdb.lib inside this dual-LMDB target dir
            sym_out = run(
                [sys.executable, ROOT / "scripts/check-lmdb-symbols.py", "--target-dir", proj / "target"],
                proj,
                env,
            )
            print(sym_out, flush=True)
            assert "PASS: zero unprefixed LMDB symbols" in sym_out, sym_out

    print("ALL_DUAL_LMDB_CHECKS_PASSED")


if __name__ == "__main__":
    main()
