# PlyByte 0.1.x developer-preview performance evidence

All sizes are decimal MB, actual compacted files including structural
overhead. Annotation-rich 100k and ordinary 1M are different distributions.
CBH and 2CBH include registered companion files; index coverage is not
assumed equivalent. Exact source trees and canonical PGN hashes agree,
as do the full typed record and representative query hashes of the
native presets. Raw evidence: run 47346489870. See the accompanying JSON
for writable allocated sizes and full per-table breakdown.

| Games | CBH | 2CBH | Compact | Personal | Opening-only | Reference |
|---:|---:|---:|---:|---:|---:|---:|
| 25,000 | 9.48 | 45.73 | 10.46 | 27.94 | 10.56 | 104.41 |
| 100,000 | 90.73 | 180.64 | 149.99 | 220.68 | 150.24 | 1083.13 |
| 1,000,000 | 343.83 | 976.65 | 388.52 | 1119.77 | 388.80 | 4633.91 |

## Durable fresh import and warm public queries

Median of three queries after export and compaction, not cold-cache
measurements. Peak RSS includes mapped pages; not a heap measurement.
Exact initial-position and fragment Pd4 return counted first pages,
opening aggregates first mainline occurrences, metadata is either-player
prefix A. Source-format decode RSS is in JSON; source validation is not
an equivalent search/import benchmark.

| Games | Profile | Import s | Games/s | Peak RSS MiB | Compact s | Exact ms | Opening ms | Metadata ms | Fragment ms |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 25,000 | compact | 2.99 | 8361 | 57.9 | 0.05 | 87.323 | 88.790 | 28.850 | 73.494 |
| 25,000 | personal | 9.27 | 2698 | 81.9 | 0.11 | 86.611 | 89.777 | 5.311 | 59.498 |
| 25,000 | reference | 74.46 | 336 | 242.9 | 0.52 | 0.086 | 0.006 | 5.865 | 59.548 |
| 100,000 | compact | 24.25 | 4124 | 307.4 | 0.10 | 857.649 | 858.548 | 102.436 | 283.540 |
| 100,000 | personal | 37.90 | 2639 | 394.9 | 0.12 | 862.514 | 870.343 | 18.922 | 245.656 |
| 100,000 | reference | 390.94 | 256 | 1512.0 | 3.49 | 0.157 | 0.007 | 23.396 | 250.623 |
| 1,000,000 | compact | 93.26 | 10723 | 1247.3 | 0.21 | 3372.671 | 3405.120 | 1196.890 | 2899.853 |
| 1,000,000 | personal | 228.22 | 4382 | 1960.8 | 3.40 | 3376.226 | 3446.500 | 222.814 | 2134.415 |
| 1,000,000 | reference | 2984.57 | 335 | 5507.0 | 19.78 | 0.247 | 0.007 | 274.812 | 2142.471 |

## Live named-table footprint, 1M Reference

Actual named-tree page counts, not logical payloads. The allocated
writable file also contains retained and free pages.

| Component | MB |
|---|---:|
| annotations | 20.689 |
| entity-names | 5.648 |
| fragment-summary | 192.279 |
| headers | 76.456 |
| meta | 0.004 |
| moves | 162.337 |
| position-index | 3514.139 |
| record-facts | 108.847 |
| secondary | 538.976 |
| variation-moves | 14.524 |
| Total named table pages | 4633.899 |

The exact postings and their attached opening aggregates occupy the same
position-index table. Their physical pages cannot be independently
attributed by subtracting unrelated files. The new production
opening-only profile measures the independent accelerator in the meta
table with no postings; 101 predetermined positions (initial, all
legal first moves, all replies to e4/d4/c4/Nf3). Not the previous
7.55 MB standalone feasibility cache. Isolated metadata-only and
summary-only builds at 25k and one paired fresh/staged trial are reported below.

## Staged indexing and reliability

100k staged 150.099 s versus fresh 390.94 s; 1M staged 1063.601 s
versus fresh 2984.574 s (run 47557131717). The 2.60x and 2.81x ratios
compare separate hosted jobs, not randomized paired trials. Logical
record and query hashes are identical.

Corrected multiprocess run 47558289284: median/p95 durable commits
5.877/11.907 ms (25k) and 2.503/5.778 ms (100k); 96 mixed batch/edit/delete
commits, not single uncontented edits. Million-game individual durable
mutation evidence remains under durable-edits-47275238307. No stable
format or release claim.


## Production opening-only profile (corrected fixture)

All record and query hashes match the archived baseline. Selected
unfiltered positions use complete-tree aggregates; other queries
fall back to replay. Exactly 101 explicitly selected positions.

| Games | Compact MB | Opening-only MB | Added bytes | Build cache s | Compact opening ms | Cached opening ms | Opening-only peak RSS MiB |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 25,000 | 10.457088 | 10.555392 | 98,304 | 0.602 | 88.053589 | 0.023465 | 18.7 |
| 100,000 | 149.991424 | 150.237184 | 245,760 | 6.498 | 921.156022 | 0.025888 | 152.5 |
| 1,000,000 | 388.517888 | 388.800512 | 282,624 | 30.068 | 4875.552499 | 0.026890 | 385.3 |

The opening-only process RSS covers opening construction, export,
compaction and queries, not a pure cache heap bound. Full per-profile
timings are in the JSON. The cache does not accelerate exact membership
or arbitrary metadata filters.

## Isolated index construction and paired 25k trial

Same runner, same source and logical/query hashes (47573602910).


| Stage | Seconds | Marginal compacted bytes |
|---|---:|---:|
| metadata | 0.330 | 12,652,544 |
| summaries | 1.032 | 4,829,184 |
| opening | 0.602 | 98,304 |

Staged Compact + Reference: 11.930 s; fresh Reference: 46.595 s; 3.91x. Both compacted Reference files are identical in size and preserve identical record and query hashes. This is one paired trial, not a randomized repeated benchmark. Timing excludes intermediate export, compaction and query measurements.

All three opening-only jobs passed (47573602910). The million-game physical cache adds 282,624 bytes, with a 30.068 s construction time and 0.026890 ms median warm initial aggregate. This is measured selected-key coverage, not comprehensive opening coverage.
