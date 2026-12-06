# P3 native annotation execution and ranked explorer qualification

Isolated development from P0 annotation checkpoint 1f4ca33. Accepted
PlyByte a3cc8ac/common a822640 and adaptive planner df341fb remain intact.
Previous P3 Material and 3.41M qualification receipts are preserved on
research/p3-extensible-search-handoff (03a816d). No new storage engine,
persistent index, physical schema, migration or package publication.

## Coverage and provenance boundary

P0's existing shared annotation predicate/evidence model is authoritative.
PlyByte answers only the current stored logical inventory of comments and
NAGs; a successful complete visitation means this inventory, not a
historical ChessBase source inventory. The imported PGN projection may
normalize text, combine/split material, omit native payload kinds or contain
embedded textual directives. A stored string is searchable as stored text
but is not necessarily original comment text or a verified structured kind.
Do not infer source authenticity from NativeProvenance=None.

| State | Interpretation |
|---|---|
| Complete stored logical inventory, matching item | Yes for stored predicate |
| Complete stored logical inventory, no matching item | No for stored predicate; source predicate still unknown |
| Verified original-source item retained with provenance | Positive source evidence for that item; not proof of inventory completeness |
| Original source item not imported | No stored match need exist; original-source absence cannot be inferred |
| Missing/incomplete source coverage | Unknown; negating Unknown remains Unknown |
| Known but unsupported kind/scope | Explicit capability rejection, including under NOT |
| Opaque native item / unresolved attachment | Unknown for unresolved kind/scope; known presence is separately meaningful |
| Malformed/truncated payload, invalid attachment topology | Undecodable/error; not successful empty inventory |
| Cancellation or resource-limit refusal | Error; no negative result |

Proposed shared representation for P0 and CBVault to settle together:
make inventory domain (stored logical versus original native) explicit in
capability/coverage metadata, report completeness per requested kind and
scope using the existing Fact/Truth semantics, keep item-level provenance
as a separate fact. Source-preservation evidence needs source identity and
normalization/import policy; editing invalidates any prior fidelity proof
unless separately tracked. Do not reinterpret the existing boolean
completeness flag as source coverage. No competing predicate language or
new physical provenance fields are introduced here. Original-source
queries must not be advertised by PlyByte today. CBVault unresolved stored
move indices remain unresolved until an independently verified mapping.

## Native execution

- Shared proposal ea857ed: additive ReplayPlan hooks for compiled annotation
  leaves and conservative pre-replay decisions using the existing evaluator.
- Native 22c034f: per-record lazy fanout of at most 16 compiled leaves,
  union of payload demands, one borrowed annotation/topology traversal,
  cached truth only within that record/snapshot; larger expressions retain
  per-leaf execution. Validates native framing and attachment bounds; no
  full annotated game allocation. Single-leaf path uses existing reader.
- Metadata decisions and summary exclusions are considered before reading
  annotations. Necessary record annotation gates can decide membership
  before replay; unconstrained OR does not eagerly read the annotation
  column. Unresolved predicates retain normal exact replay.
- 802aabd adds observed position counters; payload_bytes counts annotation
  row lengths encountered, including validation, not disk I/O. Replay
  positions includes branch roots observed; counts are not unique boards.
- The public annotation oracle checks every borrowed attachment/value
  against independent owned traversal, complete ordered membership for
  eleven queries, exact first page/count and cursor continuation, and all
  mainline witnesses for two mixed exact/Material predicates. Timing is
  a five-sample warm median (one warmup excluded), both arms instrumented.
  Borrowed and owned text folding uses the same qualified shared canonical
  normalizer; no claim of proprietary whole-word equivalence.
- Existing native preview tests cover scope, whole word, unsupported
  kinds, demand, absence, cursor and mixed metadata; generated fanout
  tests cover AND/OR/NOT and variation board witnesses. No source-level
  fidelity claim.

## Filtered ranked-only explorer

