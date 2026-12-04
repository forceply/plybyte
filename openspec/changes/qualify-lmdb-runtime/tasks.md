# Tasks

- [x] Recover P0 evidence and pin authoritative upstream release and heads.
- [x] Independently reproduce checksum compact-copy failure on Linux, including current mdb.master3.
- [x] Qualify separate checksum-marker correction with original and patched C consumers.
- [x] Reproduce ordinary remapped-backup alignment failure on Linux and test separate correction.
- [x] Reproduce direct-I/O overflow copy failure on ext4 and qualify buffered-copy candidate locally.
- [x] Implement deterministic hash and patch-applicability checks and independent control builds.
- [x] Test named databases, duplicates, overflow, empty named tables, 1/4/16 KiB database pages, repeated compact copy, old readers, cross-engine modifications, wrong/missing callback and page corruption on Linux.
- [x] Recover official release versus dev snapshot Heed/Heed3 lock and packaging evidence.
- [x] Implement isolated Rust driver and typed/bytes Heed controls; benchmark 25k/100k/1M synthetic records.
- [ ] Complete six-platform native CI and investigate platform-specific results.
- [ ] Qualify fully empty databases, interrupted copies, rollback/recovery, map/disk/reader exhaustion, ABI and physical portability with all three patches.
- [ ] Run sanitizers, fuzzing and independent Rust safety audit; qualify bounded concurrent readers and writable driver semantics.
- [ ] Investigate exact official-source packaging options, optional external linkage, symbol coexistence and upstream updates.
- [ ] Measure actual PlyByte registered workloads and native C/Rust profile breakdown with identical engine/layout/durability.
- [ ] Evaluate reserve, append, DUPFIXED/MULTIPLE, batched retrieval, cursor reuse and profitable engine-level optimizations only where profiling supports them.
- [ ] Document performance and maintenance tradeoffs; obtain owner approval before any production adoption.
