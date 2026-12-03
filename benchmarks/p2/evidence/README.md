# P2 evidence, 2026-12-03

Synthetic 25k and 100k reports are exact downloaded artifacts from public Actions run 47188573081 at 638bb871cd4d07db95e485da704da928963c68a1. Both jobs passed all five configurations (Arrow IPC raw/LZ4/Zstd, Vortex, Lance file). These are Python API physical screens, not a paired native Rust SQLite comparison. Shared Arrow compute is used for filtering; no predicate-pushdown ranking. Warm process and OS cache conditions are not conflated with OS cold. The original failure in run 47188152453 was Vortex string_view compute compatibility, fixed by casting only affected projected fields. Lance's pinned prebuilt wheel raises SIGILL on aiserver's E5-1620 v2; it works on GitHub runners. Native portability must be verified.

The native-corpus workflow uses P0's verified public CBVault manifests and direct canonical moves2 stream at 25k/100k/1M. Its mainline projection is deliberately not a full annotated import: names, dates, ratings, ECO, result and round are projected; native entity identity, all variations and comments are not. Full source annotation equivalence remains blocked on a lossless shared adapter. Nonstandard starts use GigaChess Board96. Counts and plies are checked before publishing. Reports from this workflow are separate from synthetic evidence.

Packed control lifecycle tests: generation-pinned readers, monotonic IDs, atomic rename plus sync on Unix, streaming creation, compaction (old segments retained), corruption detection via explicit verify, cancellation/error, and real killed-publisher recovery before publication. Uses fs4 OS advisory lock, never unlinks lock inode. Not a certified power-loss protocol; crash after rename and before directory fsync, disk-full behavior, Windows, malicious/corrupt manifests, resource bounds and segment GC need further tests. No deduplication, no P3 index, no production migration.

P0 baseline 5807d2d merged. P1 owns SQLite/redb/LMDB/DuckDB; do not duplicate their engines. Native paired benchmark must consume the identical canonical game stream and read-only P1 adapters, including equivalent indexes and metadata semantics. P3 index join is deferred until its contract is available. Current results justify screening uncompressed hot moves + compressed cold columns, Vortex metadata, and Lance batch reads; they do not satisfy the 1.5x SQLite acceptance gate. No production winner declared. CBH/2CBH, En Croissant, Scid and OCGDB comparisons remain open. The largest presently verified upstream fixture is 3,410,497 games, not a 10M corpus.

## Follow-up: real corpus and positioned reads

Actions run 47190241625 passed smoke (25,000) and rich (100,000) mainline
projections for all five physical configurations. Downloaded evidence is in
native-smoke and native-rich. All five agree on full record digests and
four metadata filter fingerprints; rich counts 100000/7703/35/0.
Native packed read optimization is measured separately in packed-local-25k:
8.04x random moves, 5.08x full game, 4.71x header, 4.36x batch-100,
2.59x stream, 1.93x combined metadata vs previous packed seek path.
These are same-file release measurements, not claims against SQLite.
Hybrid Vortex metadata / Arrow header / raw Arrow moves / Zstd annotations
and selective column projection are new screening hypotheses, pending CI.
