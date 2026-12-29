#!/usr/bin/env python3
"""Repository guard: all production PGN operations use the shared PgnVault adapter."""
from pathlib import Path
import re
import argparse
import tomllib
root=Path(__file__).resolve().parents[1]
manifest=tomllib.loads((root/"Cargo.toml").read_text(encoding="utf-8"))
deps=manifest["workspace"]["dependencies"]
assert deps["pgnvault-core"] == deps["pgnvault-driver"] == "=0.4.1"
assert not manifest.get("patch"), "no unpublished/path override"
adapter=(root/"crates/plybyte-core/src/pgn.rs").read_text(encoding="utf-8")
for symbol in ("scan_partition_reader_with_observer","read_pgn_games_bytes","write_pgn_game","strict_canonical_interchange"):
    assert symbol in adapter, symbol
assert ".write_all(" not in adapter, "PGN byte framing is exclusively upstream (ADR-006)"
# Direct production SAN parsing outside GigaChess/PgnVault is not allowed.
# Test modules and examples are not production paths. Current production
# implementation contains no such functions at all.
pattern=re.compile(r"\b(?:san_to_move|move_to_san|match_termination_at|split_symbolic_nag|parse_line|struct Lexer|enum Token)\b")
for p in (root/"crates").glob("*/src/**/*.rs"):
    if p.name=="pgn.rs" and p.parent.parent.name!="plybyte-core":
        raise AssertionError(f"unexpected independent PGN module: {p}")
    for n,line in enumerate(p.read_text(encoding="utf-8").splitlines(),1):
        if line.lstrip().startswith("//"):
            continue
        assert not pattern.search(line), (str(p.relative_to(root)),n,line)
# Direct PgnVault imports and dependencies must be centralized in the
# storage-independent adapter. Do not let another package grow a parallel
# PGN policy or a private implementation.
for p in (root/"crates").glob("*/Cargo.toml"):
    doc=tomllib.loads(p.read_text(encoding="utf-8"))
    for section in ("dependencies","build-dependencies","dev-dependencies"):
        for dep,value in doc.get(section,{}).items():
            actual=value.get("package",dep) if isinstance(value,dict) else dep
            if actual in ("pgnvault","pgnvault-core","pgnvault-driver"):
                assert p.parent.name=="plybyte-core" and section=="dependencies", (p,section,dep)
for p in (root/"crates").glob("*/src/**/*.rs"):
    if p != root/"crates/plybyte-core/src/pgn.rs":
        assert not re.search(r"\bpgnvault_(?:core|driver)\s*::",p.read_text(encoding="utf-8")),p
# During local prepublication architecture inspection no registry lock exists
# yet. CI always uses the default path and requires exact checksummed packages.
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("--architecture-only",action="store_true")
args=parser.parse_args()
if not args.architecture_only:
    lock=tomllib.loads((root/"Cargo.lock").read_text(encoding="utf-8"))["package"]
    for n in ("pgnvault-core","pgnvault-driver"):
        matches=[r for r in lock if r["name"]==n and r["version"]=="0.4.1"]
        assert len(matches)==1 and matches[0]["source"].startswith("registry+") and matches[0]["checksum"]=={"pgnvault-core":"eead62be2d818474542d0c86118c09c04bcac3e20fcd31df858c07d11d10998a","pgnvault-driver":"a1dca9230f1374e5a11c6c2b6c3bae649837697a39dd40e94a9ee9471ab037fe"}[n],(n,matches)
    for r in lock:
        if r["name"] in ("pgnvault-core","pgnvault-driver") and r["version"]!="0.4.1":
            raise AssertionError(("unexpected second PGN identity",r))
    assert not any(r["name"].startswith("cbvault") for r in lock), "CBVault must not resolve in core workspace"
    chess=[r for r in lock if r["name"]=="gigachess"]
    assert len(chess)==1 and chess[0]["version"]=="0.6.1" and chess[0]["checksum"]=="5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f",chess
print("Shared PGN architecture guard passed"+(" (prepublication only)" if args.architecture_only else " (registry lock verified)"))
