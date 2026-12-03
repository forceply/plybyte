# P2 research decision shortlist (not production selection)

Evidence through P2 b47f08c, P1 726f0d1, P3 40e6d2a, P0 canonical
native-mainline-v1. All comparisons are scoped to their recorded fixture
and runner. No production format has been adopted.

## Strongest evidence

- 1M games/66,636,922 plies, 2CBH normalized source, canonical digest
  dfd9776b7bd00daa69af68601f31ca3259a058b30437411ed678eaca4a47031a.
  Native P1 PBX2 SQLite vs LMDB: 3.79 vs 0.89 us random game; 516.30 vs
  129.33 us batch100; 481.09 vs 279.48 ms unindexed combined metadata;
  932.26 vs 700.98 ms stream; 356,397,056 vs 374,644,736 bytes.
  Read-only LMDB is the leading retrieval hypothesis, with 5.1% extra bytes
  before indexes. Redb is ~3x SQLite size and cannot natively open read-only
  in v2.6. DuckDB is smaller but extremely slow at this BLOB retrieval
  workload; this is not En Croissant/AIX's actual layout.
- 100k exact metadata sidecars: Vortex 821,468 bytes vs indexed SQLite
  22,020,096 and raw Arrow 9,406,978. Vortex medium exact total / first
  page 1.00 ms vs SQLite 3.45 ms; text 1.07 vs 13.80 ms; broad sorted
  first page 1.96 vs 0.78 ms; highly selective player/site 1.02 vs 0.32
  ms. All eight queries passed, including native Vortex pushdown and
  residual text. Python/Arrow screen only, not Rust backend integration.
  Vortex remains a compact immutable metadata candidate, not the sole
  query architecture. Native P1 secondary keys provide a separate
  path to evaluate with same logical queries and exact rechecking.
- Physical move dictionary: 678 duplicate payloads in 100k games;
  4,586 raw bytes saved but 789,990 bytes net overhead. Drop this
  particular whole-mainline dictionary layout from finalists. P1
  duplicate game detection is a different feature; do not delete games
  simply because they share a move sequence.
- P3 Adaptive vs Hybrid on identical packed storage, 25k actual games:
  Hybrid common-position first page 0.155 vs 0.129 ms; sampled position
  0.0095 vs 0.0049 ms. Filtered opening 1.02 vs 63.75 ms, cached
  aggregate 0.15 us vs 63.65 ms. Payload estimate (keys, postings,
  metadata and cached aggregates) ~37.65 MB vs ~81.91 MB. These are
  in-memory estimates, not persisted footprint. Index point-query
  regressions fail the proposed tail/latency tolerance; optimize or
  choose different modes per measured workload. Cached results are
  deliberately precomputed and their construction/storage is separate.
- Annotated special PGN roundtrips, shared oracle, native integration
  and Unix publication/reader-lease/ENOSPC tests passed in CI.
  Windows read-only verification is a separate portable fixture
  qualification, not Windows crash-safe publication.

- 3.41M canonical 2CBH games / 227,472,245 plies. SHA-256
  7d7a8187fa9a98e8403adae7c966cd8bc6b1467a34a221b4001a1e1136b2ae8b.
  Raw Arrow 2,003,124,370 bytes, Vortex 836,842,316, hybrid-zstd
  647,843,194, packed 1,737,411,488. All physical layouts passed
  full byte digest and exact filter IDs. Logical random-game Python
  median 48.88/205.49/494.11 us respectively; do not compare these
  directly with native Rust timings. Seal including canonical hashing
  82.11s, full verify 49.19s. Old revision failed text metadata; retain
  partial report, re-run only metadata with fixed residual selection.

## Next gate / limitations

Run native P1 6dd1d03 read-only APIs directly (no copied adapters) with
and without its actual transactional secondary keys. Record 30 process-
cold open+first-header samples (filesystem warm, no OS cache eviction).
Compare SQLite and LMDB holding the exact same P3 Hybrid index fixed;
independently verify full and timed query digests. These are new
experiments and do not yet have evidence at the time of writing.
No geometric mean or final 1.5x claim until equivalent indexed baseline,
position/filtered aggregates, startup, p95, combined total footprint and
peak build/scratch are verified. The 3.41M real corpus physical screen passed; scale metadata is pending correction. A 10M distinct real corpus is unavailable. No native annotations
or proprietary BlindBase/ChessBase data in public CI. Competitor source
review is not a direct matched benchmark. Windows publication remains
unsupported and must fail before creating/modifying the destination.

