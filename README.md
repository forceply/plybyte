# PlyByte

**Native chess database engine for Rust — a ForcePly project.**

PlyByte provides transactional game editing and optimized reference-database
search through one typed API. It uses official LMDB 1.0.3, Heed3 and compact
native chess representations from GigaChess. Search contracts are shared with
CBVault through ChessDB; the default public facade does not require a database
adapter or a separate query language.

> **Developer preview 0.3:** The API and physical database format are
> experimental. Keep canonical JSONL backups of important data. Before 1.0,
> breaking changes may be made without compatibility layers.

## Features

- Durable transactions and snapshot-scoped reads; compact, personal and
  reference index configurations.
- Typed metadata, exact-position, fragment, Material, annotation and
  variation-aware search with explicit backend capabilities.
- Inclusive move windows, persistence, cancellation, count-optional pagination
  and separately collected occurrence witnesses.
- Annotated PGN and canonical JSONL import/export; optional native ChessBase
  CBH and 2CBH import through CBVault.
- Opening continuation statistics, index maintenance, verification and
  compacted copies.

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
See the [native facade documentation](crates/plybyte/README.md) and
[canonical session tests](crates/plybyte/tests/canonical_native.rs) for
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
- [ChessDB](https://github.com/itshak/chessdb): shared native query contracts.
- [CBVault](https://github.com/itshak/cbvault): native ChessBase access.

See [integration evidence](docs/canonical-native-v03-integration.md),
[release preparation](release/README.md), and the
[ForcePly repository](https://github.com/forceply/plybyte).
The supported distribution targets are Linux, macOS and Windows on x64
and ARM64; final release receipts establish the exact qualified packages.
Historical research documents retain their original context.

## License

MIT for PlyByte-owned code; native dependencies retain their respective
upstream license and copyright notices.
