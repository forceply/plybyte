# Tasks
- [x] Reproduce exact application query and identify divergent native page dispatch.
- [x] Preserve native ordered scan, posting, sorted fallback and prior offset cursor semantics; pass focused scanner and native preview tests locally.
- [x] Complete paired native benchmark on the exact generated 100k application corpus.
- [ ] Qualify public branch CI and coordinate acceptance with P0/P7 before updating any dependency.
- [ ] Independently assess selective candidate/posting costs and standard explorer projection; no storage-engine or breaking shared API change in this patch.
