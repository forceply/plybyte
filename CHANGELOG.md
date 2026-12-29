# Changelog

## CLI 0.4.0 — standalone platform release

- Published six separately qualified native executable archives in [cli-v0.4.0](https://github.com/forceply/plybyte/releases/tag/cli-v0.4.0) for Linux, macOS and Windows, x64 and ARM64.
- Direct CBH/2CBH import through published CBVault 0.10.0, without intermediate PGN. Full typed record and coverage checks on real 25K datasets on Linux x64 and ARM64.
- All eight [qualification jobs](https://github.com/forceply/plybyte/actions/runs/52612931864) passed. Original core v0.4.0 release and registry packages are unchanged.

## 0.4.0 — independent native storage and typed interchange

- **Breaking pre-1.0 API cleanup:** removed the facade's optional CBVault feature and format-specific helper modules. Source format drivers deliver canonical typed ChessDB records; PlyByte owns transactional storage, not external format parsing. Existing direct native conversion moves the owned record into the existing batch mutation sink. The separate CLI keeps command UX and committed-prefix source coverage; its next binary release is coordinated separately with CBVault's compatible publication. No 0.4 CLI binary falsely advertised.
- **Independent registry foundation:** actual published GigaChess 0.6.1, PgnVault-core/driver 0.4.1, ChessDB 0.5.0. One nominal chess identity, no optional CBVault packages or registry overrides in the core dependency graph. All PGN grammar and writing remain upstream.
- **Query performance:** exact unfiltered all-record counted pages and counts use an existing proven native path; common white-or-black same-term matching borrows both authoritative names without materializing full headers. Exact existing result/order/cursor/coverage semantics preserved. See measured source-only qualification and final release qualification.
- **Extended construction:** reuse identical frequency-sketch observations during native hybrid all-variation traversal; exact second-pass verification unchanged. Balanced remains default; no changed profile selection threshold/cap, format, storage codec, live mutation or default. Previous source-only 1M builds improved on both tested architectures, with measured micro-lane tradeoffs transparently disclosed.
- **Distribution:** six Rust registry crates, independent package and external-consumer qualification. Existing supported revision-1 .pbyte storage stays the same; keep canonical logical backups.

## 0.3.0 — first public native release

- **Clean-slate `.pbyte` format identity (`PBYTE030`, `FORMAT_REVISION = 1`, `INDEX_VERSION = 1`):**
  - Enforced `.pbyte` database file extension across `create`, `open`, `open_read_only`, `compact_copy`, and `prepare_profile_copy`.
  - Mandatory persisted 17-byte `pbyte-profile-v1` descriptor storing descriptor version, format revision, profile code, flags, index version, and snapshot generation.
  - Removed all backward compatibility with unpublished experimental `P0LAB05`–`P0LAB09` schemas, legacy profile/CLI aliases, and obsolete Cargo feature aliases (`transactional`, `immutable`, `indexes`). Unknown or obsolete formats fail explicitly with `Error::Unsupported`.
- **Three canonical storage profiles over one `.pbyte` LMDB 1.0.3 environment:**
  - `StorageProfile::Compact` (`ProfileOptions::COMPACT`): minimal authoritative storage with exact replay queries.
  - `StorageProfile::Balanced` (`ProfileOptions::BALANCED`, default): V7 routed cold fingerprints (conservative candidates verified by exact replay), learned exact hot rows, packed metadata indexes, and prepared opening acceleration; optional `with_material_bounds(true)`.
  - `StorageProfile::Extended` (`ProfileOptions::EXTENDED`): `Balanced` plus transactionally maintained compact-span complete-occurrence acceleration (`density32`, `span 16,384`, `max_selected 131,072`) with exact fallback on every uncovered position.
  - Legacy `Full` / `Reference` controls are restricted strictly to the non-default `research` feature.
- **Simple profile management API & CLI:**
  - `NativeDatabase::create`, `profile`, `set_profile`, `rebuild_profile`, `prepare_profile_copy`, `compact_copy` (safe to distribute without copying a live lock file).
  - CLI commands: `create DB.pbyte [compact|balanced|extended]`, `profile DB.pbyte [compact|balanced|extended]`, `rebuild-profile DB.pbyte`, `prepare-profile-copy DB.pbyte DEST.pbyte [compact|balanced|extended]`, `compact`, `verify`, `import`, `export`, `search`, `fragment`, `opening`, `stats`.
- **Published ForcePly ecosystem alignment:**
  - `gigachess = 0.6.0`, `chessdb = 0.5.0`, `chessdb-exec = 0.5.0`, `chessdb-conformance = 0.5.0`, and optional direct ChessBase (`CBH`/`2CBH`) import via `cbvault = 0.9.1`.
  - Shared published PgnVault 0.3.2 core and driver now own PGN record scanning, parsing, legal replay, and emission. Removed PlyByte's local lexer, parser and writer; retain only resource and result adaptation. PgnVault supplies blank-line record separation for external readers, extended NAGs, analysis null moves and nested variations. Rust 1.89 minimum. Optional CBVault 0.9.1 still transitively depends on PgnVault Core 0.2.0 within its own independent format driver.
- **Prepared opening reuse:** bounded, snapshot-owned memo of successful continuation aggregates. Full result parity; errors, stale snapshots and cancellation fail closed; handles without spare budget retain the original authoritative path. Separate initial and warmed measurements.
- **Native LMDB symbol isolation (`pg_`):**
  - Deterministically namespaced all 93 audited non-static LMDB 1.0.3 symbols to `pg_mdb_*` (`links = "pg_mdb"`, `#[link_name = "pg_mdb_*"]`) with byte-unchanged upstream C sources, enabling safe coexistence with independent LMDB `0.9.70` / `links = "lmdb"` implementations in one binary.
  - Verified zero unprefixed LMDB exports and dual-LMDB coexistence in both dependency orders across Linux, macOS, and Windows (x64 & ARM64).
- **Clean default public API surface:**
  - Privatized internal modules (`unified_api`, `runtime_guard`, `sequence_support`, `database`), `UnifiedLab`, `SummaryMode`, and PBX2 helpers; isolated `FragmentDiagnostics`/`IndexOptions`/`advanced` strictly behind `#[cfg(feature = "research")] #[doc(hidden)]`.
  - Enforced by an external default-feature consumer test, 27 compile-fail checks, and rustdoc leak auditing.
- **Verified performance:** real 1M native position pages, extended witness streaming, and 100K prepared aggregate reuse; measured PGN reads ~3.50× and emission 2.68–2.81× faster on the 1M paired interchange. See [final runtime results](docs/qualification/030-final-runtime.md) for explicit comparable workloads, parity, unfavorable cells, file size, build time and memory costs.
- **Distribution:**
  - Six Rust registry crates (`plybyte-core`, `plybyte-lmdb-sys`, `plybyte-heed3`, `plybyte-index`, `plybyte-native`, `plybyte`) plus six separately distributed native CLI binaries (Linux/macOS/Windows x64 & ARM64). Python and npm bindings are deferred.

The 0.3.x public API and format revision 1 are the compatibility baseline for patch maintenance. Future minor releases may introduce explicit revised layouts before 1.0; keep canonical JSONL backups. Never silently reinterpret or rewrite unsupported layouts.
