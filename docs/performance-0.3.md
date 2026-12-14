# PlyByte 0.3.0 — qualification and performance evidence

## Final native implementation

The production implementation at a2e924631f4fe0a6c4752b84762916b9a9f90cd3 passed six-platform staged archive rehearsal [49182723973](https://github.com/forceply/plybyte/actions/runs/49182723973). Its immediate predecessor bec7bf81238aff32149a3127271d57f60b663d94 passed correctness, prepared explorer, durability and benchmark laboratory (171 native workload correctness cells across smoke and rich). These are not the final live-registry archive receipts. The release branch replaces the staged CBVault checksums with the verified published 0.6.0 checksums and removes test runtime source overrides. The unpublished fixture generator remains test-only.

## Measured historical performance

- [47317198597](https://github.com/forceply/plybyte/actions/runs/47317198597): 25k automatic advanced planner compared with historical CBVault, four workers. Rare fragment 4.270 vs 42.851 ms; compound mirror 4.651 vs 54.703 ms; ending+position 5.244 vs 41.069 ms; initial fragment 4.624 vs 1.918 ms; strict-last-2 8.776 vs 5.153 ms. Different release revisions from the final 0.3.0 and 0.6.0 tags.
- [47317198480](https://github.com/forceply/plybyte/actions/runs/47317198480): million-game durable mutation, LMDB 1.0.3, 30 samples per operation: annotation 0.375 ms, header 0.723 ms, mainline 0.841 ms, variation 1.069 ms, rating 1.562 ms, insertion 2.205 ms, deletion 2.022 ms. These are earlier production-development receipts, not final version-to-version measurements.
- [47346489870](https://github.com/forceply/plybyte/actions/runs/47346489870): historical compacted sizes, million-game reference initial-position counted page 0.247 ms and cached aggregate 0.007 ms. See [detailed footprint and index build costs](native-preview-performance.md). The index footprint and initial construction are not included in these warm query timings.
- [49177699565](https://github.com/forceply/plybyte/actions/runs/49177699565): earlier integrated source dacc30d9, 64 paired opening cells, none adverse versus either engineering incumbent; nine inconclusive versus historical baseline. Root first-page reductions of 27.3–28.6% at 25k and 26.8–27.0% at 100k. See [integrated qualification](qualification/030-integrated/README.md).

## Competitive scope

No universal fastest-database claim is made. Final matched output benchmarks against published CBVault 0.6.0, ScidVault 0.2.0/official SCID, current private BlindBase BBDB/BBRB and actual En Croissant/Aix remain separate from native correctness and archive qualification. Historical generic DuckDB/SQLite/redb/columnar experiments are not equivalent to En Croissant's chess database backend. The previous BlindBase debug application comparisons included transport and older production baselines; those are not final native engine timings.

Measure complete native sizes, import/index cost, preparation, warm query results, startup and durability separately. Compare only equivalent supported predicates, match exact ordered outputs, identify different validation and materialization scopes, and preserve raw unfavorable results. Do not reopen the selected storage architecture for this release.

## Distribution

Six Rust packages and six native CLI distributions. The default facade uses published ChessDB 0.4.0, GigaChess 0.5.1 and optional CBVault 0.6.0. Python/npm packages are outside 0.3.0 scope. The public API and disk format remain pre-1.0; canonical JSONL backups recommended.
