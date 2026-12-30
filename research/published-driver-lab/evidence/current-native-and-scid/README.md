# Verified interim actual release comparisons

Native real-source run 52600657828, three actual corpus sizes complete, no logical or query output mismatches. Official SCID run 52600842032, projected 24,813 and 100,000 actual records complete, all independently specified first-25 ordered ordinal and count outputs match. 10M and portable runs remain incomplete, no result stated. Verified 5 downloaded ZIP SHA-256 digests against hosted artifact metadata, 127 inner hashes, 265 raw query cells and 3,975 raw measured timings.

## Native 1M, same host, warm query medians

| Workflow | CBH | 2CBH | PlyByte Balanced |
|---|---:|---:|---:|
| Counted first 25 ID page | 16.12551ms | 20.36487ms | 0.00218ms |
| Exact e4 position | 226.28570ms | 323.76442ms | 0.04433ms |
| White Elo ≥2500 and e4 | 35.02942ms | 42.96390ms | 3.16376ms |
| Ordinary e4 opening aggregate + rows | 6503.09159ms | 6048.01195ms | 1231.12896ms |
| 32 spread-game mainline read + digest | 0.29591ms | 0.37460ms | 0.12879ms |
| All 1M owned typed game mainline decode + digest | 11.244s | 13.280s | 4.182s |
| Either-player name contains "smith" | 34.72890ms | 33.62190ms | 991.11362ms |
| Uncounted first 25 ID page | 0.00187ms | 0.00217ms | 0.01297ms |

Balanced wins in exactly 12 of 15 matched query workflows against both CBH and 2CBH at every native size (25K, 100K, 1M). Three losses: name contains, absent name contains, uncounted page. All output parity is exact canonical mainline start/word digest, query counts and first IDs mapped to source ordinal; no blanket annotation preservation claim. The ID-only page is not a full header row or GUI latency. The catalogue needed for independent source ID mapping is separately timed (~494ms Balanced, 105–112ms CBVault at 1M); first counted page on fresh handle before catalogue is CBH18.627ms, 2CBH27.310ms, Balanced0.014ms. OS page cache uncontrolled.

Native stored file total at 1M: CBH323.2MiB, 2CBH936.1MiB, Compact389.3MiB, Balanced636.4MiB, Extended849.8MiB. Entire process peak RSS 319.1,895.4,426.2,905.6,5440.1 MiB respectively includes import/profile build/open, not steady-state. Separate old-graph typed staging to new graph: 6.70GB JSONL,30.405s decode/serialize/flush,3.474s additional fsync, source coverage incomplete (1,352,460 items unrepresented). New Balanced imports43.143s plus63.899s separate profile build. Not a direct 0.10 native conversion measurement.

## Official SCID, projected 100K

Balanced e4 0.023464ms vs SCID2.472504ms; exact event 0.004818ms vs1.302802ms; root 0.001774ms vs0.210088ms. Official SCID all counted page is faster (0.000158ms vs0.001635ms). ScidVault 0.3.1 typed contract also separately measured on official SI5; do not conflate it with native upstream SCID. Projection normalizes event/round and omits annotations/variations; independently verified python-chess legal mainlines and defined unique occurrence scope.

Raw receipts and exact versions in the associated directories.

## Additional completed receipts (actual 10M, portable and official SCID)

- 52600842032: all three official SCID native runs passed. The 1M input projected 994,676 standard games, excluding 3,840 empty and 1,484 incompatible position-occurrence cases to enforce equal semantics. Exact count and first 25 ordinal IDs for all four filtered queries and every engine. Balanced warm medians: all 0.001300 ms versus official SCID 0.000120 ms; event 0.004630 versus 11.179545 ms; root 0.001337 versus 1.875268 ms; e4 0.028864 versus 24.519512 ms. No claim of complete annotated-record equivalence. SCID5 physical 129,752,757 bytes, Balanced 492,568,576 bytes; import (11.936 s versus 17.109 s + 42.047 s separate Balanced index build) is not a win. Scoped native count microbenchmark also favors official SCID.
- 52600657828 portable smoke/rich: exact output parity. At 100K games, Balanced wins many indexed queries and owned full-read; PgnVault resident wins ordinary e4 opening aggregation and name substring; ScidVault also wins name substring, and SI4 storage/import is smaller/faster. Full raw receipt and explicit alternatives retained.
- 52600451518 actual 10M pinned Lichess: PgnVault streaming admitted and replayed 10,000,000 games/672,654,509 plies, canonical write+readback exact mainline SHA256 831faca2e3c9165122c28c6e8e44c0e1da6e01795a4e640a87ab3a52ba09d513. Read+digest 72.116 s, canonical hash sink 50.990 s, file write+flush 126.991 s + fsync 2.072 s, HWM 5,932 KiB. Balanced and Compact durable imports/profile/reopen completed 10M but default prepared opening query hit typed ResourceLimit; these are not full benchmark passes. SI4 creation rejected this real input with ResourceLimit; a separate exact site-name-capacity census and official SI5 read lane are in progress. Resident PGN attempt failed with no final artifacts; cause not yet verified. No comparative 10M victory claim until matching successful outputs.

