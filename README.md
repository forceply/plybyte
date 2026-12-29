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

PlyByte 0.4.0 separates native storage from source-specific drivers while retaining storage format revision 1. All three profiles share one `.pbyte` format (revision 1); the 0.4.x library contract removes the old format-specific feature; existing supported revision-1 files remain readable. Unpublished experimental schemas are not supported. Before 1.0 the physical layout may evolve in a future minor release: incompatible revisions are refused, never silently rewritten. Keep canonical JSONL backups for archival and migration.

### Storage profiles (one `.pbyte` format, identical semantics)

All three public profiles share one authoritative `.pbyte` file format, identical logical records, and exact query, opening, and witness semantics (see [ADR-007](docs/adr-007-final-native-profiles.md)):

| Profile | Role | Standard 1M size | Rich 100K size | Notes |
|---|---|---:|---:|---|
| **`Compact`** | Minimum footprint, transfer, archives, bulk staging | `407.19 MB` (`1.00×`) | `147.54 MB` (`1.00×`) | Exact native replay fallback; no mandatory acceleration tables |
| **`Balanced`** *(default)* | Everyday search and opening exploration | `666.48 MB` (`1.64×`) | `203.84 MB` (`1.38×`) | Routed cold-position fingerprints (conservative candidates verified by exact replay), learned exact hot rows, packed metadata indexes, prepared opening acceleration; optional `--material-bounds` |
| **`Extended`** | Fast dense occurrence and witness streaming | `890.15 MB` (`2.19×`) | `216.57 MB` (`1.47×`) | `Balanced` plus transactionally maintained compact-span complete-occurrence acceleration; exact fallback on every uncovered position |

Only Compact, Balanced and Extended are supported public profiles. Experimental controls belong to research evidence, not the consumer API.

### What PlyByte offers

- **Transactional editing:** official LMDB 1.0.3 (`4 KiB` portable pages), snapshot-scoped MVCC reads, durable insert/replace/delete, idempotent commit receipts, explicit conflict handling, and lock-free distributable compacted `.pbyte` copies.
- **Chess-aware search:** typed metadata, exact positions, fragments, material and pawn conditions, annotation membership, variations, move windows, persistence, exact counts, bounded cursor pagination, and streamed clause-attributed witnesses.
- **Native opening exploration:** continuation statistics, ranked game pages, and snapshot-bound reusable preparation (`PreparedOpeningExplorer`), with optional budget-bounded memoization of successful continuation aggregates.
- **Direct interchange:** strict annotated PGN via PgnVault 0.4.1, canonical logical JSONL, and binary source conversion through shared typed ChessDB records. CBVault is an independent source driver, not a PlyByte dependency.
- **Shared ForcePly foundation:** ChessDB 0.5.0, ChessDB-exec 0.5.0, GigaChess 0.6.1, Board96 positions and compact 16-bit moves2.

## Performance, measured on real chess workloads

Designed for interactive chess search, analysis and durable editing rather than only sequential PGN reading. The qualified 0.3.0 runtime ([full methodology and results](docs/qualification/030-final-runtime.md)) provides three storage/performance choices. The following are warm counted-page or complete witness medians on the same 1M-game Linux runner; all profiles returned identical results.

| 1M-game workload (ms) | Compact | Balanced | Extended |
|---|---:|---:|---:|
| Exact `1.e4` page (559,527 hits) | 748.308 | 0.080 | 0.062 |
| Exact deep singleton | 6,797.154 | 0.343 | 0.323 |
| Opening `1.e4`, ordinary | 7,224.413 | 986.499 | 990.860 |
| Complete e4 witnesses | 7,143.353 | 4,038.639 | **63.313** |
| 32-position witness sweep | Not run | 5,270.083 | **89.093** |
| Durable single-record edit (median) | 0.522 | 1.531 | 1.938 |

### Against other chess database engines

