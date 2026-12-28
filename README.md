<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/plybyte/main/assets/logo.png" width="220" alt="PlyByte logo" />
</p>

<h1 align="center">PlyByte</h1>

<p align="center">
  <strong>Native, transactional chess database engine for Rust.</strong><br />
  Compact binary storage · durable edits · Compact, Balanced, and Extended profiles · chess-aware search.
</p>

<p align="center">
  <a href="https://github.com/forceply/plybyte/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT license"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.89%2B-orange?style=flat-square" alt="Rust 1.89 or newer"></a>
  <a href="https://crates.io/crates/plybyte"><img src="https://img.shields.io/crates/v/plybyte?style=flat-square" alt="PlyByte crates.io version"></a>
</p>

<p align="center">
  <a href="https://forceply.com/libraries">ForcePly libraries</a> · <a href="https://github.com/forceply/plybyte">Source repository</a>
</p>

---

## Native chess storage, built for real applications

PlyByte 0.3.0 introduces the first public native Rust library and CLI distribution. All three profiles share one `.pbyte` format (revision 1); the public 0.3.x contract is the baseline for compatible maintenance releases. Unpublished experimental schemas are not supported. Before 1.0 the physical layout may evolve in a future minor release: incompatible revisions are refused, never silently rewritten. Keep canonical JSONL backups for archival and migration.

### Storage profiles (one `.pbyte` format, identical semantics)

All three public profiles share one authoritative `.pbyte` file format, identical logical records, and exact query, opening, and witness semantics (see [ADR-007](docs/adr-007-final-native-profiles.md)):

| Profile | Role | Standard 1M size | Rich 100K size | Notes |
|---|---|---:|---:|---|
| **`Compact`** | Minimum footprint, transfer, archives, bulk staging | `407.19 MB` (`1.00×`) | `147.54 MB` (`1.00×`) | Exact native replay fallback; no mandatory acceleration tables |
| **`Balanced`** *(default)* | Everyday search and opening exploration | `664.60 MB` (`1.63×`) | `203.71 MB` (`1.38×`) | Routed cold-position fingerprints (conservative candidates verified by exact replay), learned exact hot rows, packed metadata indexes, prepared opening acceleration; optional `--material-bounds` |
| **`Extended`** | Fast dense occurrence and witness streaming | `879.62 MB` (`2.16×`) | `216.31 MB` (`1.47×`) | `Balanced` plus transactionally maintained compact-span complete-occurrence acceleration; exact fallback on every uncovered position |

Only Compact, Balanced and Extended are supported public profiles. Experimental controls belong to research evidence, not the consumer API.

### What PlyByte offers

- **Transactional editing:** official LMDB 1.0.3 (`4 KiB` portable pages), snapshot-scoped MVCC reads, durable insert/replace/delete, idempotent commit receipts, explicit conflict handling, and lock-free distributable compacted `.pbyte` copies.
- **Chess-aware search:** typed metadata, exact positions, fragments, material and pawn conditions, annotation membership, variations, move windows, persistence, exact counts, bounded cursor pagination, and streamed clause-attributed witnesses.
- **Native opening exploration:** continuation statistics, ranked game pages, and snapshot-bound reusable preparation (`PreparedOpeningExplorer`), with optional budget-bounded memoization of successful continuation aggregates.
- **Direct interchange:** strict annotated PGN via PgnVault 0.3.2, canonical logical JSONL, and optional direct ChessBase (`CBH`/`2CBH`) import via published `cbvault 0.9.1` without intermediate PGN.
- **Shared ForcePly foundation:** `chessdb 0.5.0`, `chessdb-exec 0.5.0`, `gigachess 0.6.0`, `Board96` positions, and compact 16-bit `moves2`.

## Measured profile performance and honest trade-offs

Measured on `ubuntu-24.04` over the verified public CC0 1,000,000-game standard corpus (`70,687,702` position occurrences) and 100,000-game richly annotated corpus (`18,874,280` occurrences), with 100% canonical SHA-256 parity across all profiles (see [docs/performance-0.3.md](docs/performance-0.3.md) and [ADR-007](docs/adr-007-final-native-profiles.md) for raw run IDs, artifact hashes, and workload bounds):

