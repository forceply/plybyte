## Tasks
- [x] Verify official tag, peeled commit, release changelog and pristine source hashes.
- [x] Review new commit API and Heed3 current transaction ownership.
- [x] Complete six-platform isolated builds and ordinary native correctness (47581863336).
- [x] Verify two-version physical exchange across all six platforms, durable edits and compact copies (144 producer/consumer/runtime combinations; 72 cross-version).
- [x] Assess process-kill, disk/map-full, retained readers and mixed-process behavior; Windows same/mixed controls fail, Linux filesystem recovery passed both runtimes. Rejected upgrade is not a successful full reliability gate; remaining limits recorded in docs/practical-native-02-runtime-decision.md.
- [x] Compare application performance and dependency provenance (47596336509 runtime-pair passed; negligible differences). Full 1.0.4 installed distribution qualification deliberately not pursued for rejected upgrade; limitations recorded.
- [x] Recommend retention of official 1.0.3. All eight Windows same/mixed runtime arms failed in 47590251345. This is not a proven 1.0.4 regression. Preserve evidence; Windows public API single-owner containment, not an LMDB modification. No upgrade or upstream patch.