Same-corpus **1M native comparison** using published CBVault 0.10.0 for CBH/2CBH and PlyByte 0.4.0. Balanced had lower median latency in **12 of 15 query workloads against each source format**, on all three tested sizes (25K, 100K, 1M). Starting Board96, all mainline moves, query totals, first 25 ordered IDs and opening continuation counts matched exactly. Warm medians in milliseconds unless indicated; [full raw results and scope](https://github.com/forceply/plybyte/tree/1915c6d3abf4a2452f0c1fb43c7980deea3ab9c0/research/published-driver-lab/evidence/current-native-and-scid/52614099992).

| Workload | CBH | 2CBH | PlyByte Balanced |
|---|---:|---:|---:|
| Counted first 25 IDs | 15.218 | 20.275 | **0.002** |
| Counted `1.e4` position page | 213.032 | 285.374 | **0.043** |
| White Elo ≥2500 | 10.940 | 13.784 | **0.079** |
| Elo + e4 | 32.218 | 42.282 | **3.203** |
| Ordinary opening after e4 | 6,583.784 | 6,072.301 | **1,205.245** |
| Prepared e4 repeat | 20.099 | 42.933 | **0.0027** |
| Full owned mainline decode + digest (s) | 11.137 | 13.054 | **4.132** |
| Canonical PGN write + flush (s) | 18.983 | 21.233 | **11.682** |

Canonical PGN export from all five engines was byte-identical for each tested corpus, including the 1M file of 614,493,134 bytes; this establishes exact common typed Game projection, not every proprietary supplementary attribute. The prepared e4 repeat uses the same snapshot and selection. Balanced preparation plus first aggregate took 41.2 + 463.7 ms versus CBH 2,199.1 + 20.2 ms. The up-front direct native conversion and profile build for Balanced cost 31.864 + 64.766 seconds. Unindexed name-contains queries and count-free first pages remained faster in CBVault; see the full evidence.

The independent 100K portable comparisons also cover the official SCID engine, ScidVault, En Croissant's Aix backend, RuruChess and Brett. Balanced's warm `e4` page took 0.024 ms vs SCID 1.716 ms; on a separate identical-input Aix comparison, 0.014 ms vs 15.683 ms. Official SCID and Brett were faster at retrieving an unfiltered counted page; Brett also won the cached event lookup. Portable tests check the exact count and ordered first 25 ordinals, not all annotation facts. See the [complete tables](docs/qualification/030-final-runtime.md) for every arm and benchmark boundary.

### PGN without duplicate parsers

In the 0.3.0 qualification, PgnVault 0.3.2 replaced PlyByte's private PGN pipeline. On a public 1,000,056-game stream, bounded full-record reads were **3.50×** faster and timed emission **2.68–2.81×** faster than the previous implementation on Linux x64/ARM64. The 100K richly annotated synthetic workload improved 2.19–2.27× for reads and 2.06–2.10× for emission. Full typed semantic digests matched; formatting bytes and memory usage differ. These are interchange timings, not database construction benchmarks.

### Trade-offs to choose deliberately

- A 1M-game compacted database measured 407 MB / 666 MB / 890 MB across Compact, Balanced and Extended. Building and verifying the profiles took 11.8 / 116.0 / 247.7 seconds; Extended uses substantially more build memory. The separate native 1M comparison recorded process peak RSS of about 1.24 GiB for Compact/Balanced and 5.31 GiB for Extended (including build/open/decode), not steady-state RSS.
- Compact avoids mandatory acceleration indexes and may be slower than other engines for unindexed searches. The default Balanced is the best general-purpose choice. Extended accelerates recurring positions (30,750 covered in the 1M fixture) but falls back to exact replay for uncovered positions.
- Unindexed material and fragments can still require full scans; a material-count query took about 8 seconds at 1M without optional material bounds. The first calculation of dense opening statistics is not free.
- CBH/2CBH import reports unsupported proprietary annotations explicitly. Full starting positions and mainlines are verified, not universal proprietary annotation equivalence. No claim of superior performance on every workload or of GUI/VM responsiveness.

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

**Download [PlyByte CLI 0.4.0](https://github.com/forceply/plybyte/releases/tag/cli-v0.4.0)** for Linux, macOS or Windows (x64/ARM64). All six archives are separately qualified, with checksum files provided. Extract the executable and run `plybyte --version`. The CLI supports direct CBH/2CBH typed conversion through CBVault 0.10.0 by default; the Rust library itself has no CBVault dependency. To build independently from source: `cargo build --locked --release --manifest-path crates/plybyte-cli/Cargo.toml`.

```sh
plybyte create masters.pbyte
plybyte import masters.pbyte masters.pgn
# Or directly import a ChessBase database:
plybyte import masters.pbyte masters.2cbh
plybyte profile masters.pbyte
plybyte profile masters.pbyte extended
plybyte prepare-profile-copy masters.pbyte archive.pbyte compact
plybyte export masters.pbyte backup.jsonl
```

For Rust applications, install the public facade:

```sh
cargo add plybyte@0.4.0
```

```toml
[dependencies]
plybyte = "0.4.0"
# Import other binary formats through independent ChessDB typed source drivers.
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

The [standalone 0.4.0 CLI](https://github.com/forceply/plybyte/releases/tag/cli-v0.4.0) is distributed separately as six native executable archives (Linux, macOS, Windows on x64 and ARM64), not a seventh crates.io package. The original 0.4.0 library release is independently qualified and unchanged. Python/npm bindings remain deferred.

## ForcePly ecosystem

- **ChessDB** (`0.5.0`) — Shared typed query, record, and capability contracts ([forceply/chessdb](https://github.com/forceply/chessdb)).
- **GigaChess Rust** (`0.6.1`) — Native chess rules, `Board96`, and `moves2` ([forceply/gigachess-rs](https://github.com/forceply/gigachess-rs)).
- **CBVault** (`0.10.0`) — Read ChessBase databases, opening books, and archives directly ([forceply/cbvault](https://github.com/forceply/cbvault)).
- **ScidVault** (`0.3.1`) — Read SCID v3/v4/v5 and export fresh SI4 databases ([forceply/scidvault](https://github.com/forceply/scidvault)).
- **[PgnVault](https://github.com/forceply/pgnvault)** (`0.4.1`) — Shared bounded PGN scanning, full annotated game parsing, legal replay and canonical emission. PlyByte uses it for all PGN import/export via its storage-independent adapter; no separate PGN lexer, parser or writer.

See [ADR-007](docs/adr-007-final-native-profiles.md), [performance evidence](docs/performance-0.3.md), [CHANGELOG.md](CHANGELOG.md), and [release/README.md](release/README.md).

## License

MIT for PlyByte-owned code; native dependencies retain their respective upstream license and copyright notices.
