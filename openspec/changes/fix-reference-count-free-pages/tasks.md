# Tasks
- [x] Reproduce exact application query and identify divergent native page dispatch.
- [x] Preserve native ordered scan, posting, sorted fallback and prior offset cursor semantics; pass focused scanner and native preview tests locally.
- [x] Complete paired native benchmark on the exact generated 100k application corpus.
- [ ] Qualify public branch CI and coordinate acceptance with P0/P7 before updating any dependency.
- [ ] Independently assess selective candidate/posting costs and standard explorer projection; no storage-engine or breaking shared API change in this patch.

- [x] Eliminate primary-ID prepass on count-free ID-order pages and qualify exact same-snapshot results and fallible traversal locally.
- [x] Complete final lazy-candidate public CI and coordinate adoption without changing P7 pin (P0 integration 8345f03; final runs 47607462501, 47607462500).
