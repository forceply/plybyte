#!/usr/bin/env python3
"""Audit compiled native library or binary symbols for strict pg_mdb_* isolation."""
import argparse
import glob
import os
import pathlib
import re
import shutil
import subprocess
import sys

REQUIRED_SYMS = {
    "pg_mdb_version",
    "pg_mdb_env_create",
    "pg_mdb_env_open",
    "pg_mdb_txn_begin",
    "pg_mdb_get",
    "pg_mdb_put",
    "pg_mdb_midl_alloc",
    "pg_mdb_modload",
}

FORBIDDEN_RE = re.compile(r"^(?:mdb_|midl_|_mdb_|lmdb_)")
# Mach-O uses a single leading underscore for all C symbols; x86 COFF can also do so.
STRIP_SINGLE_UNDERSCORE = sys.platform == "darwin"


def normalize_sym(sym: str) -> str:
    if STRIP_SINGLE_UNDERSCORE and sym.startswith("_") and not sym.startswith("__"):
        return sym[1:]
    if sym.startswith("_pg_mdb_"):
        return sym[1:]
    if sym.startswith("_mdb_"):
        return sym[1:]
    return sym


def find_dumpbin() -> str | None:
    found = shutil.which("dumpbin")
    if found:
        return found
    for pattern in [
        r"C:\Program Files\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\bin\Host*\*\dumpbin.exe",
        r"C:\Program Files (x86)\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\bin\Host*\*\dumpbin.exe",
    ]:
        matches = sorted(glob.glob(pattern))
        if matches:
            return matches[-1]
    return None


def find_llvm_nm() -> str | None:
    for cand in ("llvm-nm", "nm"):
        found = shutil.which(cand)
        if found:
            return found
    # Check rustup llvm-tools-preview if installed
    rustc = shutil.which("rustc")
    if rustc:
        sysroot = subprocess.check_output([rustc, "--print", "sysroot"], text=True).strip()
        for pat in [
            f"{sysroot}/lib/rustlib/*/bin/llvm-nm*",
        ]:
            matches = sorted(glob.glob(pat))
            if matches:
                return matches[0]
    return None


def parse_nm(path: pathlib.Path, tool: str) -> tuple[set[str], str]:
    # -g: external/global only; --defined-only unsupported on macOS classic nm, filter in Python.
    args = [tool, "-g", str(path)]
    out = subprocess.check_output(args, text=True, errors="replace")
    defined = set()
    for line in out.splitlines():
        parts = line.strip().split()
        if len(parts) == 3:
            _addr, typ, name = parts
            if typ in {"T", "D", "B", "R", "C", "W", "V", "G", "S"}:
                defined.add(name)
        elif len(parts) == 2:
            typ, name = parts
            if typ in {"T", "D", "B", "R", "C", "W", "V", "G", "S"}:
                defined.add(name)
    return defined, f"{tool} -g"


def parse_dumpbin(path: pathlib.Path, tool: str) -> tuple[set[str], str]:
    out = subprocess.check_output([tool, "/symbols", str(path)], text=True, errors="replace")
    defined = set()
    # Example line:
    # 00A 00000000 SECT4  notype ()    External     | pg_mdb_version
    for line in out.splitlines():
        if "External" not in line or "UNDEF" in line or "|" not in line:
            continue
        if "SECT" not in line:
            continue
        name = line.split("|", 1)[1].strip().split()[0]
        defined.add(name)
    return defined, f"{tool} /symbols"


def find_pg_mdb_lib(target_dir: pathlib.Path) -> pathlib.Path:
    matches = []
    for name in ("libpg_mdb.a", "pg_mdb.lib"):
        matches.extend(target_dir.rglob(name))
    # Prefer plybyte-lmdb-sys build output
    matches = sorted(
        (m for m in matches if "plybyte-lmdb-sys" in m.as_posix()),
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    if not matches:
        raise SystemExit(f"ERROR: could not find libpg_mdb.a or pg_mdb.lib under {target_dir}")
    return matches[0]


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--target-dir", type=pathlib.Path, help="Search this Cargo target-dir for libpg_mdb.a / pg_mdb.lib")
    ap.add_argument("--artifact", type=pathlib.Path, help="Audit this specific library or executable")
    ap.add_argument("--require-all", action="store_true", default=True, help="Require core pg_mdb_* exports")
    ap.add_argument("--no-require-all", dest="require_all", action="store_false")
    args = ap.parse_args()

    if bool(args.target_dir) == bool(args.artifact):
        ap.error("pass exactly one of --target-dir or --artifact")

    artifact = args.artifact if args.artifact else find_pg_mdb_lib(args.target_dir)
    if not artifact.is_file():
        raise SystemExit(f"ERROR: artifact not found: {artifact}")

    if sys.platform == "win32":
        dumpbin = find_dumpbin()
        if dumpbin:
            raw_syms, tool_used = parse_dumpbin(artifact, dumpbin)
        else:
            nm = find_llvm_nm()
            if not nm:
                raise SystemExit("ERROR: neither dumpbin nor llvm-nm found on Windows")
            raw_syms, tool_used = parse_nm(artifact, nm)
    else:
        nm = find_llvm_nm()
        if not nm:
            raise SystemExit("ERROR: nm not found")
        raw_syms, tool_used = parse_nm(artifact, nm)

    norm_syms = {normalize_sym(s) for s in raw_syms}
    # On Windows, exclude CRT/linker symbols starting with _mdb_? No, FORBIDDEN_RE catches _mdb_ too.
    forbidden = sorted(s for s in norm_syms if FORBIDDEN_RE.match(s))
    pg_syms = sorted(s for s in norm_syms if s.startswith("pg_mdb_"))

    print(f"SYMBOL AUDIT ({tool_used}): {artifact}")
    print(f"  total_defined_global_symbols={len(norm_syms)} pg_mdb_symbols={len(pg_syms)} unprefixed_lmdb_symbols={len(forbidden)}")
    if forbidden:
        print(f"FAIL: unprefixed LMDB symbols exported: {forbidden}", file=sys.stderr)
        sys.exit(1)
    if args.require_all:
        missing = sorted(REQUIRED_SYMS - norm_syms)
        if missing:
            print(f"FAIL: missing required pg_mdb_* symbols: {missing}", file=sys.stderr)
            sys.exit(1)
    print(f"PASS: zero unprefixed LMDB symbols; {len(pg_syms)} pg_mdb_* exports verified.")
    if pg_syms:
        print("  sample_pg_mdb:", ", ".join(pg_syms[:8]))


if __name__ == "__main__":
    main()