| Standard 1M workload (warm median ms) | `Compact` | `Balanced` *(default)* | `Extended` |
|---|---:|---:|---:|
| Exact dense `1.e4` page (`559,527` hits) | `999.75` | `0.07–0.16` | `0.07–0.16` |
| Exact sparse recurring page (`2` hits) | `8,632.60` | `0.28–0.38` | `0.28–0.38` |
| Exact deep singleton page (`1` hit) | `8,664.73` | `0.17–0.26` | `0.17–0.26` |
| Material `3 white queens` (`389` hits) | `10,185.87` | `10,184.30` (`435.01` w/ bounds) | `10,184.30` (`435.01` w/ bounds) |
| Opening `1.e4` combined (ordinary) | `3,078.18` | `531.55` | `531.55` |
| Opening `1.e4` filtered event (prepared) | `2,411.94` | `764.70` | `764.70` |
| Full witnesses `1.e4` (`563,400` wits) | `9,338.84` | `5,084.18` | **`49.80`** |
| 32-position game sweep (`540,840` wits) | `294,612.16` | `5,124.60` | **`54.27`** |
| 16 deep-singleton witnesses (`1` hit) | `148,714.67` | `7.31–7.92` | **`6.82`** |
| 1M durable single-record edit (median / p95) | `0.53 / 1.19` | `1.53 / 2.04` | `2.17 / 3.58` |

**Prepared opening reuse:** on a controlled local 100K-game Balanced database, eight alternating pairs lowered repeated count/statistics/first-page latency for the same e4 selection from 19.41 ms to 2.90 µs with exact full aggregate parity and 1,920 extra retained bytes. First calculation remained approximately 19.46 ms; membership preparation approximately 4.25 ms. The memo is per prepared handle and immutable snapshot, never a persistent database cache. [Method and raw evidence](docs/qualification/prepared-cache-local-100k.md).

**Scope & honest limitations:**
- Warm indexed timings exclude import and initial profile construction (`1M`: `Compact` `12.9 s`, `Balanced` `145.5 s`, `Extended` `304.1 s` ready+verified) and are not universal speed claims across every workload.
- `Extended` accelerates positions occurring `>= 32` times (`30,750` positions at 1M, `100%` of held-out plies 2 and 4). Uncovered deep singletons fall back cleanly to `Balanced` routed candidates + exact replay (about `0.43 ms/query` for the tested batch); indexes trade coverage and build cost for size. See the linked technical report for historical research controls.
- Unindexed fragment and multi-ply persistence scans still replay records (`fragment_pawn_center` `~3.85 s` at 1M).
- On unfiltered `all` counted pages, official SCID C++ (`0.00013 ms` at 100K) remains faster than PlyByte (`0.0011–0.0016 ms`), while `Balanced`/`Extended` are substantially faster on indexed event, root, and `1.e4` pages (`0.0035 / 0.0013 / 0.016 ms` vs SCID `1.089 / 0.188 / 1.866 ms`).

## Architecture

| Layer | Role |
|---|---|
| `plybyte` | Public Rust facade (`NativeDatabase`, `StorageProfile`, `ProfileOptions`, scoped `ReadSnapshot`) |
| `chessdb` / `chessdb-exec` | Shared typed record, capability, query, witness, cancellation, and explorer contracts (`0.5.0`) |
| `gigachess` | Sole chess rules implementation, `Board96`, and `moves2` (`0.6.0`) |
| `plybyte-core` | Storage-independent logical records, strict PGN, and canonical JSONL interchange |
| `plybyte-native` / `plybyte-index` | Binary split `.pbyte` storage, V7 routed/hot/metadata/occurrence acceleration, exact validation |
| `plybyte-heed3` / `plybyte-lmdb-sys` | Single authoritative LMDB 1.0.3 storage engine (`pg_`-isolated, `links = "pg_mdb"`) and atomic transactions |

## Getting started

