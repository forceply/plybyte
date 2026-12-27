<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/plybyte/8ddcddbf103b74228021ad164eac1a8b102064ff/assets/logo.png" width="220" alt="PlyByte logo — compact binary chess encoding" />
</p>

# plybyte

Public native chess database facade for transactional editing, configurable storage profiles (`Compact`, `Adaptive` default, `ExtendedAdaptive`), and exact chess-aware search over a single `.pb` LMDB 1.0.3 file. Optional `cbvault` feature enables direct ChessBase (`CBH`/`2CBH`) import via `cbvault 0.9.1`. Use the native CLI for data-management tasks and keep canonical JSONL backups.

Pre-1.0 0.3.0 API and physical database format: no physical-format stability promise before 1.0. See the repository (`docs/adr-007-final-native-profiles.md`) for profile ADRs, usage, and qualification evidence.

## Storage profiles and typed queries

Create databases with `NativeDatabase::create_profile(path, ProfileOptions::ADAPTIVE, NativeOptions::default())` (or `ProfileOptions::COMPACT` / `ProfileOptions::EXTENDED_ADAPTIVE`, with optional `.with_material_bounds(true)`). Use `plybyte::query` (the canonical ChessDB 0.5.0 types), `QueryPages`, `OpeningExplorer`, `PreparedOpeningExplorer`, and `ReadSnapshot::visit_exact_witnesses` on a scoped `ReadSnapshot`. All profiles share identical query and witness semantics, with automatic exact fallback on every uncovered position.

The explicit non-default `research` feature enables historical oracle and benchmark controls only for qualification; they are not consumer APIs or a backward-compatibility promise.
