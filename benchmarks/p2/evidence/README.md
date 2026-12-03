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

## Million-game and cross-agent evidence

Run 47190241625 completed successfully on all tiers, including 1,000,000
games / 66,636,922 plies (native-standard). All five layouts agree on full
canonical SHA-256 and filter counts 1,000,000 / 231,938 / 77 / 0.
Run 47192537933 passed both hybrid tiers; hybrid-zstd at 100k consumes
18.786 MB and raw moves are retrieved in 56.8 us median, but full physical-row
assembly costs 1.681 ms. Hybrid-raw costs 57.230 MB. Neither is selected.
The follow-up logical game workload excludes duplicated searchable metadata.
Run 47192538033 passed P3 snapshot/index integration and P1 smoke native
comparison. LMDB has 1.39 us random full-game retrieval, SQLite 7.16 us,
redb 1.77 us and DuckDB 408.9 us. All four paired digests agree. Packed
control random game is around 5.3 us but unindexed metadata scans are slower
than all four P1 candidates. The PBX2 vs JSON codec difference is included,
not an isolated engine measurement. Redb read-only wrapper is not native
OS-level read-only. Indexed SQLite sidecar vs Vortex predicate pushdown is
a new separate workload (no position index or full-game ranking).

P1 rich run 47192538033 also passed all four native paired engine comparisons.
The new buffered read strategy keeps independent cursors on pinned file
descriptors with at most 128 KiB per stream buffer (plus reusable record
buffers bounded by the existing record size limit). It passes all seven local
tests, including multiple block reads, cancellation and sparse ID order.
25k synthetic release results vs positioned: combined metadata 1.58x,
all metadata 1.52x and streaming 1.40x; random read path is unchanged.
This optimization is opt-in pending comparison on the real corpus.

## Shared canonical follow-up

The previous physical screens and P1 comparisons used a CBH-slot projection,
including format-private tags. They remain valid *within their own paired
experiments* but must not be combined with P0's normalized 2CBH source as if
the corpus and game IDs were identical. The new native_seal directly consumes
P0 stream_projected_games, hashes the canonical JSONL representation and source
mapping while streaming, and rejects a smoke digest mismatch before publication.
Its seal timing includes canonical hashing, not a pure backend import timing.
The packed store now delegates validation and PGN interchange to P0 and passes
9 local tests including complete annotated PGN subset and the shared semantic
fixture. Unknown result/entity-ID and unsupported PGN syntax remain explicit
errors per P0's writer/parser. Full lossless native ChessBase annotation import
remains unimplemented.

Run 47194229464 passed native P1 and P3 integration. Run 47194229407 failed
on Vortex u16/i64 comparison and two pip downloads; no indexed metadata
ranking was produced. This change uses explicit Vortex typed literals,
shared Arrow vectorized sorting, and pip retry/timeout policy. New CI must
confirm the fixes. P2 plan_screen implements the actual-result and timed-result
protocol for storage-only retrieval/metadata queries; position cases report
unsupported until composed with P3. The new P2 registry compares packed
read strategies, not the final SQLite selection gate.

Scale jobs use the verified 3,410,497-game native tier with shortlisted
layouts and release SQLite/LMDB comparison, delete only disposable runner
payloads after recording checksums, and retain evidence. No 10M real-game
fixture is available in the pinned manifest. Cross-platform Unix builds/tests
are included; Windows publication remains explicitly unsupported.

## Canonical results and lifecycle follow-up

Run 47200970444 passed the shared plan including independent full/timed
digest checks and full PGN roundtrips (6,572 expanded + 3,778 CTG coverage
records; 412,091 total plies including alternatives). Five paired runs of
packed legacy vs buffered show 3.39x median full fixed-ID vector retrieval,
2.80x complex first page with total, 2.74x deep page. Random retrieval p95
median ratio 0.94x; investigate tail variance before selection.
Run 47200970443 passed all native comparisons on P0's normalized 2CBH
canonical projection and P3 join. At 100k, SQLite/LMDB random game medians
5.85/0.94 us, batch-100 705.53/149.17 us, bytes 35,352,576/37,130,240.
Redb and DuckDB results are retained too. Packed baseline now buffered.
Run 47200970153 passed macOS, Linux x86-64/ARM64, synthetic physical and
block-size screens, and both native physical screens; indexed metadata
residual text failed with Arrow string_view take kernel error. Partial
reports are labeled; no complete metadata ranking. The residual mask now
filters only numeric output columns after evaluating string predicates.

