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

## Explicit unresolved qualification gates
- [ ] Latest native index crash recovery and concurrent controls in public CI including DuckDB.
- [ ] Engine-specific macOS/Windows/ARM execution; DuckDB on all deployment targets; Windows publication.
- [ ] Actual private current BBDB baseline and approved durable workload weights.
- [ ] Canonical annotated source ingestion, bounded codec validation and exact typed cursor/query semantics at scale.
- [ ] Sustained large-corpus concurrent mixed load, cold/warm paired query tails and device-level I/O/power-loss validation.
- [ ] P0/P3 transactionally consistent position indexes and P2 immutable projection end-to-end update/seal comparison.
- [ ] Owner decision to select/migrate a production format (not authorized by research).