Recommended experimental finalist: LMDB game payloads + independently
selected position/metadata index, retain indexed SQLite baseline. Keep
Vortex metadata prototype as compact cold/reference option pending native
Rust integration and end-to-end measured gains. Packed reader is still
useful as a correctness and portable exchange control. Do not choose a
production format or migrate BlindBase without owner and P0 approval.

## Fixed-index composition and native indexed follow-up

Run 47205831947 fixed-index-storage passed all full/timed oracle digests
on canonical smoke, five paired runs with 30 samples per case. Both arms
used the same P3 Hybrid (40e6d2a), P1 6dd1d03 PBX2 native read-only storage.
SQLite/LMDB common position page+count 167.86/45.42 us (3.70x paired
median speedup), sampled position 10.78/5.80 us (1.87x), filtered
aggregate 1.114/1.112 ms (~1x), cached aggregate 0.167/0.165 us (~1x).
p95 common 195.65/70.82 us and sampled 11.25/6.56 us. Index payload
estimates identical; storage bytes 8,921,088/9,433,088. These comparisons
isolate storage, not index selection. Aggregate speedup is not attributable
to LMDB. The index remains memory-resident here.

Native indexed smoke in the same workflow: SQLite+idx/LMDB+idx exact
player 25.26/6.73 us, complex filter 4.78/1.48 ms, process-cold open +
first header + handle close 240.62/67.12 us. These engine startup samples
exclude process launch and OS cache clearing; process wall time is also
retained. Indexed SQLite/LMDB bytes 15,699,968/33,087,488 (2.11x), so
the current all-secondary-key LMDB configuration fails the 1.25x
footprint gate. Unindexed LMDB remains a finalist; avoid duplicating
P3 metadata without measuring a narrower index or standalone columnar
sidecar. Do not combine individual best results into an unmeasured
end-to-end weighted gate. Native indexed rich and scale metadata still
running at capture.

Windows portable reader workflow 47205832146 passed: the Unix-published
fixture has identical canonical digest under all three read strategies,
and unsupported mutating APIs reject before creating/modifying a root.
No Windows durable publication claim. The native annotation-aware path
now consumes P0 11c6ec1's shared CBVault PGN-expressible projection;
all-ply/count and full stored logical digests are checked independently
of mainline-only results. Real smoke/rich native qualification pending.
A new repeated 10M capacity test replays a verified canonical 100k
source 100 times with fresh IDs, bounded streaming and full digests;
the local 256x4 debug smoke passed. This is not 10M distinct games.
Direct CBVault retrieval screen compares the same owned player/event/site
names, Board96 and moves2 using upstream GameBuf vs packed logical game;
not a full application or indexed query benchmark. Pending CI evidence.

## Native rich and annotation follow-up

P2 run 47205831947 rich passed all native comparisons: indexed SQLite
62,099,456 bytes and LMDB 110,342,144 bytes (1.78x); random game
3.59/0.89 us, complex metadata 8.61/3.27 ms, exact player 1.28/0.37 ms.
Full timed digest identical. Unindexed LMDB remains 37,130,240 bytes.
The next comparison consumes P1 5b5448a directly: typed-SQL sqlite-native,
real native batched reads, ANALYZE, and actual native compact copies/VACUUM
on fresh disposable datasets. It checks all native SQL filtered IDs
against an independent full scan before timing ID-ordered pages; year
ordering still requires common semantic re-ranking. The compact LMDB
copy excludes its original source file from final footprint but records
both files' scratch footprint. This is new, pending qualification.

P2 run 47207031985: 25k annotated native CBH/2CBH each passed; 1,710,550
all plies, 6,972 comments, 10,930 NAGs. Both complete canonical SHA-256
dead200810acc0a6051eebcbc67c89a5b0dd94bebd75ec8bf11d834172f91755,
normalized tree SHA-256
53031d2ee00c69289d7f86a64469499342247f7cbc59087c68509f0919a7e7e9.
Only PGN-expressible annotations; no claim about raw native data.

P0 independently completed persistent-index qualification
(run 47205034523, canonical rich). LMDB persisted Hybrid vs the
registered in-memory control: 2.07x common-position page and 1.98x
deep-page median paired speedups. Redb persistent common page 0.88x.
These are P0's fixed-storage index-axis measurements, not P2's
storage-axis results or an overall architecture speedup. P0 owns
persistent combined selection; avoid duplicate builds or conflating
the two studies.
