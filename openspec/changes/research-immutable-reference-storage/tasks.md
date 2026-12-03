- [x] Establish dedicated P2 worktree from shared contract.
- [x] Verify packed segmented control (byte identity, snapshot publication, read-only behavior).
- [x] Compare Arrow IPC, Vortex, Lance; reuse P1 SQLite/redb/LMDB/DuckDB (initial API and native paired screens).
- [x] Import approved CBVault public corpus and shared workloads (canonical smoke/rich and P0 oracle).
- [x] Compare compression/block sizes and indexed filters (25k/100k; exact sidecar results).
- [x] Run paired public CI, report initial correctness and performance (25k/100k native, 1M physical).
- [x] Qualify P0 canonical workload and composed storage/index comparison (fixed-index SQLite/LMDB smoke passed). Final selection gate remains open.
- [ ] Evaluate interrupted publication, deduplication, and cross-platform lifecycle (Unix lease/ENOSPC and exact move dictionary verified; Windows read-only qualification passed, publication unsupported).
- [x] Make evidence-based research recommendation; no production migration. Final P0 architecture approval remains open.

- [x] Verify 3.41M real-game scale (physical and metadata passed) and 10M repeated capacity stress (passed; distinct 10M corpus unavailable).
- [x] Qualify full shared PGN subset on verified special fixtures (10,350 records); native annotations still separate.

- [x] Verify native annotated compatibility projection (25K and 100K CBH/2CBH passed; PGN-expressible annotations, not raw lossless metadata).
- [x] Direct CBVault native random retrieval comparison passed.
- [x] OCGDB external common-scope exchange passed.
- [ ] Scid/AIX/BBRB direct qualification remains open.
- [x] Optional compressed-annotation layout and rich benchmark (100K passed; 89.4% reduction).
- [x] Qualify split LMDB payload + typed SQLite metadata projection (25K/100K passed, rich footprint 1.326x typed SQLite).
- [ ] Qualify lean typed metadata-only projection (implemented; pending CI).
