## 1. Convergence, canonical naming, and clean-slate format decision
- [x] Audit ancestry and existing OpenSpec tasks; reconcile `origin/main` branding without force-pushing.
- [x] Select three canonical public profiles (`Compact`, `Balanced` default, `Extended` with `density32`, `span 16,384`; legacy `Full` strictly non-default `research` control) and document final naming and clean-slate `.pbyte` format identity (`PBYTE030`, `FORMAT_REVISION = 1`, `INDEX_VERSION = 1`) in `docs/adr-007-final-native-profiles.md` and OpenSpec.
- [x] Remove backward compatibility with unpublished experimental schemas (`P0LAB05`–`P0LAB09`), obsolete public aliases (`Adaptive`/`ExtendedAdaptive`/`Personal`/`Reference`), legacy CLI synonyms (`indexes`/`rebuild-indexes`/`none`), obsolete Cargo feature aliases (`transactional`/`immutable`/`indexes`), and compatibility-only tests; enforce `.pbyte` extension and fail-closed format/version validation.
- [x] Qualify `Balanced` V7 acceleration and `Extended` transactional compact-span occurrence acceleration with exact fallback on uncovered positions and lock-free compacted `.pbyte` distribution.

## 2. Current ecosystem and native interchange
- [x] Pin exact published registry `gigachess = 0.6.0`, `chessdb` / `chessdb-exec` / `chessdb-conformance = 0.5.0`, optional `cbvault = 0.9.1`, and `scidvault = 0.3.0` (comparators); verify nominal identities/checksums and zero Git dependencies in root `Cargo.lock`.
- [x] Evaluate `pgnvault-core = 0.2.0` and record explicit bounded deferral (`u16` NAG, null-move read, streaming move indicators) in `docs/adr-007-final-native-profiles.md`.
- [x] Verify direct CBH/2CBH/PGN/JSONL import and export with exact coverage/loss receipts.

## 3. Final engineering qualification (exact clean-slate candidate)
- [x] Verify `fmt`, strict `clippy`, strict `rustdoc`, MSRV `1.88.0`, strict OpenSpec, workspace tests, CLI checks, and explicit rejection of non-`.pbyte` paths, invalid files, and obsolete/future schemas.
- [ ] Run six-platform Correctness (`ci.yml`) on the exact clean-slate candidate SHA and confirm all 13/13 jobs green.
- [ ] Run 100K/1M production durability (`prod-durability-scale`), targeted paired 100K/1M profile matrix (`prod-targeted-matrix`), unified driver comparison (`current-driver-bench.yml`), and official SCID comparison (`realistic-scid-retry`) on the exact clean-slate candidate SHA.

## 4. Distribution and acceptance
- [x] Prepare clean-slate README, crate READMEs, CHANGELOG, ADR-007, and truthful performance report (`docs/performance-0.3.md`); verify crates.io namespace availability (6/6 available) and dependency order.
- [ ] Run six-platform registry-only release rehearsal (`release-prepare.yml`) on the exact clean-slate candidate SHA and verify all 6 platforms + `release-bundle` archive SHA-256 digests.
- [ ] Deliver final independent GO/HOLD handoff with exact candidate SHA, green run IDs, archive hashes, performance tables, and explicit deferrals.
- [ ] After separate owner approval only: merge/tag/publish in dependency order, verify registry archive hashes and CLI assets, update ForcePly site and ecosystem links.
