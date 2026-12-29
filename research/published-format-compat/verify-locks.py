"""Require independent actual registry writer and coherent candidate reader."""
from pathlib import Path
import tomllib

root = Path(__file__).resolve().parent
repo = root.parents[1]
registry = "registry+https://github.com/rust-lang/crates.io-index"
for role, version, giga, pgn in (
    ("writer", "0.3.0", "0.6.0", "0.3.2"),
    ("reader", "0.4.0", "0.6.1", "0.4.1"),
):
    packages = tomllib.loads((root / role / "Cargo.lock").read_text())["package"]
    for name, required in {
        "plybyte": version,
        "plybyte-core": version,
        "plybyte-native": version,
        "plybyte-index": version,
        "plybyte-heed3": version,
        "plybyte-lmdb-sys": version,
        "gigachess": giga,
        "chessdb": "0.5.0",
        "pgnvault-core": pgn,
        "pgnvault-driver": pgn,
    }.items():
        entries = [p for p in packages if p["name"] == name]
        assert len(entries) == 1 and entries[0]["version"] == required, (role, name, entries)
        if role == "writer" or not name.startswith("plybyte"):
            assert entries[0]["source"] == registry and entries[0]["checksum"], (role, name)
        else:
            assert "source" not in entries[0], (role, name)
    assert not any(p.get("source", "").startswith("git+") or p["name"].startswith("cbvault") for p in packages)
    baseline_path = repo / ("Cargo.lock" if role == "reader" else "crates/plybyte-cli/Cargo.lock")
    def identity(p):
        return p["name"], p["version"], p.get("source"), p.get("checksum")
    baseline = {identity(p) for p in tomllib.loads(baseline_path.read_text())["package"]}
    tool = f"plybyte-{'030-format-writer' if role == 'writer' else '040-format-reader'}"
    assert all(identity(p) in baseline or p["name"] == tool for p in packages), role
    print(f"{role}: independent locked PlyByte {version} / GigaChess {giga} / PgnVault {pgn}")
