<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/plybyte/main/assets/logo.png" width="220" alt="PlyByte logo" />
</p>

<h1 align="center">PlyByte</h1>

<p align="center">
  <strong>Native, transactional chess database engine for Rust.</strong><br />
  Compact binary storage · durable edits · configurable indexes · chess-aware search. Experimental; not yet published.
</p>

<p align="center">
  <a href="https://github.com/forceply/plybyte/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT license"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.88%2B-orange?style=flat-square" alt="Rust 1.88 or newer"></a>
  <img src="https://img.shields.io/badge/status-experimental-orange?style=flat-square" alt="Experimental; unreleased">
</p>

<p align="center">
  <a href="https://forceply.com/libraries">ForcePly libraries</a> · <a href="https://github.com/forceply/plybyte">Source repository</a>
</p>

---

## Experimental 0.3.0 candidate

The first public Rust and native CLI release is not yet published; registry qualification is ongoing. The engine is implemented; [full release preparation source](https://github.com/forceply/plybyte/tree/144ceb4d46cb33a58144737b9460dc2b31a4d612) is available. No crates.io availability or stable physical format is claimed until publication. Pre-1.0 API and storage formats can change. Keep canonical JSONL backups.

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

### Current cross-engine results

The latest direct comparison suites use the released CBVault and ScidVault libraries, official SCID C++, Brett and RuruChess. They confirm expected result counts and ordered fixture IDs, but expose a substantial gap in the current canonical indexed-query path. On identical 100K synthetic PGN games:

| Counted page | PlyByte Reference | Official SCID C++ | ScidVault |
|---|---:|---:|---:|
| All games | 14.51 ms | 0.000121 ms | 1.97 ms |
| Event | 20.34 ms | 0.608 ms | 0.669 ms |
| Root position | 41.20 ms | 0.084 ms | 35.52 ms |
| After e4 | 75.05 ms | 0.293 ms | 37.18 ms |

These warm queries exclude import/index construction. SCID uses its native filter/search fast paths; the corpus consists of short standard-start games. In a separate 100K job, RuruChess's indexed e4 lookup measured 0.047 ms versus 70.82 ms for PlyByte Reference. Historical selective structural-search wins above are not proof of current competitive leadership. Native correctness and six-platform packaging passed; publication remains pending targeted canonical index-path performance remediation. En Croissant/Aix and realistic-corpus jobs failed during preparation, not query measurement.

[Performance evidence and comparison boundaries](https://github.com/forceply/plybyte/blob/144ceb4d46cb33a58144737b9460dc2b31a4d612/docs/performance-0.3.md) · [Native qualification](https://github.com/forceply/plybyte/actions/runs/49180608018)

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
See the [native facade documentation](https://github.com/forceply/plybyte/blob/144ceb4d46cb33a58144737b9460dc2b31a4d612/crates/plybyte/README.md) and
[canonical session tests](https://github.com/forceply/plybyte/blob/144ceb4d46cb33a58144737b9460dc2b31a4d612/crates/plybyte/tests/canonical_native.rs) for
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

## ForcePly ecosystem

PlyByte is an experimental writable native database engine, not a released library.

- [ChessDB](https://github.com/forceply/chessdb) — Shared typed query, record and capability contracts.
- [GigaChess Rust](https://github.com/forceply/gigachess-rs) — Native chess rules, Board96 and moves2.
- [CBVault](https://github.com/itshak/cbvault) — Read ChessBase databases, opening books and archives directly.
- [ScidVault](https://github.com/forceply/scidvault) — Read SCID v3/v4/v5 and export fresh SI4 databases.
- [PgnVault](https://github.com/forceply/pgnvault) — Parse, validate, stream and edit PGN; optional native ChessDB driver.

Choose only the libraries you need. Each is independently distributed; check the compatibility matrix before combining different published Rust versions.

[Explore ForcePly](https://forceply.com/libraries) · [Architecture and compatibility](https://forceply.com/developers#compatibility)

See [integration evidence](https://github.com/forceply/plybyte/blob/144ceb4d46cb33a58144737b9460dc2b31a4d612/docs/canonical-native-v03-integration.md),
[release preparation](https://github.com/forceply/plybyte/blob/144ceb4d46cb33a58144737b9460dc2b31a4d612/release/README.md), and the
[ForcePly ecosystem](https://forceply.com/libraries).
The supported distribution targets are Linux, macOS and Windows on x64
and ARM64; final release receipts establish the exact qualified packages.
Historical research documents retain their original context.

## License

MIT for PlyByte-owned code; native dependencies retain their respective
upstream license and copyright notices.
