## 1. Convergence and profile decision
- [ ] Audit ancestry and all applicable existing OpenSpec tasks; select exact safe integration base and reconcile main branding.
- [ ] Recompute raw profile artifacts; inventory production code vs isolated research; port only selected, provably complete implementations.
- [ ] Select Compact/Adaptive/Extended Adaptive (or two if extended fails production gates; legacy Full is comparison-only), document profile semantics, exact fallback, persisted format and migration/backup ADR.
- [ ] Qualify V7 adaptive index build, lookup, mutation, cancellation, compaction, recovery and singleton/deep exact fallback. Integrate compact-span conditional occurrence layer for Extended Adaptive; compare density64/32 and packed recurring >=2 only as justified by the archived results, demonstrate meaningful distinct utility and qualify lifecycle at 1M.

## 2. Current ecosystem and native interchange
- [ ] Pin exact published registry GigaChess/ChessDB/Exec/conformance and optional CBVault; verify nominal identities/checksums and no Git dependencies.
- [ ] Evaluate PgnVault 0.2.0 shared native reader/emitter using equivalent logical workloads and complete output parity; integrate where justified or record explicit bounded deferral.
- [ ] Verify direct CBH/2CBH/PGN/JSONL import and export; preserve coverage/loss receipts and supported record semantics.

## 3. Final engineering qualification
- [ ] Run 25K, 100K rich and 1M realistic exact semantic/occurrence/tree parity, independent oracles, adversarial inputs and ordered/cancellable queries.
- [ ] Test concurrent read snapshots, transactional mutation, recovery, compaction, index rebuild, profile transitions and 1M durable edits; log exact restored hashes.
- [ ] Measure paired current native competitors, compacted size/build/query/p95/CPU/RSS/write costs across retained profiles; disclose losses, prepared separate, no broad unbounded research.
- [ ] Pass fmt, strict clippy/rustdoc, MSRV 1.88, workspace tests, fuzz, strict OpenSpec, six-platform CI; record exact candidate and raw receipts.

## 4. Distribution and acceptance
- [ ] Reconcile current main README and portfolio branding; truthful performance report and changelog; no private data in repo or archives.
- [ ] Verify final native registry-only package rehearsal (six packages, six CLI binaries, licenses, external consumers, exact archive hashes and bootstrap authentication preflight).
- [ ] Independent final GO/HOLD review, explicitly identify scope deferrals and owner dispositions.
- [ ] After separate owner approval only: merge/tag/publish in dependency order, verify registry archive hashes and CLI assets, update ForcePly site and ecosystem links.
