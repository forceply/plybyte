# ADR-007: Final Clean-Slate `.pbyte` Format and Storage Profiles for PlyByte 0.3.0

Date: 2026-12-27
Status: Accepted for PlyByte 0.3.0 clean-slate release qualification (physical format NOT frozen before 1.0)
Authoritative OpenSpec: `openspec/changes/qualify-plybyte-030-portfolio-release`

## Context

PlyByte exposes a single authoritative LMDB 1.0.3 database environment and one logical record/query contract (`ChessDB 0.5.0`, `GigaChess 0.6.0`, `Board96`, `moves2`). Earlier development prototypes exposed `Personal` and `Reference` (`Legacy Full`), where `Reference` consumed **4.90 GB** and took **22.7 minutes** to build at 1,000,000 games due to indexing ~54.3 million singleton positions, and accumulated experimental `P0LAB05`–`P0LAB09` schema branches and interim profile names (`Adaptive`, `ExtendedAdaptive`).

Before the first public 0.3.0 release, the owner approved the three-profile architecture and directed a clean-slate public format and API with no backward compatibility to unpublished experimental schemas or legacy naming.

## Decision

### 1. Canonical Public Naming and `.pbyte` Extension

- **Database file extension:** `.pbyte` everywhere (`plybyte::DATABASE_EXTENSION = "pbyte"`). No `.pb` or `.plybyte` alias is accepted; `NativeDatabase::create`, `open`, `open_read_only`, `compact_copy`, and `prepare_profile_copy` validate the `.pbyte` extension explicitly and return `Error::Invalid` otherwise.
- **Public profiles (`StorageProfile` / `ProfileOptions`):**
  1. **`StorageProfile::Compact` (`ProfileOptions::COMPACT`)** — Minimal authoritative logical storage (`headers`, `moves`, `annotations`, `variation-moves`, `entity-names`, `record-facts`). Exact native replay fallback on every query; no mandatory acceleration tables. Intended for transfer, archives, copying, and bulk staging.
  2. **`StorageProfile::Balanced` (`ProfileOptions::BALANCED`, default)** — Production V7 acceleration (`pbyte-balanced-v1-*`, `pbyte-meta-v1-*`):
     - Routed 22-bit cold-position fingerprints (`pbyte-balanced-v1/f/` base buckets + bounded 64-edit transactional overlays `pbyte-balanced-v1/d/`). Fingerprints are conservative candidates only and **never** prove membership; every candidate is verified by exact replay.
     - Learned exact hot-position bitmaps (`pbyte-balanced-v1/h/`, up to 512 recurring positions) and exact first-mainline continuation rows (`pbyte-balanced-v1/r/`, up to 16 hot positions) accelerating both ordinary and prepared opening exploration.
     - Packed sharded canonical metadata postings (`pbyte-meta-v1/`) and borrowed exact-text shard gating (`ExactTextGate`).
     - Optional `ProfileOptions::with_material_bounds(true)` (`pbyte-matbounds-v1/`, 32 B/record) for selective material-predicate pruning (off by default).
  3. **`StorageProfile::Extended` (`ProfileOptions::EXTENDED`)** — Everything in `Balanced` plus a transactionally maintained compact-span complete-occurrence accelerator (`pbyte-occ-v1-state`, `pbyte-occ-v1/k/`, `pbyte-occ-v1/o/`) using policy **`threshold = 32`, `span = 16,384`, `max_selected = 131,072`**.
     - Every key present in `pbyte-occ-v1/k/` stores complete, sorted, verified `Hit` rows across all games and all variations, maintained atomically in the same LMDB write transaction as logical records.
     - Every uncovered position (and any generation-mismatched seal) automatically falls back to `Balanced` routed candidates and exact canonical replay.
- **Simple management API & CLI:** `NativeDatabase::create`, `open`, `open_read_only`, `profile`, `set_profile`, `rebuild_profile`, `prepare_profile_copy`, `compact_copy`; CLI accepts strictly `compact`, `balanced` (default), and `extended` (`create`, `profile`, `rebuild-profile`, `prepare-profile-copy`, `compact`, `verify`, `import`, `export`, `stats`).
- **Legacy `Full` / `Reference` is NOT a public profile.** Legacy `IndexOptions`, `create_research_indexed`, `set_indexes`, `rebuild_indexes`, and `prepare_indexed_copy` are strictly `#[doc(hidden)]` behind the non-default `research` feature as historical benchmark controls only.