## Current CBVault 0.10.0, direct native imports (52614099992, all 3 green)

All locked registry crates match their published hashes. Both native CBH/2CBH source families read by CBVault0.10.0 and all three actual published PlyByte0.4.0 profiles imported directly from 2CBH via the qualified standalone CLI typed sink. No intermediate PGN/JSONL. Across 25K/100K/1M: 225 query-arm cells exact outputs, 3,375 observations, exact start+mainline digest; all 15 canonical PGN projections complete, byte-identical across each corpus's five arms. This proves the common typed Game projection, not every native supplemental attribute. 12/15 Balanced median wins vs each format at every size, with three losses for all count-free first-page and two name-contains cases.

1M same runner (ms except specified):
| Lane | CBH | 2CBH | PlyByte Balanced |
| --- | ---: | ---: | ---: |
| Counted first 25 IDs | 15.218337 | 20.275487 | 0.002044 |
| Exact e4 position | 213.031755 | 285.373656 | 0.042860 |
| White Elo≥2500 and e4 | 32.218132 | 42.281721 | 3.203361 |
| Ordinary e4 opening aggregate | 6583.784360 | 6072.301063 | 1205.245479 |
| Prepared e4 page | 20.099088 | 42.932777 | 0.002735 |
| Full owned game mainline decode+digest (s) | 11.137 | 13.054 | 4.132 |
| 32 spread owned-game reads | 0.283170 | 0.384069 | 0.125815 |
| Canonical projected PGN write+flush (s) | 18.983 | 21.233 | 11.682 |
| Name contains, existing | 36.627125 | 32.987363 | 995.249839 |
| Name contains, absent | 34.539848 | 33.622753 | 970.856813 |
| Count-free first page | 0.001914 | 0.001984 | 0.013264 |

Stored physical bytes 338,907,016 / 981,575,968 / 667,357,184 respectively (Compact 408,195,072; Extended 891,027,456). Whole-process HWM includes all measured phases (CBH 625,588 KiB, 2CBH 1,803,484 KiB, Balanced incl source import/profile/export 1,296,372 KiB). Conversion investment Balanced 31.864 s direct import + 64.766 s profile build. These are one-run same-host practical metrics, not guarantees for all data. The 0.9.1 staged matrix remains historical and separate; do not compare timing across hosted runs as an upgrade claim.

## Terminal scale dispositions (no victory claim)

Original actual 10M run 52600451518 ended 1/7 successful. PGN disk sidecar built, opened, and admitted 10M catalogue entries; default prepared opening returned typed ResourceLimit after ordinary query work, before full digest was emitted (61m27s HWM377,392 KiB). Balanced and Compact fail at the same prepared admission. Extended process was terminated (exit143, SIGTERM); no phase artifact persisted. Resident job failed without any retrievable logs or artifact: unknown cause. This does not establish OOM for either one.

Original portable 1M run 52600657828 ended 5/6: three native sizes and two lower portable sizes succeed. In standard portable, PGN stream, resident, disk each completed and produced receipts; SI4 creation returned ResourceLimit immediately at export, preventing subsequent profile arms. Individual successful arm results are retained, not mislabeled as the completed paired benchmark.

Actual 10M pinned corpus SI4 census: 524,288 unique simple Site URLs in first 524,288 games exceed SI4 maximum 524,287 distinct names. No normalization or data removal. Official SCID5 import independently succeeded with exactly 10,000,000 records in 120.952 seconds (HWM1,747,236 KiB), but ScidVault0.3.1 default read-only open immediately returned ResourceLimit; no logical parity yet. The published explicit diagnostic capacity policy is separately benchmarked with limits disclosed, never presented as ordinary default behavior. Reproducible followups preserve default rejection and do not change released runtime budgets. Lower 1M same-host native profiles and official SI5/published driver will be compared only on verified equal outputs.

## Actual 10M Compact/Balanced ordinary and full replay success (partial run disposition)

