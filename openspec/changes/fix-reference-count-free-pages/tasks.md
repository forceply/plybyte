# Tasks
- [x] Reproduce exact application query and identify divergent native page dispatch.
- [x] Preserve native ordered scan, posting, sorted fallback and prior offset cursor semantics; pass focused scanner and native preview tests locally.
- [x] Complete paired native benchmark on the exact generated 100k application corpus.
- [x] Qualify isolated public branch CI and coordinate P0 experimental integration; final 47607462501 (4/4), 47607462500 (8/8). No dependency change.
- [ ] Independently assess selective candidate/posting costs and standard explorer projection; no storage-engine or breaking shared API change in this patch.

- [x] Eliminate primary-ID prepass on count-free ID-order pages and qualify exact same-snapshot results and fallible traversal locally.
- [x] Complete final isolated lazy-candidate public CI and coordinate experimental adoption without changing P7 pin. Combined convergence gate remains separate.
