<p align="center">
  <img src="./assets/logo.png" width="220" alt="PlyByte logo — compact binary chess encoding" />
</p>

# PlyByte

**Native, transactional chess database engine for Rust.**

PlyByte is ForcePly's own writable database engine: compact binary game storage, durable edits, configurable indexes and high-performance chess search. One shared ChessDB query contract serves both personal game collections and large reference databases, while the native LMDB engine owns storage and execution.

[![Rust 1.88+](https://img.shields.io/badge/Rust-1.88%2B-orange)](https://www.rust-lang.org/) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

## Version 0.3.0

The first public Rust and native CLI release is in final registry qualification. The engine is implemented; [full release preparation source](https://github.com/forceply/plybyte/tree/ce547d53257790a5b9c0463497709f5e2d3e66e1) is available. No crates.io availability or stable physical format is claimed until publication. Pre-1.0 API and storage formats can change. Keep canonical JSONL backups.

### What PlyByte offers

- **Transactional editing:** official LMDB 1.0.3, snapshot-scoped reads, durable insert/replace/delete, explicit conflict handling and verified compacted copies.
- **Chess-aware search:** typed metadata, exact positions, fragments, Material and pawn conditions, annotation membership, variations, move windows, persistence, counts, bounded pagination and separate witnesses.
- **Native opening exploration:** continuation statistics, ranked game pages and snapshot-bound reusable preparation.
- **Configurable indexes:** choose compact storage, personal metadata/advanced search or a heavily indexed reference database; opening acceleration is independently configurable.
- **Direct exchange:** annotated PGN, canonical logical JSONL and optional native CBH/2CBH import through published CBVault 0.6.0, without intermediate PGN.
- **Shared foundation:** ChessDB 0.4.0, GigaChess 0.5.1, Board96 positions and compact 16-bit moves2.

## Performance and design trade-offs

Earlier paired native qualification demonstrated the benefits of conservative reachability pruning, terminal classification and borrowed move traversal. In a 25k-game four-worker comparison with the then-current CBVault baseline, matching query output was checked:

| Workload | PlyByte auto | CBVault historical | Relative result |
|---|---:|---:|---|
| Rare fragment | 4.27 ms | 42.85 ms | **10.0× faster** |
| Compound mirrored fragment | 4.65 ms | 54.70 ms | **11.8× faster** |
| Ending + position | 5.24 ms | 41.07 ms | **7.8× faster** |
| Initial fragment | 4.62 ms | 1.92 ms | 2.4× slower |
| Strict last two moves | 8.78 ms | 5.15 ms | 1.7× slower |

[Historical paired run](https://github.com/forceply/plybyte/actions/runs/47317198597). These are not final 0.3.0 versus published CBVault 0.6.0 results.

Earlier million-game reference-profile qualification measured a counted initial-position page in 0.247 ms and a cached opening aggregate in 0.007 ms. Durable single-game edits and inserts/deletes measured approximately 0.4–2.2 ms in a separate million-game qualification. Index construction and storage costs matter: historical compacted one-million-game files were approximately 389 MB for Compact, 389 MB for Opening-only, 1.12 GB for Personal and 4.63 GB for Reference.

[Performance evidence and comparison boundaries](https://github.com/forceply/plybyte/blob/ce547d53257790a5b9c0463497709f5e2d3e66e1/docs/performance-0.3.md) · [Native qualification](https://github.com/forceply/plybyte/actions/runs/49180608018)

## Architecture

| Layer | Role |
|---|---|
| PlyByte facade | Native database, scoped reads, transactional writes and query API |
| ChessDB / ChessDB Exec | Shared typed record, capability, query, witness, cancellation and explorer contracts |
| GigaChess | Chess rules, Board96 and moves2 |
| PlyByte native / index | Binary game storage, candidate planning, exact validation, persistent indexing |
| Heed3 / LMDB 1.0.3 | Single authoritative storage engine and native transactions |

No separate SQL storage or mandatory second database engine. Persistent acceleration and preparation are choices, not prerequisites for opening a compact database. Source-local identity, read snapshots and transaction generations are explicit.

## Getting started

Once 0.3.0 is published, download the verified native CLI ZIP for your platform from GitHub Releases, or build it from the tagged source with `cargo build --locked --release -p plybyte-cli`. ChessBase import is enabled in the distribution. With the executable on your PATH:

```sh
plybyte --help
plybyte create games.plybyte personal
plybyte import games.plybyte games.pgn
plybyte search games.plybyte --player Alpha --limit 25 --count
plybyte fragment games.plybyte Pe4 1 40 25
plybyte opening games.plybyte
plybyte export games.plybyte backup.jsonl
```

For Rust applications:

```toml
[dependencies]
plybyte = "0.3.0"
# Optional ChessBase import:
# plybyte = { version = "0.3.0", features = ["cbvault"] }
```

Use `plybyte::query` and `QuerySession` with a scoped native read snapshot.
The canonical typed model supports richer search than the CLI options.
See the [native facade documentation](https://github.com/forceply/plybyte/blob/ce547d53257790a5b9c0463497709f5e2d3e66e1/crates/plybyte/README.md) and
[canonical session tests](https://github.com/forceply/plybyte/blob/ce547d53257790a5b9c0463497709f5e2d3e66e1/crates/plybyte/tests/canonical_native.rs) for
concrete usage.

## Packages

| Crate | Responsibility |
| --- | --- |
| plybyte | Public Rust facade |
| plybyte-core | Logical records and interchange |
| plybyte-native | LMDB-backed execution |
| plybyte-index | Native indexes and search primitives |
| plybyte-heed3 | Native LMDB integration |
| plybyte-lmdb-sys | Qualified native LMDB bindings |

The CLI is distributed separately as a native executable, not a seventh registry crate.
The last five crates are implementation components; ordinary applications
should depend on the public facade. The non-default research feature exposes
qualification controls, not a supported consumer query API. Python and npm
bindings are not part of this release.

## Related projects

- [GigaChess](https://github.com/itshak/gigachess-rs): chess rules, Board96 and moves2.
- [ChessDB](https://github.com/forceply/chessdb): shared native query contracts.
- [CBVault](https://github.com/itshak/cbvault): native ChessBase access.
- [ScidVault](https://github.com/forceply/scidvault): native SCID access.
- [PlyBridge](https://github.com/itshak/plybridge): database conversion application.

See [integration evidence](https://github.com/forceply/plybyte/blob/ce547d53257790a5b9c0463497709f5e2d3e66e1/docs/canonical-native-v03-integration.md),
[release preparation](https://github.com/forceply/plybyte/blob/ce547d53257790a5b9c0463497709f5e2d3e66e1/release/README.md), and the
[ForcePly repository](https://github.com/forceply/plybyte).
The supported distribution targets are Linux, macOS and Windows on x64
and ARM64; final release receipts establish the exact qualified packages.
Historical research documents retain their original context.

## License

MIT for PlyByte-owned code; native dependencies retain their respective
upstream license and copyright notices.