Manifest v2 requires a shared reader lease; explicit reclaim obtains
publisher + exclusive reader lease, verifies active records and checks
active manifest durability before deleting only known retired/orphan
segment file sets. v1 remains readable but not reclaimable. Benchmark
Python readers operate on exclusive disposable fixtures and must not be
used concurrently with maintenance. No automatic GC, no Windows publication,
no external mutation or network-filesystem locking claim. Local 12 active
tests passed; ENOSPC test is conditional and must run on isolated Linux
CI filesystem. New exact physical move dictionary retains every game ID,
start, header and annotation and measures actual net space (including
references/offsets); not logical deduplication or a production format.
The P3 join is updated to 40e6d2a; a real canonical P2+P3 paired test checks
full and timed outputs against P0 independent plan, with both index modes
on identical sealed storage. New CI still required.

## Completed native standard and composed gates

- Run 47201016732: all four native engines passed the 1M canonical corpus.
  Full raw samples and resource evidence in canonical-standard/.
- Run 47203273173: actual sealed storage + P3 index passed independent
  full and timed digests; 5 pairs x 30 samples, in composed/.
- Run 47203273499: both native corpus jobs passed exact 8-query metadata
  comparison and physical dictionary experiment. Linux x86-64/ARM64
  jobs passed, including isolated ENOSPC on x86-64. macOS final job
  queued at evidence capture (previous macOS revision passed).
  New complete reports in metadata-complete-smoke/ and -rich/.
- P1 now supplies native read-only opens and secondary indexes.
  P2 removed its temporary adapter, pins 6dd1d03 and retains older
  evidence with its original provenance. Updated startup measurements
  and fixed-index SQLite/LMDB pair are newly implemented, not verified.
  See ../decision-shortlist.md for the decision and remaining gates.

- Run 47201008721: verified scale physical screen; canonical-scale/
  includes complete physical evidence and explicitly partial metadata
  evidence. Scale rerun supports metadata-only mode to avoid repeating
  the already validated 3.41M physical screen.

## Fixed-index storage isolation and portable reader

- Run 47205831947 fixed-index-storage passed; see fixed-index/.
  Identical P3 Hybrid indexes, independent full/timed oracle digests.
  Native P1 indexed smoke passed; see p1-indexed-smoke/.
  Rich-tier job still executing at capture.
- Run 47205832146 passed Linux publication and Windows read-only fixture
  verification. Windows writes explicitly unsupported.
- repeated-smoke/result.json is a local debug 256x4 correctness probe,
  not a performance ranking. Native annotated/10M stress/CBVault direct
  retrieval examples added, their hosted qualification is pending.

- Run 47205831947 rich native indexed storage fully passed; see
  p1-indexed-rich/. Run 47207031985 actual native annotated smoke
  passed CBH and 2CBH identical full canonical/tree digests;
  see annotated-smoke/. P0's independent persistent index CI
  47205034523 passed both tiers. P2 uses that evidence by reference.

- 47205830646 scale metadata rerun passed all 8 queries; scale-metadata/.
- 47207089443 native rich annotation passed both formats; annotated-rich/.
- 47207094868 ten-million repeated record capacity passed; repeated-10m/.
- 47207100599 direct CBVault random mainline read passed; cbvault-smoke/.
- 47207031688 and 47208057613 integration build failed because prepare.py
  appended dependencies after a new example table; corrected and
  cargo metadata checked. No new compaction/SQLite typed result yet.

- 47210603649 OCGDB external exchange passed five pairs and all
  common move/result digests; ocgdb-exchange/.
- 47210603106 bounded top-k, fair indexed prefix and full physical
  screens passed smoke/rich; topk-smoke/, topk-rich/.
- 47210603004 compacted native smoke and fixed-index/P3 tests passed;
  compact-smoke/; rich job was not complete at capture.

- 47210603004 rich native compaction completed successfully;
  compact-rich/. All native timed digests matched.
- 47211694538 optional v3 compressed annotations passed canonical
  rich qualification; annotation-compression/. 89.4% smaller
  complete footprint, latency tradeoff retained in raw samples.
- 47211696401, 47211696650, 47211696447, 47211696300 and
  47211696443 completed successfully on bc105db.

- 47213595967 split native metadata comparison passed both
  smoke/rich; split-smoke/ and split-rich/ retain relevant native
  arms, resources, environment and source identity. All native
  timed digests matched. 47213596206 correctness and 47213595994
  immutable screens passed. Lean split projection follow-up pending.

- 47215599801 lean metadata qualification passed smoke/rich;
  lean-smoke/ and lean-rich/ retain comparative native arms.
  Isolated game + metadata footprint now smaller than typed SQLite.
  47215601242 correctness passed. Scale rerun 47215657454 queued.

- 47217790755 direct bulk construction passed smoke/rich;
  direct-smoke/, direct-rich/ preserve same-runner comparisons.
- 47215657454 scale native metadata job passed;
  scale-metadata-topk/ contains corrected baseline and bounded rank
  evidence. Overall workflow non-success due to cancelled macOS
  packed job, unrelated to native scale job.
