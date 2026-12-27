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

## Pre-1.0 0.3.0 release candidate

PlyByte 0.3.0 is a pre-1.0 native Rust library and CLI release candidate (not yet published to crates.io until separate owner authorization). Pre-1.0 APIs and on-disk `.pb` layouts carry no physical-format freeze promise; keep canonical JSONL backups (`plybyte export db.pb backup.jsonl`).

### Storage profiles (one `.pb` format, identical semantics)

All three public profiles share a single authoritative `.pb` LMDB 1.0.3 environment, identical logical records, and exact query/witness semantics (see [ADR-007](docs/adr-007-final-native-profiles.md)):

| Profile | Role | Standard 1M size | Rich 100K size | Notes |
|---|---|---:|---:|---|
| **`Compact`** | Minimum footprint, transfer, archives, bulk staging | `407.19 MB` (`1.00×`) | `147.54 MB` (`1.00×`) | Exact native replay fallback; no mandatory index tables |
| **`Adaptive`** *(default)* | Balanced everyday search & opening exploration | `672.20 MB` (`1.65×`) | `203.88 MB` (`1.38×`) | V7 routed cold fingerprints (conservative candidates verified by exact replay), learned hot rows, packed metadata shards; optional `--material-bounds` (`+34.68 MB` at 1M) |
| **`ExtendedAdaptive`** | Fast dense occurrence & witness streaming | `859.59 MB` (`2.11×`) | `215.46 MB` (`1.46×`) | Adaptive + transactional compact-span occurrence layer (`density32`, `span 16,384`); exact fallback on every uncovered position |

Legacy `Full` / `Reference` (`4.90 GB` / `22.7 min` build at 1M) is retained strictly as a benchmark control under the non-default `research` feature, not a public profile.

### What PlyByte offers

- **Transactional editing:** official LMDB 1.0.3 (`4 KiB` portable pages), snapshot-scoped MVCC reads, durable insert/replace/delete, idempotent commit receipts, explicit conflict handling, and verified compacted copies.
- **Chess-aware search:** typed metadata, exact positions, fragments, material and pawn conditions, annotation membership, variations, move windows, persistence, exact counts, bounded cursor pagination, and streamed clause-attributed witnesses.
- **Native opening exploration:** continuation statistics, ranked game pages, and snapshot-bound reusable preparation (`PreparedOpeningExplorer`).
- **Direct interchange:** strict annotated PGN, canonical logical JSONL, and optional direct ChessBase (`CBH`/`2CBH`) import via published `cbvault 0.9.1` without intermediate PGN.
- **Shared ForcePly foundation:** `chessdb 0.5.0`, `chessdb-exec 0.5.0`, `gigachess 0.6.0`, `Board96` positions, and compact 16-bit `moves2`.

## Measured profile performance and trade-offs

Measured on the same `ubuntu-24.04` runner over the verified public CC0 1,000,000-game standard corpus (`70,687,702` position occurrences) and 100,000-game richly annotated corpus (`18,874,280` occurrences), with 100% canonical SHA-256 identity parity across all profiles (CI run `52029302884`, artifacts `17944183146` and `17947083943`):

| Standard 1M workload (median ms) | `Compact` | `Adaptive` | `ExtendedAdaptive` | `Legacy Full` *(control)* |
|---|---:|---:|---:|---:|
| Exact dense `1.e4` page (`559,527` hits) | `999.75` | `0.07–0.16` | `0.07–0.16` | `0.034` |
| Exact sparse recurring page (`2` hits) | `8,632.60` | `0.28–0.38` | `0.28–0.38` | `8,637.41` |
| Exact deep singleton page (`1` hit) | `8,664.73` | `0.17–0.26` | `0.17–0.26` | `8,635.31` |
| Material `3 white queens` (`389` hits) | `10,185.87` | `10,184.30` (`435.01` w/ bounds) | `10,184.30` (`435.01` w/ bounds) | `1,249.52` |
| Opening `1.e4` combined (ordinary) | `3,078.18` | `531.55` | `531.55` | `577.81` |
| Opening `1.e4` filtered event (prepared) | `2,411.94` | `764.70` | `764.70` | `1,247.06` |
| Full witnesses `1.e4` (`563,400` wits) | `9,338.84` | `5,084.18` | **`49.80`** | `109.88` |
| 32-position game sweep (`540,840` wits) | `294,612.16` | `5,124.60` | **`54.27`** | `110.64` |
| 16 rare-recurring witnesses (`2–3` hits) | `148,727.11` | `5.24–5.84` | **`4.21`** | `0.084` |
| 16 deep-singleton witnesses (`1` hit) | `148,714.67` | `7.31–7.92` | **`6.82`** | `0.278` |

