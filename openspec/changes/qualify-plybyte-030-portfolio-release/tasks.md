## 1. Convergence and profile decision
- [x] Audit ancestry and all applicable existing OpenSpec tasks; select exact safe integration base and reconcile main branding.
- [x] Recompute raw profile artifacts; inventory production code vs isolated research; port only selected, provably complete implementations.
- [x] Select Compact/Adaptive/Extended Adaptive (legacy Full is research/comparison-only), document profile semantics, exact fallback, persisted format and migration/backup ADR (`docs/adr-007-final-native-profiles.md`).
- [x] Qualify V7 adaptive index build, lookup, mutation, cancellation, compaction, recovery and singleton/deep exact fallback. Integrate compact-span conditional occurrence layer (`density32`, `span 16,384`) for Extended Adaptive; qualify lifecycle at 1M.

## 2. Current ecosystem and native interchange
- [x] Pin exact published registry GigaChess (`0.6.0`), ChessDB/Exec/conformance (`0.5.0`) and optional CBVault (`0.9.1`); verify nominal identities/checksums and zero Git dependencies in root `Cargo.lock`.
- [x] Evaluate PgnVault `0.2.0` shared native reader/emitter; record explicit bounded deferral (`u16` NAG, null-move read, streaming move indicators) in `docs/adr-007-final-native-profiles.md`.
- [x] Verify direct CBH/2CBH/PGN/JSONL import and export; preserve coverage/loss receipts and supported record semantics.

## 3. Final engineering qualification
- [x] Run 25K, 100K rich and 1M standard exact semantic/occurrence/tree parity (`52029302884`), stale-seal/future-version tests, and CLI/portfolio suites.
- [x] Test concurrent read snapshots, transactional mutation, recovery, compaction, index rebuild, profile transitions (`portfolio_profiles.rs` + `prod_scale_durability.rs`).
- [x] Measure paired current native competitors (`52043726981` SCID 25K; `52045424983` / `52045427570` / `52045421868` queued on `7bc10c25`).
- [x] Pass `fmt`, strict `clippy`/`rustdoc`, MSRV `1.88`, workspace tests, strict OpenSpec, six-platform `release-prepare.yml` (`52043717919`); `7bc10c25` final runs (`52045419439` / `52045420334`) queued. *(Dedicated cargo-fuzz targets are not present in this workspace; deferred.)*

## 4. Distribution and acceptance
- [x] Reconcile `origin/main` README and portfolio branding; truthful performance report (`docs/performance-0.3.md`) and `CHANGELOG.md`; no private data in repo or archives.
- [x] Verify final native registry-only package rehearsal (`52043717919`, 6 crates + 6 CLI ZIPs + `release-bundle` `17949104755`); final `7bc10c25` rehearsal (`52045419439`) queued.
- [x] Independent final GO/HOLD review, explicitly identify scope deferrals and owner dispositions.
- [ ] After separate owner approval only: merge/tag/publish in dependency order, verify registry archive hashes and CLI assets, update ForcePly site and ecosystem links.