411f7bc adds a conservative necessary numeric candidate gate to existing
ranked Rows execution. Uses only positive year/Elo bounds in conjunctive
positions, never guesses for OR/NOT, bounds at most two range scans and
min(records/3, 65536) candidates; broad or unsupported cases fall back.
Retains canonical metadata and exact position checks, all qualified
sort/cursor/count semantics. Reference intersects existing postings;
Personal scans bounded IDs in order. No new storage or mutation overhead.

CI 47669750424 at 411f7bc: all 3 jobs successful. One generated frozen
database per job, sha before/after, same worker, exact old source revisions,
same request shape/ten-row page/cursor/total. Five rotated timed repetitions.
P7's cardinalities and numeric filter shapes recreated; this is not the
private application file or debug-owner timing. df341fb combined API
inherently computes aggregates in addition to the returned row projection.
No approximate rank or silently limited results. Both filtered cases
also compare complete ranked membership+occurrence identity to arithmetic
oracles. Other cases check all requested page identities and counts.
Full raw compressed reports with original source checksums:
benchmarks/lmdb-qualification/evidence/p3-ranked-explorer-47669750424.

| 100k first page | df341fb ms | a3cc8ac ms | candidate ms |
|---|---:|---:|---:|
| Reference root | 48.95 | 34.27 | 35.43 |
| Reference e4 | 12.93 | 10.75 | 11.20 |
| Reference either | 12.04 | 11.13 | 6.70 |
| Reference both | 10.58 | 10.24 | 3.61 |
| Personal either | 19.42 | 19.38 | 12.70 |
| Personal both | 15.96 | 14.89 | 2.32 |

100k Reference filtered examined 25000 -> 5000/1000, Personal
100000 -> 20000/4000. No replay for Reference exact postings.
Reference either same-binary instrumented first sample: header/filter
3.922 -> 0.788 ms; facts .835 -> .167; rank .188 -> .188;
candidate construction 1.864 ms; scan wall 13.397 -> 5.115 ms.
Personal either header/filter 13.185 -> 2.797 ms, facts 3.579 -> .709,
replayed positions remain 44625, scan wall 32.034 -> 13.986 ms,
candidate construction 2.033 ms. Scan wall includes other timed stages.
These stage clocks are instrumented, not exclusive CPU time or medians.
Control without candidate screen is same candidate binary. Unfiltered
small residual overhead and noisy 25k controls remain; no blanket speedup
claim. Process peak RSS (whole qualification process tree, not per arm):
25k Reference 29312 KiB, 100k Reference 94548, Personal 88560.
Reproduce the original application regression separately through P7 using
its frozen exact database, debug/owner binary and identical app route;
only then conclude that its reported end-to-end regression is resolved.

## Temporal contract

2695320 adapts existing tested mask kernels to P0's shared SequenceShape,
StepWitnessRef and SequenceWitnessRef. Bounded one-window chronological
branch-compatible inputs, max 16 steps/256 plies; greedy ordered
subsequence and augmenting-path distinct matching. All returned witnesses
validated against the shared contract; sibling paths, replaced parent
moves, repeated use of one ply and over-limit windows rejected. The
32,768 small-mask distinct cases match a separate subset-DP oracle.
MoveEffects derived from an already replayed GigaChess before/after pair:
actual capture square and piece (including EP), promotion role, actual
castle king/rook endpoints including king-stationary Chess960, genuine
moves2 null. Tests pass. No public manoeuvre language, executable tactics,
strategy classifier, full sliding scheduler or new geometry implementation.
Persistent themes should consume existing qualified consecutive-position
runs, not treat ordered subsequences as persistence. Check/mate/stalemate
demand remains in the shared contract and should use GigaChess-derived
facts only when needed.

## Integration

Coordinate with P0 on one nominal shared dependency pin; experimental
CBVault adapter still uses 7a17b0c, while this isolated PlyByte branch
uses ea857ed. The cross-backend shared-api-consumer requires coordinated
repinning of both adapters; do not claim it builds with mixed nominal
types. Accepted production and P7 dependency unchanged. P0 PR9 comments
7459990842, 7460449916; CBVault PR14 comment 7460453647. Original-source
coverage representation is a joint design gate, not a completed
cross-format fidelity qualification. No new index recommended for this
workload. Million-game annotation qualification is not justified until
rich workload and coordinated coverage are stable; do not rerun accepted
Material 3.41M experiments solely to re-qualify these unrelated paths.