Both follow-up workflows 52613160637 (Balanced) and 52614305635 (Compact) have complete checksum-verified ordinary query and all-record read checkpoint receipts. Both exactly equal independent PgnVault streaming full starting Board96/mainline digest 831faca2e3c9165122c28c6e8e44c0e1da6e01795a4e640a87ab3a52ba09d513, 10,000,000 records and 672,654,509 plies. Every one of 13 ordinary query outputs between the two profiles matches exactly, including complete opening continuation counts, first 25 ordered IDs and 32 spread record digest. Both prepared root/e4 reject with documented default limits (64 MiB retained,128 MiB working,16M matches). The only subsequent ordinary-run failure was canonical export with typed Cancelled; no output file is qualified. Published PlyByte0.4.0 native default read lease 120 s is the likely cause, as a single-snapshot export is subject to the linked lease cancellation. This is not a correctness failure in the already completed read scope. An explicit bounded read-only export diagnostic is separate from the default policy.

| Actual 10M real Lichess games (separate hosted runners, median of 3) | Compact | Balanced |
| --- | ---: | ---: |
| Stored bytes | 7,702,728,704 | 11,794,092,032 |
| Import (s) | 1037.637 | 1036.581 |
| Profile build (s) | ~0 | 643.703 |
| Full owned mainline decode + digest (s) | 62.374 | 47.103 |
| Counted first 25 IDs (ms) | 0.001232 | 0.001713 |
| e4 exact position (ms), 5,964,634 hits | 7326.298 | 0.482816 |
| Elo≥2500 + e4 (ms), 6704 hits | 1657.365 | 48.772 |
| Ordinary e4 opening (s) | 72.590 | 5.779 |
| Existing-name substring (s) | 17.557 | 14.057 |

No cross-host paired speed ratio or completed full export claim. Peak entire-process RSS: Compact 7,646,712 KiB, Balanced 11,679,364 KiB. 10M PGN disk and independently admitted SI5 remain in qualification. The current receipts have only three warm repetitions: pilot evidence, not robust p95.

## Verified final 10M ordinary and offline export, plus matched 1M SI5

Runs 52621914395, 52621914154, 52628093449 all passed. Independently verified the four actual 10M ordinary engines' entire start/mainline digest and 13 outputs per engine (52 cells, no mismatch). PgnVault streaming is a separate independent digest oracle and exact canonical writer comparator. Three repetitions, separate hosted runners; no paired ratio claim.

| 10M real actual | Compact | Balanced | ScidVault SI5 capacity | PgnVault disk |
| --- | ---: | ---: | ---: | ---: |
| stored GB (decimal) | 7.703 | 11.794 | 4.096 | 11.878 |
| complete owned mainline decode+digest (s) | 62.374 | 47.103 | 97.255 | 160.389 |
| all counted first25 page (ms) | .001232 | .001713 | 314.519 | 212.452 |
| exact e4 (ms) | 7326.298 | .482816 | 35131.834 | 108517.334 |
| Elo≥2500 + e4 (ms) | 1657.365 | 48.772 | 723.323 | 1034.013 |
| ordinary e4 opening (s) | 72.590 | 5.779 | 120.671 | 267.719 |
| name contains (s) | 17.557 | 14.057 | 2.740 | 92.252 |

All four default prepared-opening lanes hit documented resource bounds. SCID5 official import succeeded; ScidVault default open rejects 10M, the explicitly published capacity policy admits it (1 GiB individual index/name/span bounds, 32M name spans). Exact SI4 source cannot store its distinct Site strings. Extended and resident PGN at 10M unqualified. No 10M CBH/2CBH result (no matching authorized public corpus). Full Compact strict canonical export under explicit 900-second offline read-only lease: 141.888s write+flush, .746s fsync, 9,137,271,702 bytes SHA256 761d5c927177c1102d54123f4f4221dec985d991bf74aac91c961b2c99a1357a **byte-identical** to independent PgnVault streaming. Full readback digest equal. Default 120-second lease previously canceled; not changed.

Independent matched 1M actual Lichess same-host SI5 capacity-policy lane with all three PlyByte profiles, 15 query repetitions each, exact all 60 query-arm cells and complete mainline digest. Balanced lower median on 13/15 versus ScidVault, two name-contains losses. Exact e4 .0235 vs 2251.579ms, ordinary e4 opening 587.567 vs7474.341ms, full owned decode 3.972 vs6.109s. ScidVault actual default 1M admission decision recorded in raw receipt. SI5 412,025,349 physical bytes versus Balanced1,177,567,232. Do not conflate these ScidVault driver metrics with earlier official SCID native C++ query results.