### 2. Clean-Slate Format Identity (`PBYTE030`) and Zero Legacy Compatibility

- **Schema header:** `PBYTE030\0checksum-off-4k-v1` (`FORMAT_REVISION = 1`, `INDEX_VERSION = 1`).
- **Mandatory persisted descriptor (`pbyte-profile-v1`, 17 bytes):** `[descriptor_version: u8 = 1][format_revision: u32 LE = 1][profile_code: u8 (0|1|2)][flags: u8][index_version: u16 LE = 1][generation: u64 LE]`.
- **Fail-closed validation on open:** Any non-`PBYTE030` schema (including unpublished `P0LAB05`–`P0LAB09`), missing `pbyte-profile-v1` descriptor, or unknown/unsupported descriptor version, format revision, profile code, flags, index version, or occurrence version fails explicitly with `Error::Unsupported`. No silent upgrade or legacy decoder fallback exists.
- **Research isolation:** Historical `research-*` seals are strictly isolated and are **never** admitted as production profiles.
- **Compacted copy distribution:** `compact_copy` produces an exclusive, verified `.pbyte` file that reopens cleanly in another directory without copying any live lock file.
- **Pre-1.0 format policy:** Maintain API and format revision 1 compatibility within 0.3.x patch releases. Schema magic PBYTE030 identifies format revision 1, not the Rust package version of a future patch. Before 1.0 a later minor release may introduce explicit new format/index revisions; unsupported formats must fail closed, with documented migration or canonical logical export/reimport. Keep canonical JSONL backups (`plybyte export masters.pbyte backup.jsonl`) for long-term archival and cross-version migration.

## Decisive Profile-Selection Evidence (`CI 52029302884`, commit `898f3e97`, Pre-Rename Equivalent Engines)

All arms ran on the same `ubuntu-24.04` runner over the verified public CC0 1M standard (`artifact 17947083943`, `matrix.json` SHA-256 `b01f3cb7f124018e1b056ba9e0faf3284f9da2a0243fe1de07f1cfd2d8de79fc`) and 100K rich (`artifact 17944183146`, SHA-256 `9d4c5cff10ec2fde967c2dcedc8ab66aed5c27a9401bca5ac06e6b3bcebcd0a3`) corpora with 100% canonical SHA-256 parity:

| Profile | Rich 100K Size (MB) | Rich 100K Cov/72 | Std 1M Size (MB) | Std 1M vs Compact | Std 1M Cov/72 | 1M `witness_dense_e4_all` | 1M `witness_game_sweep_32` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `Compact` | `147.54` | — | `407.19` | `1.000×` | — | `9,338.84 ms` | `294,612.16 ms` |
| `Balanced` *(default)* | `203.88` | — | `672.20` | `1.651×` | — | `5,084.18 ms` | `5,124.60 ms` |
| `Balanced + Material Bounds` | `207.35` | — | `706.88` | `1.736×` | — | — | — |
| `Extended density64 (16k)` | `213.06` | `23/72` | `807.21` | `1.982×` | `27/72` | `50.16 ms` | `54.16 ms` |
| **`Extended` (`density32`, `16k`)** *(selected)* | **`215.46`** | **`27/72`** | **`859.59`** | **`2.111×`** | **`30/72`** (`12/12` @2 & @4) | **`49.80 ms`** | **`54.27 ms`** |
| `Extended recurring >=2 (4k)` *(rejected)* | `388.79` | `38/72` | `1,441.99` | `3.541×` | `37/72` | `52.73 ms` | `54.55 ms` |
| `Legacy Full` *(research control)* | `1,102.92` | `72/72` | `4,900.02` | `12.034×` | `72/72` | `109.88 ms` | `110.64 ms` |

### Why `density32 (span 16,384)` Was Selected for `Extended`

