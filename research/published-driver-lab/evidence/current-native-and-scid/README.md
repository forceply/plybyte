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
