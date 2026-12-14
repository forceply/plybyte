# PlyByte 0.3.0 — qualification and performance evidence

## Final native implementation

The production implementation at a2e924631f4fe0a6c4752b84762916b9a9f90cd3 passed six-platform staged archive rehearsal [49182723973](https://github.com/forceply/plybyte/actions/runs/49182723973). Its immediate predecessor bec7bf81238aff32149a3127271d57f60b663d94 passed correctness, prepared explorer, durability and benchmark laboratory (171 native workload correctness cells across smoke and rich). These are not the final live-registry archive receipts. The release branch replaces the staged CBVault checksums with the verified published 0.6.0 checksums and removes test runtime source overrides. The unpublished fixture generator remains test-only.

## Measured historical performance

- [47317198597](https://github.com/forceply/plybyte/actions/runs/47317198597): 25k automatic advanced planner compared with historical CBVault, four workers. Rare fragment 4.270 vs 42.851 ms; compound mirror 4.651 vs 54.703 ms; ending+position 5.244 vs 41.069 ms; initial fragment 4.624 vs 1.918 ms; strict-last-2 8.776 vs 5.153 ms. Different release revisions from the final 0.3.0 and 0.6.0 tags.
- [47317198480](https://github.com/forceply/plybyte/actions/runs/47317198480): million-game durable mutation, LMDB 1.0.3, 30 samples per operation: annotation 0.375 ms, header 0.723 ms, mainline 0.841 ms, variation 1.069 ms, rating 1.562 ms, insertion 2.205 ms, deletion 2.022 ms. These are earlier production-development receipts, not final version-to-version measurements.
- [47346489870](https://github.com/forceply/plybyte/actions/runs/47346489870): historical compacted sizes, million-game reference initial-position counted page 0.247 ms and cached aggregate 0.007 ms. See [detailed footprint and index build costs](native-preview-performance.md). The index footprint and initial construction are not included in these warm query timings.
- [49177699565](https://github.com/forceply/plybyte/actions/runs/49177699565): earlier integrated source dacc30d9, 64 paired opening cells, none adverse versus either engineering incumbent; nine inconclusive versus historical baseline. Root first-page reductions of 27.3–28.6% at 25k and 26.8–27.0% at 100k. See [integrated qualification](qualification/030-integrated/README.md).

## Historical pre-recovery competitive qualification (2026-12-14)

The native indexed recovery supersedes these engineering candidates.
See the [native competitive recovery report](qualification/030-native-competitive-recovery.md)
for current evidence and outstanding work. Preserve the following
historical negative results without retroactive changes.

All production correctness, durability, prepared explorer, historical benchmark laboratories and six-platform logo-inclusive package rehearsals passed. These results do not establish competitive leadership. The final paired opening suite [49194360519](https://github.com/forceply/plybyte/actions/runs/49194360519) had zero adverse timing flags across 64 cells (50 significantly faster, 14 inconclusive versus its earlier engineering baseline). That is not a cross-engine comparison.

### Published CBVault and ScidVault

[Run 49198254419](https://github.com/forceply/plybyte/actions/runs/49198254419), source a1736a87, passed all four jobs: 25K and 100K short synthetic records, classic and modern ChessBase families and corresponding SI4. Fifteen repetitions per arm, exact expected counts, first 25 ordered fixture ordinals and opening continuation counts. Counted pages in this suite additionally call the separate count API, so the absolute latencies should not be conflated with a single counted-page operation.

100K classic CBH / equivalent SI4, median ms:

| Workload | PlyByte Compact | PlyByte Reference | CBVault 0.6.0 | ScidVault 0.2.0 |
|---|---:|---:|---:|---:|
| Count + first page | 47.23786 | 46.50056 | 2.51145 | 1.82804 |
| White Elo >=2800 | 47.04438 | 46.86023 | 2.47239 | 4.19308 |
| Exact root | 95.13006 | 95.04372 | 13.23787 | 19.72985 |
| Ordinary opening sequence | 120.90391 | 120.97236 | 36.69779 | 30.79223 |
| Prepared sequence including preparation | 80.93549 | 80.96816 | 13.45847 | 11.73626 |

Reference construction includes 663.607 ms import and 2594.493 ms index creation in this job. Compact import was 676.465 ms. All 20 workload/profile comparison groups across both sizes and source families exhibited slower PlyByte Reference medians than both published external drivers. This is a synthetic workload result, not a claim about every chess query.

### Official SCID and Brett

[Corrected external suite 49198657190](https://github.com/forceply/plybyte/actions/runs/49198657190), source 65e67a9, all four jobs passed. Identical public synthetic PGN with eight short opening lines; each arm imported the corpus. The same SI5 database was opened by official SCID and ScidVault, with a separate SI4 job for Brett. Fifteen repetitions, exact expected counts and first 25 fixture ordinals. Warm counted-page timings below exclude import/index build and opening.

| Games | Workload | PlyByte Reference ms | Official SCID C++ ms | ScidVault ms |
|---:|---|---:|---:|---:|
| 25K | All | 2.744541 | 0.000134 | 0.613583 |
| 25K | Event | 5.304574 | 0.260857 | 0.163218 |
| 25K | Root | 8.548507 | 0.020920 | 7.688719 |
| 25K | After e4 | 18.191927 | 0.143349 | 8.251708 |
| 100K | All | 14.508866 | 0.000121 | 1.969123 |
| 100K | Event | 20.342074 | 0.608367 | 0.669457 |
| 100K | Root | 41.200820 | 0.084214 | 35.524514 |
| 100K | After e4 | 75.054318 | 0.292821 | 37.182758 |
| 1M | All | 116.427733 | 0.000131 | 25.112949 |
| 1M | Event | 198.217835 | 10.821675 | 6.727815 |
| 1M | Root | 350.325230 | 1.932558 | 285.341192 |
| 1M | After e4 | 709.289102 | 19.784027 | 302.601942 |

SCID's unfiltered result uses its native filter count and first 25 IDs without a full record scan. Its early-position search exploits its native search/filter representation; these synthetic standard-start games are intentionally favorable to early-position fast paths. Matching output does not imply equal validation. Brett's separate SI4 100K event posting comparison measured 0.000271 ms versus PlyByte Reference 27.739394 ms, official SCID 1.037869 ms, ScidVault 7.393031 ms. Brett uses its loaded metadata accelerator; construction/opening is separate.

### RuruChess

[Run 49198257373, successful Ruru arm](https://github.com/forceply/plybyte/actions/runs/49198257373), source a1736a87, 100K identical synthetic PGN games. Actual upstream GameDatabase and PositionIndex, bounded first 25 IDs plus total, unique root/e4 occurrences, 16-ply index. Median ms:

| Workload | PlyByte Reference | RuruChess |
|---|---:|---:|
| All | 11.351346 | 29.164556 |
| Event | 20.084329 | 2.877919 |
| Root | 34.911803 | 0.066535 |
| After e4 | 70.822728 | 0.047395 |

The indexed position-query gap is substantial. Ruru's bounded position index is not an unlimited exact-position oracle; the corpus and tested predicates match its coverage.

### Remaining evidence and engineering disposition

- En Croissant/Aix: its real upstream encoder built and imported 100K records, but the released extension targets DuckDB v2.0.0 whereas the pinned Rust binding embeds v1.5.6. Extension loading failed; no Aix query timings admitted.
- Realistic native-source comparisons [49198499910](https://github.com/forceply/plybyte/actions/runs/49198499910) and [49198660016](https://github.com/forceply/plybyte/actions/runs/49198660016): PGN export correctly rejected native-only facts requiring canonical export. No realistic comparator timings admitted. Fix the benchmark projection explicitly; do not weaken loss handling.
- Current private BlindBase BBDB/BBRB and licensed ChessBase application comparisons have not been run. Generic DuckDB/SQLite comparisons and CBVault file-reading measurements do not substitute for those applications.

The current canonical QueryPages path in plybyte-native routes to execute_query_page, which iterates the header table (including selected-name scans) rather than consistently using the already-built metadata/exact postings. This explains why the public Reference path does not demonstrate the historical indexed performance potential; the exact causal contributions still require profiling and a paired fix qualification. The chosen LMDB storage architecture is not reopened. Publication is held pending targeted remediation or explicit acceptance of the measured limitations. No universal fastest-database claim.

## Distribution

Six Rust packages and six native CLI distributions. The default facade uses published ChessDB 0.4.0, GigaChess 0.5.1 and optional CBVault 0.6.0. Python/npm packages are outside 0.3.0 scope. The public API and disk format remain pre-1.0; canonical JSONL backups recommended.