1. **102× speedup over `Balanced` on dense witness streaming** (`49.80 ms` vs `5,084.18 ms`, and `2.2×` faster than `Legacy Full`'s `109.88 ms`) and **94× speedup on 32-position game sweeps** (`54.27 ms` vs `5,124.60 ms`), at `+27.9%` over `Balanced` (`2.111×` `Compact`) and `+37.58 s` incremental build.
2. **100% (12/12) held-out coverage at plies 2 and 4** vs `density64`'s 11/12, for only `+52.38 MB` at 1M (`+2.40 MB` at 100K rich).
3. **`recurring >=2` rejected:** adds `+769.79 MB` over `Balanced` (`1.44 GB`, 49× more tracked keys) for zero speedup on dense/sweep workloads while `density32`'s `Balanced` fallback already completes rare 16-query batches in `4.2–5.5 ms` (`0.26–0.34 ms/query`).
4. **Honest trade-off vs `Legacy Full`:** Uncovered deep singletons use `Balanced` routed candidates + exact replay (`6.82 ms` for 16 queries = `0.43 ms/query` at 1M vs `Legacy Full`'s `0.28 ms`), saving `~4.04 GB` and `~22 minutes` of build time at 1M.

## Ecosystem Note: Bounded Deferral of Shared `pgnvault-core = 0.2.0`

Paired evaluation of `pgnvault-core = 0.2.0` vs `plybyte-core::pgn` over 5,000 annotated/variational games (`1.48 MB`, `96,000` mainline plies, 30 rotated paired blocks) measured `4.6×` read and `5.5×` write throughput potential, but surfaced four contract gaps against PlyByte's strict PGN contract:
1. `pgnvault-core 0.2.0` caps NAGs at `u8` (`$300` rejected), whereas `plybyte-core` preserves `u16` NAGs.
2. `pgnvault-core::san` rejects null moves (`--`) on read, whereas `plybyte-core` accepts `Move::NULL`.
3. `pgnvault-core` `ParseMode::Strict` accepts mismatched/duplicate move indicators (`2. e4 *`, `1... e4 *`, `1. 1. e4 *`), whereas `plybyte-core` enforces branch-local move-indicator validation and uses indicators to attach `{before}` comments.
4. `pgnvault-core::stream_visit::visit_pgn_reader` omits move-number callbacks needed for streaming `BufRead` parity.

Therefore, `plybyte-core::pgn` is retained unchanged for 0.3.0, and shared `pgnvault-core` integration is explicitly deferred pending those upstream primitives.

## 3. Native LMDB Symbol Isolation (`pg_`) and Clean Public API Boundary

- **Deterministic build-time namespacing:** `vendor/lmdb-master3-sys/pg_mdb_namespace.h` maps all 93 audited non-static LMDB 1.0.3 symbols (public API, `midl`, `module`, `MDB_DEBUG`, and Windows `mdb_tls_cbp`) to `pg_mdb_*`, while upstream files under `lmdb/libraries/liblmdb/` remain byte-unchanged. `build.rs` writes `OUT_DIR/pg_mdb.c` (rewriting both MSVC `/INCLUDE:` TLS pragmas with exact assertions), `OUT_DIR/pg_midl.c`, and `OUT_DIR/pg_module.c`, compiling archive `pg_mdb` with Cargo `links = "pg_mdb"` and `symbol_prefix = "pg_"`.
- **Rust FFI & callers:** All 69 checked-in declarations in `src/bindings.rs` carry `#[link_name = "pg_mdb_*"]`; `plybyte-heed3` and `plybyte-native` invoke `pg_mdb_*`. The runtime version guard verifying `(1, 0, 3)` before file creation or mutation remains enforced as defense-in-depth.
- **Coexistence guarantee:** PlyByte coexists cleanly in one process with independent LMDB implementations—both those declaring `links = "lmdb"` and unprefixed crates omitting `links` (tested in both link orders against `lmdb-master-sys 0.2.6` / LMDB `0.9.70` across all 6 platforms).
- **Clean default public API:** `plybyte-native` exposes only the canonical `.pbyte` `Compact`/`Balanced`/`Extended` API (plus `NativeHeaderRef` as required by `MetadataView`); `unified_api`, `runtime_guard`, `sequence_support`, `database`, `UnifiedLab`, `SummaryMode`, `IndexOptions`, and internal PBX2 helpers are private/`pub(crate)` or isolated behind `#[cfg(feature = "research")] #[doc(hidden)] pub mod research`. Enforced by `scripts/check-clean-api.py` (27 compile-fail checks) and default-feature rustdoc checks.
- **Unchanged PGN scope:** `pgnvault-core 0.2.0` and `plybyte-core::pgn` remain untouched pending the qualified PgnVault 0.3.0 registry release.


**PGN integration follow-up (0.3.0 release candidate, 2026-12-28):** The historical PgnVault 0.2.0 deferral above is superseded by the mandatory shared PgnVault 0.3.0 integration. PlyByte owns only bounded storage adaptation, not PGN syntax or serialization. See the active release OpenSpec.
