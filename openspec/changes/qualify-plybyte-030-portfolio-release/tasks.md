## 1. Convergence, canonical naming, and clean-slate format decision
- [x] Audit ancestry and existing OpenSpec tasks; reconcile `origin/main` branding without force-pushing.
- [x] Select three canonical public profiles (`Compact`, `Balanced` default, `Extended` with `density32`, `span 16,384`; legacy `Full` strictly non-default `research` control) and document final naming and clean-slate `.pbyte` format identity (`PBYTE030`, `FORMAT_REVISION = 1`, `INDEX_VERSION = 1`) in `docs/adr-007-final-native-profiles.md` and OpenSpec.
- [x] Remove backward compatibility with unpublished experimental schemas (`P0LAB05`–`P0LAB09`), obsolete public aliases (`Adaptive`/`ExtendedAdaptive`/`Personal`/`Reference`), legacy CLI synonyms (`indexes`/`rebuild-indexes`/`none`), obsolete Cargo feature aliases (`transactional`/`immutable`/`indexes`), and compatibility-only tests; enforce `.pbyte` extension and fail-closed format/version validation.
- [x] Qualify `Balanced` V7 acceleration and `Extended` transactional compact-span occurrence acceleration with exact fallback on uncovered positions and lock-free compacted `.pbyte` distribution.

## 2. Native LMDB symbol isolation and clean public API remediation
- [x] Namespace all 93 audited non-static LMDB 1.0.3 symbols with `pg_` via `vendor/lmdb-master3-sys/pg_mdb_namespace.h` and `OUT_DIR` build-time wrappers (`links = "pg_mdb"`, `symbol_prefix = "pg_"`), keeping upstream C sources byte-identical and preserving the `(1, 0, 3)` runtime version guard with a negative unit test.
- [x] Update all 69 checked-in Rust FFI declarations (`#[link_name = "pg_mdb_*"]`) and all `plybyte-heed3` / `plybyte-native` callers.
- [x] Privatize `unified_api`, `runtime_guard`, `sequence_support`, `database`, `UnifiedLab`, `SummaryMode`, `IndexOptions`, and internal PBX2 helpers; move `research` items behind `#[cfg(feature = "research")] #[doc(hidden)] pub mod research`; remove dead methods and 4 obsolete non-manifest examples.
- [x] Add `scripts/check-lmdb-symbols.py`, `scripts/check-dual-lmdb.py` (both link orders + `links = "lmdb"` coexistence), and `scripts/check-clean-api.py` (1 positive + 27 compile-fail checks) and wire them into `ci.yml` and `release-prepare.yml`.

## 3. Current ecosystem and native interchange
- [x] Pin exact published registry `gigachess = 0.6.0`, `chessdb` / `chessdb-exec` / `chessdb-conformance = 0.5.0`, optional `cbvault = 0.9.1`, and `scidvault = 0.3.0` (comparators); verify nominal identities/checksums and zero Git dependencies in root `Cargo.lock`.
- [x] Replace the legacy PGN lexer/parser/writer with the exact published PgnVault 0.3.2 core/driver, preserve the 32 MiB raw record bound, typed full-record parity and prior error/cancellation behavior; no local syntax implementation, Git/path overrides, or fallback. Verify Rust 1.89 MSRV and optional CBVault transitive dependency scope.
- [x] Run immutable old/new PGN CPU, RSS and exact full game-digest qualification on 100K+ / 1M public and rich synthetic corpora on x86-64 and ARM64, plus native import/export across all three storage profiles.
- [x] Verify direct CBH/2CBH/PGN/JSONL import and export with exact coverage/loss receipts.

## 4. Final engineering qualification and distribution
- [x] Focused prepared-opening repeat optimization: snapshot-bound success-only continuation aggregate cache, retained/working budget charge, exact no-cache fallback, no change to public API or physical schema. Verify local paired 100K full aggregates before enabling.
- [x] Qualify prepared-cache regression tests and compare initial preparation, first aggregate, warmed repeat and retained bytes on the exact final hosted candidate; disclose first-query and storage tradeoffs.
- [x] Baseline `1e89c178f63e205d043b3bcb08aad553f909118b` passed 30/30 hosted jobs across 6 workflows (`52111179472`, `52111178877`, `52111181824`, `52111184839`, `52111187738`, `52111190657`) and 18/18 release-bundle digests.
- [x] Pass exact-candidate six-platform Correctness (`ci.yml`), dual-LMDB coexistence, symbol audits, clean-API compile-fail checks, and rustdoc leak audit on the remediated candidate SHA.
- [x] Pass exact-candidate 100K rich / 1M standard durability (`prod-durability-scale`), targeted paired profile matrix (`prod-targeted-matrix`), current-driver (`current-driver-bench.yml`), and official SCID (`realistic-scid-retry`) comparisons with exact digest parity vs `1e89c178`.
- [ ] Pass exact-candidate six-platform registry-only release rehearsal (`release-prepare.yml`) and verify all 18 `release-bundle` manifest hashes against the exact immutable candidate SHA.
- [ ] Deliver final handoff without merging, tagging, publishing, or enabling the publication gate (pending PgnVault 0.3.2 integration and separate owner authorization).
