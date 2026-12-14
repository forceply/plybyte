# Qualify distinct native acceleration profiles before deciding retention

Status: owner-authorized research and implementation, not an ADR or API freeze.
Complements compact-native-index-and-replay and preserves existing gates.

The owner accepted investigating Compact and Full as genuinely viable
alternatives to Adaptive. Chess databases are predominantly read-heavy,
even for frequent writers. Optimize normal user experience for reading,
not write throughput. Compact's write advantage is a niche benefit:
transfer, copying, storage-limited archives, conversion, staging and
bulk construction. Measure transfer bytes and time to ready-to-search
(including local index construction) as well as read/write costs.
A faster import alone does not justify a default or a separate preset.

One native .pb logical format and authoritative data; stable IDs, LMDB
1.0.3, Board96/moves2 and ChessDB semantics. Optional acceleration
capabilities, independently versioned; no loss of metadata, annotations,
variations or evidence, no semantic engine fork or silent migration.
ADR only after research and retention decision. Names are provisional.

## Work packages

- C1 Compact Next: bounded sequential header/move join, sparse seek
  fallback, borrowed facts reuse, eliminate redundant header and
  variation reads. First candidate implemented; compare replay,
  current native, prior ordered and new candidate, full page/resume
  parity, selective metadata, rich typed facts and sparse IDs.
- C2 Compact read performance and transfer Pareto: integrate qualified
  upstream replay/execution improvements; compare equivalent SCID
  workloads, one/four workers, actual file size, transfer/copy,
  local accelerator rebuild and time to first usable query.
- F1 Full Next: improve lossless exact occurrence blocks and aggregate
  projections, reuse prior singleton packing evidence. Avoid decoding
  complete statistics maps for count-only queries; preserve validation
  and measure actual improvement. Investigate compressed aggregate
  counters and shared keys, with raw row roundtrip and LMDB page costs.
- F2 Share the appropriate Adaptive metadata, hot rows and material
  bounds. Do not maintain duplicate representations without measured
  benefit. Preserve complete occurrences, branch paths, next moves,
  finite windows and witness semantics.
- F3 Compare optimized Full against legacy Reference and Adaptive for
  intensive read workloads: repeated exact searches, dense and rare
  positions, complete witnesses, analytical combinations, deep
  pagination, statistics and metadata intersections. Include build,
  storage and mutations as costs, not the primary optimization target.

## Retention criteria

Adaptive remains the default candidate after current qualification.
Compact must materially improve unindexed reads and demonstrate a
useful transfer/storage/staging advantage versus Adaptive, considering
subsequent index build costs. Full must substantially outperform
Adaptive on representative intensive read workloads at a defensible
additional space/build cost. Neither is retained merely for historic
compatibility or a small speed difference. Personal is a compatibility
control, not a presumed retained preset. Use same-runner matched corpus,
A/A2/B controls and at least 30 timing samples for decisive comparisons;
report median/p95, actual physical bytes and correctness. Decide which
presets survive only after measured results and owner review. Do not
invent numeric thresholds to preselect the winner.