## Completed annotation qualification

Run 47671414008 at cad43e7 passed smoke and rich; the same workflow
reran native library and plybyte native_preview regression tests in
both jobs. Each corpus oracle validates snapshot identity on all read
batches and pages. The initial run's independent persistence oracle
incorrectly reset start_ply on each matching position; fixed 2695320.
The next rich run hit the real 5-second snapshot lease limit; fixed by
512-record immutable-snapshot oracle batches in cad43e7, not by
weakening the runtime guard. Both earlier failures are superseded by
the successful exact-source run, retained in Actions history.

| Corpus | Record inventories | Annotation items | Board witnesses |
|---|---:|---:|---:|
| Smoke 25k | 25,000 | 17,902 | 10,415 |
| Rich 100k | 100,000 | 2,349,386 | 1,016,210 |

Warm five-sample medians (ms), exact counted first page:
| Query | Smoke control | Smoke candidate | Rich control | Rich candidate |
|---|---:|---:|---:|---:|
| Any | 20.101 | 20.101 | 615.595 | 597.107 |
| Not Any | 20.534 | 20.716 | 591.881 | 606.706 |
| Text | 20.227 | 20.203 | 600.827 | 618.815 |
| Symbol 1 | 20.090 | 20.152 | 607.505 | 604.257 |
| Initial text | 19.924 | 19.921 | 596.558 | 607.980 |
| Variation text | 19.983 | 20.047 | 611.541 | 602.630 |
| Contains the | 24.057 | 24.187 | 806.401 | 807.226 |
| Text AND symbol | 25.247 | 21.252 | 1150.706 | 648.959 |
| Year>=2020 AND text | 9.452 | 9.060 | 25.495 | 25.285 |
| Symbol AND e4 | 107.839 | 21.731 | 892.402 | 743.324 |
| Text AND Material | 140.768 | 44.156 | 881.563 | 906.353 |

Zero annotation-column lookups when metadata excludes the entire
year>=2020 set (these corpora have no matching year). Rich all-text
presence is not selective: Material query retains 66572 replays,
3,352,469 observed positions, 28,715,441 annotation row bytes; small
2.8% regression retained, no unconditional speedup claim.
Rich Text AND Symbol drops annotation column lookups 200000 -> 100000
and row bytes 84,953,374 -> 42,476,687. Rich Symbol AND e4 replays
100000 -> 45780 records; positions 2,604,628 -> 1,204,963.
Smoke Symbol AND e4: records 25000 -> 303; positions 691698 -> 8401.
Smoke Text AND Material: records 15085 -> 673; positions 751582 -> 34240.
Actual matched IDs and inventory SHA256 are in the raw reports.
Smoke annotation B-tree 520192 bytes; rich 57716736 bytes;
existing storage, new bytes zero. Qualification process maximum RSS
21404 / 174968 KiB (includes owned oracle, both timed arms, mapped
pages; not an isolated candidate RSS claim). Source fixture build
and resource reports retained. Archived:
benchmarks/lmdb-qualification/evidence/p3-native-annotation-47671414008.
No additional million-game run proposed: both actual annotation density
regimes are measured and there is no new physical index to justify
a scale/build/mutation experiment yet.

Tantivy auxiliary conformance 47671414002 passed after experimental
pin lockfile synchronization. Transactional lab lock keeps both nominal
common pins because CBVault's experimental dependency is still old;
do not treat this as coordinated consumer acceptance.

Main cross-platform correctness at cad43e7, run 47671414015: 8/8
jobs passed (Ubuntu x86/ARM, Windows, macOS, four feature boundaries).
Auxiliary transactional manifest metadata resolves with its locked
dual dependency identities. This is not a full transactional lab test.
The final handoff commit contains documentation and archived evidence
only (including the public visitor coverage doc comment), with no
execution change from cad43e7.
