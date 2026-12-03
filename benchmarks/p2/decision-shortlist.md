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