**Honest limitations:**
- `ExtendedAdaptive` covers positions occurring >= 32 times (`30/72` held-out depth probes at 1M, `100%` at plies 2 and 4). Uncovered deep singletons fall back to Adaptive routed candidates + exact replay (`~0.43 ms/query` vs `~0.017 ms/query` on `Legacy Full`), trading that margin to save `~4.04 GB` of storage and `~22 minutes` of build time at 1M.
- Fragment and multi-ply persistence queries without selective metadata/exact filters still scan and replay records (`fragment_pawn_center` ~`3.85 s` at 1M).
- Official SCID C++ remains faster on dedicated read-only mainline opening/count fast paths; see [ADR-007](docs/adr-007-final-native-profiles.md) and [performance evidence](docs/performance-0.3.md) for cross-driver comparisons and comparability caveats.

## Architecture

| Layer | Role |
|---|---|
| `plybyte` | Public Rust facade (`NativeDatabase`, `StorageProfile`, `ProfileOptions`, scoped `ReadSnapshot`) |
| `chessdb` / `chessdb-exec` | Shared typed record, capability, query, witness, cancellation, and explorer contracts (`0.5.0`) |
| `gigachess` | Sole chess rules implementation, `Board96`, and `moves2` (`0.6.0`) |
| `plybyte-core` | Storage-independent logical records, strict PGN, and canonical JSONL interchange |
| `plybyte-native` / `plybyte-index` | Binary split storage, V7 routed/hot/metadata/occurrence acceleration, exact validation |
| `plybyte-heed3` / `plybyte-lmdb-sys` | Single authoritative LMDB 1.0.3 storage engine and atomic transactions |

No separate SQL storage or mandatory second database engine. Persistent acceleration and preparation are choices, not prerequisites for opening a compact database. Source-local identity, read snapshots and transaction generations are explicit.

## Getting started

Once 0.3.0 is published, download the verified native CLI ZIP for your platform from GitHub Releases, or build from source with `cargo build --locked --release -p plybyte-cli`:

```sh
plybyte --help
plybyte create games.pb adaptive
plybyte import games.pb games.pgn
plybyte search games.pb --player Alpha --limit 25 --count
plybyte fragment games.pb Pe4 1 40 25
plybyte opening games.pb
plybyte profile games.pb extended
plybyte export games.pb backup.jsonl
```

For Rust applications:

```toml
[dependencies]
plybyte = "0.3.0"
# Optional direct ChessBase (CBH/2CBH) import:
# plybyte = { version = "0.3.0", features = ["cbvault"] }
```

```rust,ignore
use plybyte::{NativeDatabase, NativeOptions, ProfileOptions};

let db = NativeDatabase::create_profile(
    std::path::Path::new("games.pb"),
    ProfileOptions::ADAPTIVE,
    NativeOptions::default(),
)?;
```

See [crates/plybyte/README.md](crates/plybyte/README.md), [crates/plybyte/tests/portfolio_profiles.rs](crates/plybyte/tests/portfolio_profiles.rs), and [crates/plybyte/tests/canonical_native.rs](crates/plybyte/tests/canonical_native.rs) for complete examples.

## Packages

| Crate | Responsibility |
| --- | --- |
| `plybyte` | Public Rust facade |
| `plybyte-core` | Logical records, strict PGN, and canonical JSONL interchange |
| `plybyte-native` | LMDB-backed transactional storage, profiles, and query execution |
| `plybyte-index` | Native position/occurrence codecs and search primitives |
| `plybyte-heed3` | Native LMDB wrapper integration |
| `plybyte-lmdb-sys` | Qualified native LMDB 1.0.3 bindings (pre-generated; no default `libclang`) |

The CLI (`plybyte-cli`) is distributed separately as six native executables (Linux, macOS, Windows on x64 and ARM64), not a seventh registry crate. The last five crates are implementation components; ordinary applications should depend on the public facade. The non-default `research` feature exposes qualification controls, not a supported consumer query API. Python and npm bindings are not part of 0.3.0.

## ForcePly ecosystem

PlyByte 0.3.0 is a pre-1.0 native release candidate (not yet published to crates.io).

- **ChessDB** (`0.5.0`) — Shared typed query, record, and capability contracts (`forceply/chessdb`).
- **GigaChess Rust** (`0.6.0`) — Native chess rules, `Board96`, and `moves2` (`forceply/gigachess-rs`).
- **CBVault** (`0.9.1`) — Read ChessBase databases, opening books, and archives directly (`itshak/cbvault`).
- **ScidVault** (`0.3.0`) — Read SCID v3/v4/v5 and export fresh SI4 databases (`forceply/scidvault`).
- **PgnVault** (`0.2.0`) — Parse, validate, stream, and edit PGN (`forceply/pgnvault`).

Choose only the libraries you need. Each is independently distributed; check the ForcePly compatibility matrix before combining published Rust versions. See [ADR-007 Final Profiles](docs/adr-007-final-native-profiles.md) and [release/README.md](release/README.md).

## License

MIT for PlyByte-owned code; native dependencies retain their respective upstream license and copyright notices.
