<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/plybyte/8ddcddbf103b74228021ad164eac1a8b102064ff/assets/logo.png" width="220" alt="PlyByte logo — compact binary chess encoding" />
</p>

# plybyte

Public native chess database facade for transactional editing, configurable storage profiles (`Compact`, `Balanced` default, `Extended`), and exact chess-aware search over a single `.pbyte` LMDB 1.0.3 file (with `pg_` native symbol isolation so PlyByte coexists safely with independent LMDB implementations in the same binary). Optional `cbvault` feature enables direct ChessBase (`CBH`/`2CBH`) import via `cbvault 0.9.1`. PGN import/export uses PgnVault 0.3.0; use the native CLI for data-management tasks and keep canonical JSONL backups.

Pre-1.0 0.3.0 API and `.pbyte` format (`PBYTE030`, format revision `1`, index version `1`): compatible maintenance within the 0.3.x line; future minor physical format revisions are explicit and may require migration. No compatibility with unpublished experimental formats.

## Storage profiles and typed queries

Create databases with `NativeDatabase::create(path, ProfileOptions::BALANCED, NativeOptions::default())` (or `ProfileOptions::COMPACT` / `ProfileOptions::EXTENDED`, with optional `.with_material_bounds(true)`). Manage profiles with `profile()`, `set_profile()`, `rebuild_profile()`, and `prepare_profile_copy()`. Use `plybyte::query` (`ChessDB 0.5.0`), `QueryPages`, `OpeningExplorer`, `PreparedOpeningExplorer`, and `ReadSnapshot::visit_exact_witnesses` on a scoped `ReadSnapshot`. All profiles share identical query and witness semantics, with automatic exact fallback on every uncovered position.

The explicit non-default `research` feature enables historical oracle and benchmark controls only for qualification; they are not consumer APIs or a backward-compatibility promise.