Download the verified native CLI archive from [GitHub Releases](https://github.com/forceply/plybyte/releases), or build from source with `cargo build --locked --release -p plybyte-cli`:

```sh
plybyte create masters.pbyte
plybyte import masters.pbyte masters.pgn
plybyte profile masters.pbyte
plybyte profile masters.pbyte extended
plybyte prepare-profile-copy masters.pbyte archive.pbyte compact
plybyte export masters.pbyte backup.jsonl
```

For Rust applications, install the public facade:

```sh
cargo add plybyte@0.3.0
```

```toml
[dependencies]
plybyte = "0.3.0"
# Optional direct ChessBase (CBH/2CBH) import:
# plybyte = { version = "0.3.0", features = ["cbvault"] }
```

```rust,ignore
use plybyte::{query::{self as q, QueryPages}, Cancel, NativeDatabase,
    NativeOptions, ProfileOptions};
use std::{io::Cursor, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = NativeDatabase::create(Path::new("example.pbyte"),
        ProfileOptions::BALANCED, NativeOptions::default())?;
    let cancel = Cancel::default();
    let input = b"[Event \"Example\"]\n\n1. e4 e5 *";
    db.import_pgn(Cursor::new(input), 128, &cancel)?;
    db.read(&cancel, |snapshot| {
        let page = QueryPages::page(snapshot, &q::Query::new(q::Expr::True),
            &q::PageRequest::new(25).expect("valid size").with_total(),
            q::Cancellation::default())?;
        assert_eq!(page.exact_total, Some(1));
        Ok(())
    })?;
    db.close();
    Ok(())
}
```

See [crates/plybyte/README.md](crates/plybyte/README.md), [crates/plybyte/tests/portfolio_profiles.rs](crates/plybyte/tests/portfolio_profiles.rs), and [crates/plybyte/tests/canonical_native.rs](crates/plybyte/tests/canonical_native.rs).

## Operational boundaries

- Native calls are synchronous; use a background worker for UI applications. Keep reads scoped to one snapshot, with cancellation and resource budgets.
- Default address-space map limit is 16 GiB (not preallocated file size); size it for your workload. Online map resizing is not supported. Windows requires one owning handle per database path, even for read-only access; keep its directory and ownership sidecar writable. The OS releases ownership on exit. Linux/macOS allow qualified independent-process sharing. Consult `NativeCapabilities` rather than inferring a facility.
- Use verified `compact_copy` or `prepare_profile_copy` to distribute a closed database; do not copy an active mapped file or delete/rename active lock or owner files. Canonical JSONL preserves complete logical records; PGN cannot represent every native record fact. Durability qualification covers tested crash/transaction behavior, not arbitrary filesystem, hardware or power-loss guarantees.

## Packages

| Crate | Responsibility |
| --- | --- |
| `plybyte` | Public Rust facade |
| `plybyte-core` | Logical records, strict PGN, and canonical JSONL interchange |
| `plybyte-native` | LMDB-backed `.pbyte` transactional storage, profiles, and query execution |
| `plybyte-index` | Native position/occurrence codecs and search primitives |
| `plybyte-heed3` | Native LMDB wrapper integration |
| `plybyte-lmdb-sys` | Qualified native LMDB 1.0.3 bindings with `pg_` symbol isolation (`links = "pg_mdb"`, pre-generated; no default `libclang`) |

The CLI (`plybyte-cli`) is distributed separately as six native executables (Linux, macOS, Windows on x64 and ARM64), not a seventh crates.io package. Python and npm bindings are deferred and outside 0.3.0 scope.

## ForcePly ecosystem

- **ChessDB** (`0.5.0`) — Shared typed query, record, and capability contracts (`forceply/chessdb`).
- **GigaChess Rust** (`0.6.0`) — Native chess rules, `Board96`, and `moves2` (`forceply/gigachess-rs`).
- **CBVault** (`0.9.1`) — Read ChessBase databases, opening books, and archives directly (`itshak/cbvault`).
- **ScidVault** (`0.3.0`) — Read SCID v3/v4/v5 and export fresh SI4 databases (`forceply/scidvault`).
- **PgnVault** (`0.3.2`) — Shared bounded PGN scanning, full annotated game parsing, legal replay and canonical emission. PlyByte uses it for all PGN import/export via its storage-independent adapter; no separate PGN lexer, parser or writer.

See [ADR-007](docs/adr-007-final-native-profiles.md), [performance evidence](docs/performance-0.3.md), [CHANGELOG.md](CHANGELOG.md), and [release/README.md](release/README.md).

## License

MIT for PlyByte-owned code; native dependencies retain their respective upstream license and copyright notices.
