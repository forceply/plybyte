## Tasks
- [x] Verify official tag, peeled commit, release changelog and pristine source hashes.
- [x] Review new commit API and Heed3 current transaction ownership.
- [x] Complete six-platform isolated builds and ordinary native correctness (47581863336).
- [x] Verify two-version physical exchange across all six platforms, durable edits and compact copies (144 producer/consumer/runtime combinations; 72 cross-version).
- [ ] Qualify process-kill, disk/map-full, retained readers and mixed-process behavior. Map-full, post-commit process termination and pinned snapshots pass the 1.0.3 gate. Mixed runtime failed on both Windows architectures in 47588949683; same-version controls required. Filesystem-full and remaining runtime gates open.
- [ ] Compare relevant application performance, dependency and distribution provenance.
- [x] Recommend retention of official 1.0.3. All eight Windows same/mixed runtime arms failed in 47590251345. This is not a proven 1.0.4 regression. Preserve evidence; Windows public API single-owner containment, not an LMDB modification. No upgrade or upstream patch.
