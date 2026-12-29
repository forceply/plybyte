<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/plybyte/8ddcddbf103b74228021ad164eac1a8b102064ff/assets/logo.png" width="220" alt="PlyByte logo — compact binary chess encoding" />
</p>

# plybyte

Public native chess database facade for transactional editing, configurable Compact, Balanced (default) and Extended profiles, and exact chess-aware search over one .pbyte LMDB 1.0.3 file. PGN import/export is owned by PgnVault 0.4.1, direct binary-format conversion is composed externally using common ChessDB typed records, and core has no CBVault dependency or format-specific Cargo feature.

Pre-1.0 0.4.0 API; same supported .pbyte format revision 1/index version 1. The public CBVault-specific optional feature and helper modules were removed. Keep canonical JSONL backups, and do not silently reinterpret unsupported layouts.

## Storage profiles and typed queries

Create databases with `NativeDatabase::create(path, ProfileOptions::BALANCED, NativeOptions::default())` (or `ProfileOptions::COMPACT` / `ProfileOptions::EXTENDED`, with optional `.with_material_bounds(true)`). Manage profiles with `profile()`, `set_profile()`, `rebuild_profile()`, and `prepare_profile_copy()`. Use `plybyte::query` (`ChessDB 0.5.0`), `QueryPages`, `OpeningExplorer`, `PreparedOpeningExplorer`, and `ReadSnapshot::visit_exact_witnesses` on a scoped `ReadSnapshot`. All profiles share identical query and witness semantics, with automatic exact fallback on every uncovered position.

The explicit non-default `research` feature enables historical oracle and benchmark controls only for qualification; they are not consumer APIs or a backward-compatibility promise.
