# PlyByte 0.3.0 native competitive recovery — 2026-12-14

Status: engineering qualification, not publication. The previous release
candidate and its negative results remain historical evidence; no storage
engine or public ChessDB contract was replaced.

## Exact native recovery

- 478656514474dc28b466719f27430dc769aaa10d: native metadata/exact posting
  execution, generation-bound domain proofs and native opening rows.
- 6c726621668fb14776db9f953dadab51b7999029: maintained root continuation
  aggregates and ordered native prepared-opening construction.
  Correctness 49221836636, prepared explorer 49221843913, durability
  49221847644 and published driver benchmark 49221840039 all passed.
- bfd066974d6709604c125054a4e0f1bf3e6a5e86: dense ID pages without an
  intermediate sort-key vector; snapshot-local cached count and domain.
  Sparse IDs retain native traversal. Cancellation and cursor bindings
  remain enforced. The preceding dense-page candidate failed an existing
  cancellation-polling test; corrected source retains polling before,
  during and after construction.

## Current published driver comparison

Run [49231506985](https://github.com/forceply/plybyte/actions/runs/49231506985),
exact source bfd066974d6709604c125054a4e0f1bf3e6a5e86: four jobs passed.
Reference has the lowest median of all three drivers in 20/20 workload
configurations (five workloads, two sizes, two source families).
Fifteen repetitions and exact oracle output checks. No claim of statistical
significance or universal superiority. Counted-page workloads also call
the independent count API; these are not single-operation external timings.

100K classic corpus, median milliseconds:

| Workload | PlyByte Compact | PlyByte Reference | CBVault 0.6.0 | ScidVault 0.2.0 |
|---|---:|---:|---:|---:|
| Count + page + count API | 0.002915 | 0.002044 | 2.483447 | 1.583149 |
| White Elo >=2800 | 65.952302 | 1.628994 | 2.350658 | 4.678553 |
| Exact root | 0.007094 | 0.004709 | 19.232775 | 32.401809 |
| Ordinary opening sequence | 0.025527 | 0.014868 | 64.973407 | 50.186198 |
| Prepared sequence including preparation | 8.576195 | 8.524906 | 21.899421 | 17.838058 |

Compact intentionally lacks Reference's metadata/exact indexes.
Root aggregates are special to certified standard starts; filtered and
other opening targets are not represented by these figures. Import,
index construction, storage and durable mutation costs remain distinct.

## Actual external engines

Run [49230467628](https://github.com/forceply/plybyte/actions/runs/49230467628)
source 0810ae24: En Croissant/Aix and RuruChess, 25K/100K, all four
jobs passed; Reference wins all 16 engine/workload comparisons.
En Croissant v0.16.2, Aix dev-13ea5fd, pinned DuckDB wrapper
4acbea84794582c4cd962ee971a3d7a5dcb72e39, DuckDB v2.0.0 shared
release library, actual extension and upstream encoder. This is backend
SQL, not full GUI latency. Two resolved Aix dependency locks had
identical SHA-256 45905dbdee7b77f9b2552725e19bcea339761644fa9093d38792667cd22887fe;
lock retained in research/current-driver-bench/external/.
Earlier run 49221851088 failed the Aix load due to DuckDB 1.5.6/2.0.0 ABI
mismatch. The other five jobs passed (including Ruru and million-game SCID).

100K, median ms, separate runners per comparator:

| Workload | Reference in Aix job | Aix | Reference in Ruru job | Ruru |
|---|---:|---:|---:|---:|
| All | 0.002314 | 2.265706 | 0.003121 | 28.993306 |
| Event | 0.002854 | 2.067538 | 0.002769 | 2.821431 |
| Root | 0.002344 | 6.748565 | 0.002390 | 0.060121 |
| e4 | 0.006630 | 8.859178 | 0.006948 | 0.033338 |

Ruru allIds materializes all IDs before taking the first 25; the
position index is bounded to 16 plies. PGN fixtures ensure unique
relevant occurrences and matching output, not general position-index
equivalence. Original synthetic corpus is eight legal eight-ply lines.

## Official SCID: remaining all-games latency

Run [49230736961](https://github.com/forceply/plybyte/actions/runs/49230736961)
source 2df0fc91, four successful jobs. Source preceded the corrected
dense cancellation-polling test; timings are engineering attribution,
not final correctness acceptance. Output JSON and oracle comparisons
are outside the timed query region. Million-game median ms:

| Workload | Reference | Official SCID | ScidVault |
|---|---:|---:|---:|
| All | 0.000936 | 0.000122 | 21.038398 |
| Event | 0.003331 | 11.965680 | 7.234941 |
| Root | 0.000952 | 1.899029 | 281.135925 |
| e4 | 0.006853 | 20.150603 | 298.670494 |

Batched native count/page attribution: 30 batches x 1024 operations.
Million-game Reference, native count within scope 1.968 ns/op,
canonical count 177.163 ns/op, scoped page 294.489 ns/op,
fresh scope native count 574.172 ns/op, fresh scope page 872.764 ns/op.
Official SCID count within open handle 0.429 ns/op, filter page
110.836 ns/op. Sub-nanosecond counts are near loop/compiler floor.
SCID implicit filter does not provide a new MVCC scope or owned
ChessDB resume cursor; no equivalence of safety/validation claimed.
Brett retains its specialized native event posting advantage in earlier
runs. Do not weaken transaction lifetime or cursor semantics to win an
in-memory count microbenchmark.

## Outstanding hosted work

- Exact final correctness 49231499627; SCID/Brett and attribution
  49231503476; additional prepared/durability/benchmark qualification.
- Realistic 25K/100K source corpora, En Croissant/Ruru 49231151026,
  official SCID 49231154511: explicitly project canonical JSONL to
  standard-start legal mainlines; retain independent python-chess
  replay and derivation exclusions, no weakening of strict production
  PGN export. Previous realistic attempts 49230472760 rejected legacy
  PGN export of native facts. Only completed, parity-verified jobs
  qualify. Realistic corpus counts may be less than source sizes.
- Full ChessBase application, private BlindBase comparators and advanced
  feature-for-feature external comparisons remain unqualified.
- No publication or claim that all competitive workloads are won.
