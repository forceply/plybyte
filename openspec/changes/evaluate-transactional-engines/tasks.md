## Executed candidate research
- [x] Implement SQLite (FULL, NORMAL control and independent optimizations), DuckDB, redb and LMDB native adapters.
- [x] Measure real 25k mainline projection and retain raw results.
- [x] Verify DuckDB build, native appender and equivalent input benchmark in public CI.
- [x] Validate compact binary codec and shared lifecycle across every engine.
- [x] Execute acknowledged/unacknowledged process termination and isolated ENOSPC controls across every engine.
- [x] Measure native read-only, offline snapshot, restore and compaction controls; document redb and DuckDB limitations.
- [x] Measure transactional metadata indexes, dedup, interleaved mixed traces and native reader generation isolation.
- [x] Verify 100k/1M mainline projection tiers in two public CI runs.
- [x] Execute five alternating paired editor comparisons for LMDB and redb, preserving raw samples.
- [x] Compare with P0/P2/P3 paired read-path evidence and record non-comparable corpus scopes.
- [x] Record no-go recommendation and measured trade-offs in research/transactional-storage/DECISION.md.

## Completed integration and further qualification
- [x] Verify latest completed indexed native recovery/concurrent controls in public CI including DuckDB at 5b5448a.
- [x] Repeat five alternating editor pairs in public CI.
- [x] Execute actual private current BBDB write-function/DDL baseline locally; retain private evidence.
- [x] Add bounded PBX2 record/depth/count validation, shared canonical/PGN import/export and cursor binding.
- [x] Pass shared annotated semantic suite and full 25k annotated PGN storage equality locally.
- [x] Execute native concurrent indexed workload on 100k games for SQLite, redb and LMDB; retain raw samples.
- [x] Persist atomic bounded commit delta; prove recovery and P3 generation handoff with actual pinned P3 index.
- [x] Prove actual P2 seal/append/rebuild with P1 snapshots and pinned old generations.
- [x] Verify earlier native platform controls for default engines on Windows and Linux ARM64.
- [x] Configure expanded CI for full annotated native-export corpus, P2/P3 composition, 100k concurrent workload and pinned DuckDB cross-platform libraries.

## Explicit downstream production qualification (not marked passed)
- [ ] Verify new expanded public CI on the exact latest revision, including macOS runner availability.
- [ ] Full current-application baseline including its optimized import and query paths, and owner-approved workload weights.
- [ ] Production native snapshots with bounded memory, multi-process ownership and typed query/cursor semantics at scale; full proprietary native metadata mapping.
- [ ] Persistent external position-index atomic publication, Windows immutable publication, real-device power-loss and device I/O amplification; paired cold/warm tail latency and sustained arrival-model workloads.
- [ ] P0 integrated engine selection and owner approval for any production format migration.
