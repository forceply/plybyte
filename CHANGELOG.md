# Changelog

## 0.3.0 — initial native release candidate

- **Qualified storage profile portfolio over one `.pb` LMDB 1.0.3 format:**
  - `StorageProfile::Compact` for minimal storage, transfer, copying, archives, and bulk staging with exact replay fallback.
  - `StorageProfile::Adaptive` (default): V7 routed cold-position fingerprints (conservative candidates verified by exact replay), learned exact hot rows, packed sharded canonical metadata postings, and prepared opening acceleration.
  - `StorageProfile::ExtendedAdaptive`: Adaptive plus a transactionally maintained compact-span complete-occurrence accelerator (`density32`, `span 16,384`) for recurring positions with automatic exact fallback for every uncovered position.
  - Optional `ProfileOptions::with_material_bounds(true)` (32 B/record) for selective material-predicate pruning.
  - Legacy `Full` / `Reference` retained only under the non-default `research` feature as a benchmark/compatibility control.
- **Versioned format safety (`P0LAB09`, `format_revision = 9`):**
  - Dedicated `pb-*` production accelerator namespaces (`pb-profile-v1`, `pb-adaptive-v1-*`, `pb-meta-v1-*`, `pb-matbounds-v1-*`, `pb-occ-v1-*`), never reinterpreting historical `research-*` seals.
  - Fail-closed rejection of unknown future profile/occurrence versions and safe exact fallback on stale generations.
  - Backward read and upgrade compatibility (`prepare_profile_copy` / `set_profile`) for earlier `P0LAB05`–`P0LAB08` preview files.
- **Current published ForcePly foundation:**
  - `gigachess = 0.6.0`, `chessdb = 0.5.0`, `chessdb-exec = 0.5.0`, `chessdb-conformance = 0.5.0`, and optional direct ChessBase import via `cbvault = 0.9.1`.
  - Shared `pgnvault-core = 0.2.0` evaluated and explicitly deferred pending `u16` NAG, null-move (`--`) read, and streaming move-indicator primitives; `plybyte-core::pgn` retains full strict contract parity.
- **Native CLI & distribution:**
  - Updated CLI commands for `create DB [adaptive|compact|extended] [--material-bounds]`, `profile`, `prepare-profile-copy`, `rebuild-indexes`, `verify`, `compact`, `import`, `export`, `search`, `fragment`, `opening`, and `stats`.
  - Six Rust registry crates (`plybyte-core`, `plybyte-lmdb-sys`, `plybyte-heed3`, `plybyte-index`, `plybyte-native`, `plybyte`) plus six separately distributed native CLI binaries (Linux/macOS/Windows x64 & ARM64).

The API and on-disk `.pb` format remain pre-1.0 without a physical-format stability promise. Keep canonical JSONL backups. Python and npm bindings are deferred.
