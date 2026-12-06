# Accepted practical native versus 0.1.0 internal preview

Original f3b60721e205c79c06a03563a09ba67d297d1cfd; qualified practical
a289b03439ba40f7846e9a75d4dae74e2f1e2f90; accepted integration df0364b.
Both use LMDB 1.0.3, Heed3 0.22.1, GigaChess Board96/moves2, 4 KiB pages
and identical logical game schema. Both package manifests currently
say 0.1.0. Practical 0.2 is a milestone, not a published version.

## Physical storage and opening coverage

Decimal MB compacted, no receipt accumulation, unchanged logical content.
0.1 baseline measured run 47346489870 and 47573602910. Practical
component comparison 47573639965 uses the same physical files; final
candidate direct 25k Reference verified in 47596336509. Do not equate
a component benchmark with a fresh full-final-candidate import.

| Records | Compact | Personal | Reference | Compact+101 opening keys |
|---:|---:|---:|---:|---:|
| 25k | 10.46 | 27.94 | 104.41 | 10.56 |
| 100k rich | 149.99 | 220.68 | 1083.13 | 150.24 |
| 1M | 388.52 | 1119.77 | 4633.91 | 388.80 |

Practical 25k final Reference 104407040 bytes matches baseline.
The practical search changes have no mandatory new index or codec.
New receipt metadata grows with committed idempotent requests;
Windows ownership sidecar is external. Explicit selected opening keys
remain caller-configurable (up to 4096), no new default or complete
opening index. Original 101-key cache covers 36/100 fixed exploration
queries; adaptive selection changes the registered keys without
rebuilding retained aggregates. In 100k rich reconfiguration, retain
8144.397 -> 1.557 ms, remove 8139.391 -> 1.797 ms, add
8143.086 -> 7649.976 ms, replace 7866.752 -> 7620.800 ms (paired
47592462990). These are full reconstruction versus reuse, not
ordinary query-time speedups.

Frequency experiment 14c6e10 only: 1024 keys selected by mainline depth
12, 2 MiB encoded payload limit, 92/100 trace coverage, 11.78x/11.73x
aggregate trace speedup vs fallback on 25k/100k. Payload 430680/833137
bytes, physical meta 774144/1581056 bytes. Full query identity matched.
Not in accepted candidate. Adoption needs real P7 exploration benefit,
bounded build/mutation/resource behavior, verified eviction and
old-writer fallback, six-platform installed/binding qualification,
explicit opt-in policy; no default change or private usage telemetry.
No million-game frequency claim. Narrow metadata saves 67% of secondary
pages but loses rating/ECO/OR speed, so not adopted.

## Search

Matched P3 component evidence (same native file, one worker, warm,
complete all-occurrence queries; 47582467271, not a fresh full
a289b03 benchmark). aa93b79 native baseline matches f3b60721 except
an opening benchmark example; hotpath source incorporated in a289b03.

| Query | 25k preview -> optimized ms | 100k rich preview -> optimized ms |
|---|---:|---:|
| Bb5 | 38.106 -> 21.822 | 215.836 -> 110.347 |
| Initial unrestricted | 149.672 -> 72.079 | 504.406 -> 251.232 |
| Rare | 9.145 -> 6.687 | 54.097 -> 37.573 |
| Horizontal mirror | 13.096 -> 8.843 | 75.064 -> 54.622 |
| Joker/exclude | 102.644 -> 58.845 | 344.849 -> 206.643 |

Variation follow-up (47583596538) compares prior hotpath -> optimized
tree replay: 25k 93.681 -> 24.465 ms, 100k 1566.865 -> 632.969 ms.
Do not multiply speedups across separate runs. 1M Personal count-free
first page (47573639965) initial 1621.204 -> 0.065 ms, rare
361.379 -> 0.375, horizontal mirror 445.166 -> 0.243, combined
mirrors/persistence 385.850 -> 2.935, selective metadata 57.297 -> 6.015.
These are bounded pages without exact count, never full-query speedup.
Counted queries still scan all eligible matches. Paired full identities,
first/all occurrences, pages and opening stats verified. Ordered
owned header batches offer modest gains (approximately 1-4% on large
requests); threshold 1024, no universal acceleration.

Direct final-source 25k Reference warm counted first page fragment
28.155 ms (mean of two per-run medians), compared with prior
59.548 ms preview observation; exact 0.104 vs 0.086 ms, opening
0.00794 vs 0.006 ms, metadata 5.610 vs 5.865 ms. Different runners,
not causal paired speedups. No claim of final full-source million
benchmark or cold latency qualification.

## Durable import and construction

0.1.0 already supports staged indexing. Paired 25k fresh Reference
46.595 s vs compact + staged 11.930 s (3.91x, single same-runner trial).
100k 390.940 -> 150.099 s and 1M 2984.574 -> 1063.601 s (separate
runs, 2.60x and 2.81x). These are workflow benefits, not newly earned
0.2 improvements. The latest staged-order experiment produced only
1.004x/1.040x combined Reference gains at 25k/100k; not adopted.
Direct practical candidate 25k fresh Reference median 21.904 s
(47596336509); original preview 74.46 s (separate runner, cannot claim
a causal 3.4x improvement). Practical import progress, bounded batches,
durable prefix and cancellation improve usability, not necessarily
throughput. No new bulk-import speedup claim.

## Public API

New ordered headers/visitor, transaction-scoped borrowed mainline and
variation views, durable batch import progress, idempotent commit and
read-only receipts, bounded count-free paging and stale cursor errors,
snapshot-bound capabilities, adaptive opening selection, projected
headers/metadata and improved replay under automatic planning.
Python/Node expose native receipts and explicit adaptive selection;
final npm helpers preserve unsigned 64-bit values with BigInt. Older
JSON transport remains experimental; no borrowed mapped data outside
read scope. Windows one owner only, no mixed live runtimes. Read
docs/blindbase-practical-native-handoff.md and the migration policy.
Exact source qualification and 21-file distribution manifest in
docs/practical-native-02-candidate.json.
