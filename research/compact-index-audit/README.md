# Compact adaptive index investigation — first screen

Production control: bfd066974d6709604c125054a4e0f1bf3e6a5e86.
Specification and worktree parent: f8984398fc78f1a658f95dd29f99bf8b50130d6d.
Recovered raw baseline artifacts: public runs 49231506985 (production driver
comparison) and 49234644353 (realistic mainline replay and footprint).
The checksum manifest covers the downloaded raw artifacts, not original runner
files before upload. Existing P3 sealed v3/v4 packed singleton pages and
ordered hot streaming are prior art; this screen retains the mutable
Reference raw route values and measures packing only the singleton namespace.

B00: record page counts and payload bytes by table, raw key-tag and posting
row distributions, and repeated-key game cardinality. No per-tag physical
page attribution is claimed because tags share B-tree pages.
B01: 16- and 24-bit bucket prefixes, preserve all 48-bit route bytes and
opaque collision buckets exactly, cap groups at 256 rows/2048 bytes except
a single existing larger row; unchanged other position namespaces.
B06: group the existing exact metadata key prefixes, use delta-varint IDs.
Retain distinct legacy/folded keys and exact raw duplicate fingerprints.
No metadata semantic deduplication is claimed.
A05: paired raw header/moves point-get versus ordered cursor access;
verify alignment on this fixture, alternate order and retain 30 samples.
No assumption of general aligned record kinds in production.

The same pinned official LMDB wrapper is used in each arm. Separate
one-table copied control and candidate databases are compacted, reopened,
and compared byte-for-byte against the complete source cursor. A deterministic
sample of existing and perturbed keys is checked against the source and
timed with 30 samples. These are representation/physical-access screens:
no production integration, independent chess oracle, durable bounded
mutation, transaction-generation coupling, collision replay, rich branches,
cold cache, or full query acceptance. Do not project index-only bytes
directly into a shipping database size. The realistic mainline projection
is identical in derivation to the prior external native benchmark.

## First hosted audit finding and correction

Run 49242949038 at c842232: 25K codec unit test passed, but the full
physical screen failed on a nonempty secondary value. The folded count
namespaces 24–27 are not game-ID postings. They must remain raw, while
only namespaces 1–10 and 20–23 use the metadata posting codec. The
original failing job log is retained. The correction includes a raw
count regression case; no measurements from the failed process are
promoted.

## B04 cold-position screen

The new example builds three bit-sliced Bloom arms from checked replay
of every stored branch, using the 104-byte canonical ChessDB exact
position key. It deduplicates exact positions per record and groups
records by a 16-position rounded capacity with 64 sparse-ID lanes per
block. It tests 8/10/12 bits per capacity position, six/seven/eight
deterministic hash probes, compacted LMDB sidecar size, bit saturation,
candidate latency (30 samples), false positives and full exact
membership after replay verification. The independent full-corpus
membership collection uses the same canonical key and transition
primitive, not a separate engine; this is a screening oracle, not
independent acceptance. Sample targets include root, early/mid/late
positions and a kings-only probe (actual absence is determined by the
oracle, not assumed). No final result is derived from hash equality.
The first hosted scope is the realistic 25K-tier projected mainline
corpus; all-branch code remains to be qualified on rich fixtures.
The experimental sidecar is not transactionally admitted to production.
Length-class grouping is a measured storage hypothesis, not a final
mutable layout.

## Completed screens at 1330aba

Runs 49244095783 and 49244100094 passed. Both original failed audit job
logs are archived, unchanged in gzip form, with raw-log checksums. See
RESULTS-SHA256SUMS for the successful artifacts.

100K mainline projection: position table 311,197,696 B, ordered raw
one-table control 220,094,464 B, packed 16-bit prefix 189,726,720 B,
packed 24-bit prefix 226,676,736 B. All 6,227,361 raw rows verified.
The 24-bit prefix loses to ordered control. Metadata table 66,535,424 B,
ordered raw control 38,887,424 B, delta postings 7,888,896 B; all
1,306,928 rows verified. The 16-bit packing and metadata codec are not
yet transactional. Ordered creation changes B-tree utilization; do not
attribute the whole production-to-candidate difference to encoding.

The 100K matched header/move access sink medians are 14.540645 ms point
lookups and 2.3443895 ms aligned cursors. No query speed claim follows
without end-to-end paired qualification.

24,813-game cold screen: 1,668,690 distinct per-game positions, 1,855,920
rounded capacity positions. Compacted Bloom sidecars: 2,908,160,
3,534,848, 3,993,600 B for 8/10/12 bits. All sampled memberships equal
full replay collection. Absent kings-only probe: 349/130/29 candidates;
candidate scan medians ~9/8/7 us, one measured verification 2.09/0.85/
0.24 ms. Dense root still requires all games and ~38–40 ms verification.
These are separate files, not native-profile total sizes. Verification
latency is single-shot; no independent chess engine or cold-cache result.

## Follow-up implementation: B02/B03 and A05

Adaptive membership screen reads complete repeated-position game
memberships from the native inline headers and 128-ID-range postings.
It coalesces into at most 256 sorted IDs per experimental row, tests
delta-varint, fixed-width bit packing, Elias–Fano, bounded bitmap,
runs, dense complements, and RoaringTreemap. Every eligible encoding
is decoded and checked before writing. It builds matched delta and
minimum-encoded-size arms and top-frequency 128/512/2048 exact
membership subsets. It reopens compacted files, checks all included
memberships and omitted repeated keys, and times sampled complete
membership retrieval. Codec payload totals for different eligibility
sets are not directly comparable. No singleton coverage or occurrence
information is claimed for these membership-only sidecars; they must
not be used as exhaustive indexes. Hot selection uses exact counts
from the existing full index, not a bounded production discovery
algorithm. No direct explorer aggregates are implemented here.

A05 adds a research-feature-only opt-in path through the real shared
query interpreter. It uses a lazy ascending move-column cursor for
replayed records and proves empty facts once per snapshot; missing
requested moves remain errors. Normal API entry points select the
unchanged point-get path. Candidate and replay control both disable
summary pruning so the access difference is isolated. The benchmark
checks identical pages and resumed cursors, with 30 alternating pairs
on dense, early, middle, terminal, absent, combined and negative
queries, counted and count-free. The first projected corpus does not
qualify rich variations, sparse deletions, concurrent mutations or
cancellation. No production adoption pending these gates.

## B05 and bounded hot/cold combination

The new compact_reachability_screen example builds four nested
16/24/32/56-byte conservative summaries from every stored branch.
They retain saturated piece-count intervals (counts above 15 share
a conservative bucket), home-pawn union/intersection, total piece
count intervals, castling-rights union/intersection, side/variant and
legal EP presence, hashed joint home-pawn masks, pawn-square unions
and hashed joint material phases. Hash equality is never accepted
as identity. Every observed distinct canonical position is checked
against every summary, and legacy FragmentSummary reachability is
compared on selected exact query targets. Fixed-size payloads are
packed in 256-record LMDB blocks with explicit sparse IDs and verified
after compact/reopen. Synthetic underpromotion/variation and saturation
tests are included. Full semantic independence, material/pawn query
integration, irreversible event ordering, terminal and learned-prefix
extensions, and mutable transactions remain open.

The optional --hybrid screen now discovers up to 512 candidate hot
keys from at most 512 uniformly spaced records and the first 16 plies.
Discovery does not affect completeness: all records and branches are
then replayed to build exact canonical-key membership lists. Every hot
list is checked against a second full replay pass and after compact
reopen. The exact directory and unchanged 12-bit cold filter share
one experimental LMDB file. A directory miss takes the full cold
filter followed by exact replay; a hit returns the exact membership
or stored cardinality. No hot positions are removed from the cold
filter in this first combination. The build timestamp includes the
second hot-membership verification pass; discovery precedes it.
The hybrid covers unwindowed all-branch membership, not witness,
eligibility, continuation, ranked page or explorer statistics.
The hosted reachability suite tests the common mainline projections
and the actual imported unprojected CBH source, including the cold
and hybrid representations. No production planner, native profile
or format is changed.

## First B02/B03 result (25K, run 49248363467)

30,431 repeated keys, 241,104 distinct position/game memberships,
30,772 coalesced blocks. Delta-only 2,445,312 B compact file and
503,382 B payload; minimum-size adaptive 2,359,296 B file and 432,845 B
payload. All lists exactly verified. Delta selected in 27,828 blocks,
Elias–Fano 2,724, bitmap 70, complement 97, bitpack 53, runs and Roaring
zero. Adaptive saved only 3.5% of physical bytes and often decoded more
slowly than delta, so prioritize delta as the performance control;
retain adaptive variants for Pareto qualification, not production.
The 128/512/2048 hot-key arms occupied 114,688/180,224/339,968 B and
covered 103,883/131,486/161,303 repeated-position memberships. Hot
coverage is not a workload hit-rate estimate. Root complete membership
retrieval ~0.09–0.10 ms; not equivalent to complete shared query or
opening statistics. The 25K cold rerun reproduced all three original
compacted sizes and absent-query candidate counts exactly. 100K jobs
remain outstanding at this checkpoint.

## Successful additional screens

25K ordered query (49248367937): all 14 page/total cases and resumed
cursor checks matched. Counted root 10.9687 -> 8.0488 ms; early
172.9247 -> 168.4518; absent 175.7088 -> 171.5440; combined
37.1706 -> 38.2506 ms (regression). Do not enable universally.

100K cold (49248372365): 6,789,627 distinct per-record positions,
compacted 8/10/12-bit files 11,636,736/14,168,064/15,994,880 B.
Absent probe 1413/478/131 candidates, 10.78/4.31/1.32 ms single
verification. The 12-bit file is 19.46x smaller than the production
position table, not a semantic substitute. 25K rich source and
hybrid suite (49249454562) passed: 25,000 source games, 607 with
variations, 1,743,814 observed positions checked for four B05
projections. 16/24/32/56-byte rich summary sidecars occupy
823,296/1,224,704/1,224,704/2,023,424 B; legacy summary is often
more selective. The 512-hot-key hybrid is 4,243,456 B projected
and 4,468,736 B rich. Root full membership ~20–21 us, direct
count ~0.11–0.12 us; these are not complete ChessDB query timings.

## Same-transaction research candidate

The research-only module stores 12-bit bit-sliced signatures in
stable 64-ID/capacity-class blocks in the authoritative LMDB meta
table, with dense active-lane packing. Old and new game trees
determine the lane/class; no shared bit is blindly cleared. Exact
hot keys have 128-ID membership bitmaps. An independent generation
seal and XOR row digest are maintained in the existing mutation
transaction, with the native content state and durable receipts.
A stale generation yields None (no admission). Normal query APIs
do not consult this experimental accelerator. Explicit configure
on a fresh copy only; ordinary maintenance advances generation
and therefore disables this candidate until rebuilt on a fresh copy.
The verifier reconstructs every game signature and exact hot bitmap
and detects orphan lanes, row digest and padding mismatches.
The first hosted screen uses two explicit hot keys, the original
25K source, a replacement/deletion/insertion, failed batch rollback,
pre-cancelled batch, idempotent receipt retry, reopen, compact copies
and stale-generation fallback. Live held readers, concurrent writer,
crash/MapFull, independent oracle, bounded large-import performance
and million-game qualification remain open. This layout differs from
the optimized offline length-class grouping and must be measured
independently. No production profile or format is authorized.

## Actual shared query candidate gate

The research-only shared_query_page_hybrid_screen entry point
extracts a necessary exact board from positive existential
conjuncts, including nested AND, but not OR/NOT. The 40-byte
compact key conversion matches the existing native index and
rejects overlapping bitboards. A current generation seal is
required. At most min(N/4,65536) candidate IDs are collected;
dense/small databases or stale/absent seals fall back. A hot
bitmap supplies exact all-branch membership, while cold
signatures provide only conservative candidates. Neither
decides query truth: the existing ReplayPlan and PageCollector
evaluate every admitted record with original metadata,
eligibility, scope, move-label and persistence semantics.
Sparse candidates perform ordered header point gets; all
normal production entry points still choose their previous
scan path. The paired query screen compares experimental,
same-snapshot replay control and normal optimized execution,
including OR/NOT fallback, mainline/all-variation scope, narrow
windows, persistence, conjunction and resumed ID pages.
Seven measured triples are an initial screen only, not final
30-pair qualification. No actual query latency is claimed yet.
The transactional example now uses typed record mutations to
preserve supplemental attributes on the original rich corpus.

## 100K offline hybrid and first transactional failure

Run 49249454562 passed both corpus tiers. The 100K projected
hybrid occupies 16,760,832 B and the rich hybrid 33,869,824 B;
the latter covers 17,417,670 distinct per-game positions and
100,000 games with variations. All 18,874,280 observed rich
positions were traversed in the B05 screen. The 16/24/32/56-byte
summary files are 3,235,840/4,837,376/4,837,376/8,036,352 B.
The projected hot root membership retrieval is ~0.104 ms;
rich ~0.101 ms. Absent probe projected 131 candidates and
1.09 ms verification; rich 215 candidates and 5.25 ms
verification. These are offline results, not production query
times or mutable layout sizes.

The first transactional run 49250921398 compiled and passed the
lane unit test, then rejected the fixture's untyped replacement
at the native typed-record admission guard. Full failure log
archived with raw SHA-256. The corrected fixture uses
ReplaceRecord/InsertRecord, and holds a real old snapshot across
the writer thread's commit; both memberships and receipt visibility
must remain unchanged in the old snapshot. The reported mutation
timing now includes pinned-reader verification and is not a
standalone write-latency measurement. No transactional acceptance
is claimed until the corrected hosted run passes.

## Qualified first mutable implementation and next layout

Run 49252419255 passed all corrected rich 25K transactional
checks, including a live old snapshot and durable receipt retry,
failed-batch rollback, cancellation, compact/reopen, and stale
seal fallback. Compacted control 10,911,744 B; hybrid
20,996,096 B. Initial build 0.965 s. The reported 1.15 s
mutation-and-reader-check includes whole-database verification
and cannot be interpreted as standalone write latency.

Run 49252205854 passed both 25K and 100K actual native query
suites, all page/total/resume assertions. At 100K counted
middle 579.52 -> 7.23 ms; terminal 579.94 -> 6.95;
absent 582.30 -> 6.77; all-variation 597.52 -> 7.12;
window 137.34 -> 6.08; persistence 596.17 -> 7.21;
combined 107.94 -> 5.99 ms (normal optimized vs hybrid).
Seven measured triples: screening, not final benchmark.
Dense early and NOT/OR fallbacks remain scan-bound; root
specialized native path is faster than the initial hybrid
entry point. First mutable 100K projected compact file grew
from 24,588,288 to 62,976,000 B (2.56x, before metadata).
This does not meet the storage objective.

The next experimental version uses an isolated v2 namespace
and stable 512-ID shards instead of 64, with sorted u16 lane
offsets, dense bit slices and a single bulk write per
shard/class. Larger shards trade local mutation write cost
against fewer page-rounded overflow records; actual outcome
requires measurement. In-memory shard signatures capped at
64 MiB (explicit rejection, no partial accelerator). The
lane edit unit test checks exact bytes against a reconstructed
model across every boundary and sparse removal/reinsertion.
Candidate planner evaluates up to four distinct positive
required exact boards, retains the smallest bounded candidate
list, and preserves existing specialized native fast paths.
No speculative OR/NOT admission. Existing v1 research
artifacts are deliberately not migrated or reused.
Paired transactional screen now includes standalone commit
timing under a held reader and 30 alternating tree-replacement
pairs against a Compact control; full post-edit membership
parity, actual allocated/compacted bytes and 100K rich tier
are included. Not yet qualified; no new production format.

## Explorer candidate gate

The separate research-only explorer entry point reuses the
exact target as a necessary positive condition. Only Compact
without exact-position postings and non-root targets use the
bounded candidate scan. Existing numeric candidate sets are
intersected where available. Existing first-mainline replay,
metadata matching, ranking, continuation statistics and
snapshot-bound cursor handling remain authoritative.
The paired screen exercises root, early, middle, terminal
and absent targets with/without an event filter, combined
outputs, separate statistics/rows, and resumed ranked pages.
It does not claim index-only explorer statistics; dense
positions fall back and existing native paths remain unchanged.

## V2 explorer and learned-hot scale preparation

Run 49315734289 rich-derived mainline 25K explorer passed combined,
statistics-only, rows-only and cursor parity. Existing optimized
vs v2 median: root 6.319/6.317 ms; early 107.517/1.496;
middle 109.165/0.557; terminal 109.060/0.618; absent
109.087/0.579; event-filtered early 26.183/1.038.
Seven paired triples, screening only. V2 25K transactional
and query results archived with checked evidence manifests.
B06 candidate committed at 81e83e5b7b4fb1b94ac80ef02d7967d6d4c95f32
and dispatched as 49318117009 (25K/100K).

V3 changes only the experimental namespace, hot posting
physical representation, and optional selection. It keeps the
qualified 512-ID cold layout. Hot keys use the bounded sparse
u16/dense bitmap posting codec in stable 65536-ID shards
instead of one u128 per 128 IDs. Up to 512 evenly spaced
sample games contribute at most 17 mainline boards each;
top keys selected by frequency then canonical key. Exact
all-branch memberships are populated by full corpus replay,
not inferred from samples. Mandatory fixed keys retained.
Hot builder flushes every 65536 IDs; cold every 512. Maximum
logical hot membership payload per build shard is 64 MiB
(512 x 65536 x 2), plus vector and map overhead.
No index-only witness or statistics claims. V2 and V3
research files are intentionally not migrated.

The scale suite uses verified original native CBH input,
not the normalized mainline projection. It records original
source identity, import resources, compact control, full
hybrid footprint, selected key count, verified accelerator,
actual query and explorer outputs and compact/reopen parity.
Three measured triples per case are a bounded scale screen,
not the final 30-pair qualification. Rich 100K precedes
the prepared standard 1M suite. Both use the same existing
workflow; no new external data sources or production change.

Run 49315734289 completed both tiers successfully. Projected 100K
control 24,588,288 B; v2 hybrid 42,094,592 B (1.712x compact).
Incremental accelerator footprint 17,506,304 B vs v1 38,387,712 B,
54.4% smaller. Counted absent 583.673 -> 2.351 ms; middle
581.102 -> 2.769 ms; nested AND 688.913 -> 2.900 ms. Explorer
optimized vs v2: middle 443.084 -> 2.455 ms; terminal
443.579 -> 2.274; absent 444.131 -> 2.141; event-filtered
middle 97.581 -> 1.535; filtered absent 97.542 -> 1.434.
Dense root and early positions retain original paths. All
combined/separate explorer output and resumed cursor checks passed.
Original rich 100K transactional qualification remains outstanding;
the projected all-variations query is not proof of rich branch parity.
V3 learned-hot rich scale screen dispatched as 49318880267 at
9f00c3449ed40ae1c79d7938557f8a7345075440. The standard million-game
suite is prepared but deliberately not dispatched before V3 100K
qualification; full combined portfolio still awaits B06 measurements.

## V2 rich transactional and B06 25K qualification

49315475041 completed both transactional tiers. Rich 100K
compacted control 147,542,016 B; V2 hybrid 214,740,992 B
(1.456x). 30 paired durable tree replacements medians
0.244709/0.3361945 ms. Live snapshot, rollback, cancellation,
receipt retry, reopen, compact copy and full reconstruction passed.

49318117009 25K combined metadata passed the projected query
and original rich mutation screen. Projected compact control
6,840,320 B; position only 10,964,992 B; combined 12,242,944 B
(1.790x). Rich control 10,911,744 B; combined 17,424,384 B
(1.597x). Rich paired replacements 0.139157/0.348171 ms;
cost is meaningful and workload-specific. Projected counted
exact/prefix event 4.802/1.261 and 4.816/1.272 ms;
rating range 2.527/0.0345; metadata conjunction 19.354/0.0106
(zero matches). Root event-filtered explorer 19.853/1.759,
early filtered 26.034/0.501 ms. Full metadata reconstruction,
accented/long name edits, wide Elo mutation, live reader and
compact/reopen passed. 100K combined qualification pending.

## V4 bounded exact first-mainline row tier

V4 is a separate research namespace, retaining V3 cold and
all-branch hot membership representations. For at most 16
nonroot selected keys, explicit keys first and learned high
frequency keys thereafter, it stores exact first MAINLINE ply
and optional next move for each matching game. Stable 4096-ID
shards encode lane deltas, ply/presence varints and optional
u16 next move. Build and edit operations maintain first rows
in the same native transaction and seal digest; full verify
reconstructs all expected rows and rejects extras. A variation-only
hit cannot contribute to first-mainline rows. A terminal first
hit retains None; later repetitions cannot override the first.
The explorer streams these rows through the established exact
metadata/eligibility/ranking/statistics collector, using metadata
candidate intersections where safe. The original root and
Reference paths are retained. The row codec and deliberate
variation-only, terminal and repeated-position unit tests are
added; actual e4 explorer parity is tested in the paired
query suite and after transactional edits/reopen.
This is a separate candidate pending qualification, not a
claim that dense positions are already accelerated or that
the extra row footprint meets the 2x budget.

V3 learned-hot original rich 100K run 49318880267 passed.
512 keys; control 147,542,016 B; integrated position portfolio
215,621,632 B (1.4614x). Compared with V2 fixed two-hot
rich 100K, complete file increment 880,640 B. Build 11.442 s.
Three measured triples: counted middle 758.482 -> 5.645 ms;
absent 757.549 -> 4.938; all branches 2299.251 -> 9.769;
persistence 2245.580 -> 9.530; nested AND 848.449 -> 5.374.
Rich explorer middle 547.744 -> 4.505; absent 560.115 -> 4.755.
Dense early remains scan-bound. Actual original metadata differs
from normalized projection, so Event07 returned zero and these
filtered results cannot stand in for matching event workloads.
All tested pages, continuations, counts, separate explorer
outputs and compact/reopen checks passed. Scale-screen timing
is provisional, not definitive statistical acceptance.

The exact V3 revision 9f00c3449ed40ae1c79d7938557f8a7345075440
was pinned in research/compact-adaptive-native-indexes-v3-scale
and the original standard million-game corpus dispatched as
49320958997. V4 first-mainline rows are a separate candidate
9c5739761acbb520bbba441d1409bd6613401a88, with query suite
49320829482 and transaction suite 49320834732. Neither V4
nor combined 100K metadata is promoted by the V3 result.

## V3 million-game screen; V4 and B06 qualification

49320958997 completed on pinned V3 9f00c344, original standard
CBH tier, one million committed games. Compact 407,187,456 B;
hybrid with 512 learned hot keys 624,922,624 B (1.5347x).
Build 32.881 s; peak screen RSS 855,584 KiB; all implemented
parity/reconstruction/reopen checks passed. Absent counted
position 4752.452 -> 24.976 ms; absent explorer
3602.442 -> 23.945 ms (three measured triples).
**Fixture defect:** game 1 generated root-equivalent early,
middle and terminal targets, so their measurements are NOT
independent positive midgame/terminal qualification. The
import report also records incomplete source metadata coverage;
parity concerns the imported logical records, not all proprietary
source facts. Preserve the original run as a limited scale
screen, not final million-game acceptance.

49318117009 projected 100K combined B06 passed: Compact
24,588,288 B; position-only 42,094,592 B; combined
44,871,680 B (1.825x). Metadata increment 2,777,088 B,
build 0.335 s. Exact event 27.721 -> 7.856 ms; prefix
27.818 -> 7.821; root filtered explorer 103.573 -> 10.747.
Year and conjunction fixtures zero matches; rating range
one match; do not generalize those speedups.

49320829482 V4 projected 25K/100K query/explorer passed.
100K position footprint 42,184,704 B; e4 combined explorer
209.353 -> 17.742 ms, event-filtered 85.772 -> 53.169.
25K e4 51.067 -> 4.623. V4 original rich 100K transactional
49320834732 also passed, 214,855,680 B vs 147,542,016 B,
median paired durable replacement 0.264054/0.406309 ms.
These are fixed two-key transaction and query tests, not yet
a complete learned V4+B06 portfolio.

## Next candidate: corrected fixtures and exact scalar pages

Workload sample now selects a rated nonempty standard-start
game with at least 24 plies and three distinct nonroot boards.
Metadata event, prefix, year and rating ranges derive from
the same actual header; positive source-derived cases must
not be empty. Sample ID, plies and bounds recorded. Count-only
parity added. Old results remain immutable.

The new research-only scalar path handles a single certified
text exact/prefix or numeric/rating range for ID order and
Games eligibility, using maintained shard cardinalities and
bounded page+1 selection. The all-games/domain and uncertainty
checks are mandatory; unsupported or complex predicates
continue through the authoritative evaluator. Dense bitmap
edits now change the bit/cardinality directly without expanding
all members, except at codec thresholds. Exact first-mainline
rows also answer simple positive mainline position pages when
standard-start and all-games proofs are current, the window
starts at 1 and persistence is 1. Later start windows and
variation/persistence cases retain replay. No production
caller opts in.

New same-corpus projected Reference comparison suite verifies
IDs, totals, continuation statistics, rows and independently
bound resumed cursors, records timing mode 3 and actual file
bytes. Reference timings include its scoped read admission
(unlike modes 0-2 in the existing pinned snapshot), so any
small latency difference must be interpreted accordingly.
Combined learned hot/metadata rich 100K scale suite also
exercises full transactional checks after edits with automatic
selection. Corrected million-game combined suite prepared,
pending smaller-tier evidence.

## Corrected V4 + B06 qualification and direct Reference screen

49325283601 projected 25K Reference comparison passed. Compact
6,840,320 B; complete learned 512-key V4+B06 12,791,808 B
(1.870x); Reference allocated file 101,695,488 B (hybrid
87.4% smaller). All tested pages, independently bound cursors,
counts and explorer outputs matched. Seven timing triples
plus Reference mode. Counted Reference/hybrid ms: early
0.0365/0.6413, middle 0.0498/0.5820, absent 0.0227/0.5318,
all branches 117.874/0.463, persistence 115.882/0.558,
combined 23.966/0.320, event exact 0.0049/0.0033,
prefix 4.658/0.0185, rating range 0.0931/0.0076.
Explorer root 5.713/5.623, e4 4.655/3.716, e4 filtered
12.572/1.301, early 0.376/0.560, middle 88.177/0.509,
absent 90.616/0.543. Reference scope-read overhead included.
Ordinary selective exact-position latency remains above 2x
Reference. Do not claim performance objective met universally.

49325290742 complete original rich 100K passed: Compact
147,542,016 B; V4 learned position 216,330,240 B; complete
219,332,608 B (1.487x). Position build 9.311 s; metadata
0.259 s. Corrected source-derived fixtures had meaningful
counts, including exact event 34,446, rating 9,923,
early 59,449, middle 1. Counted native/hybrid ms: early
259.939/1.975, all branches 1502.124/7.447, persistence
1532.307/7.392, exact event 32.274/0.279, rating 24.911/0.040.
Three measured timing triples. Full learned combined mutable
test passed held snapshot, cancellation, rollback, receipt,
reopen and reconstruction. Thirty paired replacement medians
0.2532155/0.8243055 ms (3.26x). Write tradeoff retained.
The exact candidate 8dd801998146e6e61d1ae3880a176d9048faefb4
is pinned on research/compact-adaptive-native-indexes-combined-scale
for the corrected complete million-game qualification.

## B05 transactional 32-byte material summary candidate

New independent generation/digest-sealed experimental namespace,
same native transaction and preservation across research
configuration. Each record stores saturated role-count intervals,
both pawn square unions, home-pawn intersections and bishop
square-colour reachability. Saturation at 15 expands the upper
bound to 64; unknown nonpawn square planes are universal and
unknown intersections empty. All stored branches are observed.
Stable 120-ID shards hold a 15-byte presence mask and compact
32-byte records, maximum 3855-byte payload. Updates validate
old lane then atomically replace/remove/insert; reconstruction
checks each record, orphan count and digest. Cached borrowed
block access feeds the existing ChessDB Exec MaterialBounds
and material_exclusions/summary_decision logic. Sampling is
only a plan choice. No new interpretation of material, Boolean,
variation, persistence or metadata semantics. Current shared
planner exposes material bounds only; this tier does not claim
standalone fragment/pawn-mask acceleration or temporal pruning.
Optional, separately measured before/after footprint; no default
production behavior change. Qualification suite includes rare
material, pawnless, opposite bishops, terminal material,
Boolean NOT/OR/AND, actual native Reference comparison, and
rich 25K transactional full-reconstruction tests. It may exceed
the projected Compact budget; retain separate Pareto point
rather than mandate this summary in the complete portfolio.

## B04 alternate: direct inverted fingerprint routing

The previous complete portfolio still missed the 2x Reference
objective for simple selective exact-position lookup. Test an
independent conservative alternative to scanning every Bloom
block. Hash the same canonical 40-byte position key; retain
20/21/22 bits at 25K, 22/23/24 bits at 100K. Prefix selects
one LMDB row (10/12 bits), remaining suffix selects a posting
interval using a unary delimiter bitvector (one zero per suffix,
one one per distinct fingerprint/game pair). Store sorted game
IDs bit-packed to the minimum width required by actual max ID.
Fingerprint collisions merge memberships, never overwrite them.
Query uses one point get and two bounded select-zero operations;
exact replay is mandatory. Every pair is checked after compact
copy/reopen, and sampled memberships checked against all-branch
exact-key replay oracle. 30 lookup timing samples plus separate
one-shot verification latency. Both projected and original rich
25K/100K corpora. This is an immutable screen, not a production
format; fixed-width IDs, memory-bounded 25M pair build, dense
fingerprint buckets and mutation design still require qualification.
Compare actual compacted size and complete verification cost
against the existing Bloom portfolio, not merely lookup time.

## Complete million-game portfolio and remaining Reference gap

49327486605 (8dd80199) passed corrected complete million-game
qualification. Real sample game 124, 115 plies, three distinct
nonroot positions. Compact 407,187,456 B; learned positions
637,272,064 B; positions+metadata 698,642,432 B (1.716x).
Position build 31.121 s, metadata 3.303 s. Counted native/hybrid
ms: early 4251.128/1.291 (36,973 matches); middle 4391.973/23.353;
terminal 4472.943/27.306; all variations 4839.196/25.604;
persistence 5015.264/26.264; exact event 299.208/0.0175
(145 matches); rating range 229.135/0.0907 (38,029 matches).
Three measured triples; original imported records, not proof of
complete proprietary source metadata coverage. Full tested parity
and reconstruction/reopen passed. No million-game mutation proof.

49325283601 100K Reference comparison passed. Compact 24,588,288 B;
learned positions 43,950,080 B; complete portfolio 46,829,568 B
(1.9045x); allocated Reference 421,773,312 B (88.9% smaller).
Reference/hybrid counted ms: early .0431/2.1245; middle
.0512/2.6747; absent .0270/2.3240; all branches 588.709/2.735;
persistence 589.614/2.677; exact event .01293/.00983; rating
.70873/.02071. Explorer root 27.798/24.942; e4 20.397/16.635;
filtered e4 57.557/6.391; middle 441.942/2.263. Reference
ordinary exact-position latency gap remains 49-86x on these
counted fixtures. Comparison includes Reference read admission.

## B05 disposition and B04 routed candidate

49327602996 summary tests passed. Projected 100K complete
portfolio with summary 50,298,880 B versus 46,829,568 without
(2.046x Compact, misses target); 25K 13,651,968 B (1.996x).
100K native/Reference/summary counted ms: three queens
711.334/87.605/17.618 (99,950 pruned); pawnless
715.851/129.228/57.640; opposite bishops 656.123/658.403/699.644
(regression); terminal material 747.126/694.439/621.635;
NOT three queens 729.626/89.810/19.591. Keep optional,
not default; full rich 25K combined mutation passed at
18,276,352 B versus 10,911,744 B, paired median .255824/.518323 ms.

49328746920 immutable fingerprint routing passed all projected
and original rich 25K/100K cases. Projected 100K 22/23/24-bit
sidecars 19,111,936/19,615,744/22,515,712 B; rare median
candidate counts 2/2/1; median lookup .197/.226/.283 us;
median one-shot verification 41.451/43.119/23.922 us.
Absent fixture zero candidates all three, lookup .164-.261 us.
Rich 100K sidecars 51,429,376/51,453,952/51,494,912 B;
rare median candidates 5/3/2 and verification
441.974/272.946/70.923 us. Isolated lookup is not complete
query latency. The absence fixture is not a universal FPR claim.

V5 introduces optional same-transaction 22-bit routing instead
of cold Bloom rows, with retained learned hot memberships and
first-mainline continuations. Cold excludes only selected exact
hot keys; collision membership is deduplicated per game before
old/new set difference. Each prefix bucket stores a unary
suffix directory plus bit-packed stable u64 IDs, width chosen
per bucket, and rebuilds changed buckets atomically. Direct
candidate lookup never establishes exact equality; original
query collector/replay still verifies all semantics. Full verify
sorts and compares all reconstructed fingerprint memberships,
and includes routing bytes in generation-bound digest. Build
bounded at 25M memberships, individual bucket at 1,048,576
pairs; no million-game routing promotion yet. Unit tests cover
wide IDs and deterministic collisions. The initial same-run
25K/100K screen compares Bloom, routed and Reference query
paths, plus actual rich transactional edits and footprint.
Bucket rewrite cost may be substantial; preserve Bloom as
control and do not choose routed until paired results arrive.
New V5 namespace is experimental and not a migration.

## V5 routed integration disposition; V6 bounded overlay

49345116509 passed both 25K and 100K projected query and
original rich transactional tiers. 100K projected Compact
24,588,288 B; Bloom 46,829,568 B; routed 47,603,712 B
(1.936x); Reference 421,773,312 B. Rich 100K Bloom
219,332,608 B; routed 203,870,208 B (1.382x Compact).
100K counted Bloom/routed/Reference ms: middle
2.71373/.11799/.05122; terminal 2.52578/.08141/.05865;
absent 2.36321/.06278/.02552; all branches
2.75929/.10734/591.60477; persistence
2.73154/.10091/591.03477; combined
1.31360/.04349/108.08411. Tested candidate counts middle
175 -> 6, terminal 139 -> 2, absent 132 -> 0.
All pages, count-only, resumed cursors, statistics and
reconstruction passed. 25K projected routed 13,209,600 B
(1.931x). Ordinary middle and absent still slightly exceed
2x Reference; dense early 2.070 ms versus .044 ms.
Rich 100K paired durable tree replacement Bloom
.6892625 ms versus routed 5.5156405 ms; corresponding
Compact .1443095/.1588275 ms. Routed write cost unacceptable
as default without further improvement.

V6 replaces per-edit whole-bucket rebuild with bounded
64-entry sorted transactional deltas (11 bytes per change).
Delta is relative to base: inverse edits cancel, additions
and removals validate existing membership. Only threshold
overflow merges and re-encodes one bucket, in the same
transaction, then removes delta. Query merges only relevant
suffix members; no base/delta omission can be treated as
proof of exact board equality. Full reconstruction compares
merged rows against sorted fingerprints, including overlay-only
buckets, and digest includes both namespaces. Tests cover
actual threshold compaction, inverse edits, rollback, sparse
and wide IDs, collision dedup and invalid deltas. Additional
read-side optimization borrows sorted seal key slices and
binary-searches them rather than allocating BTreeSets for
each query. First-mainline row blocks now carry exact u16
cardinalities; standard-start, all-game full-window ID pages
sum shard counts and decode only necessary page rows.
Shorter windows still inspect first ply. All changes use V6
namespace, no production caller opts in. Repeat matched
Bloom/routed 25K/100K qualification before promotion.

## Issue #14 continuation: V6 correction and V7 bounded build

The governing issue is forceply/plybyte#14, including the
coordinator's linked prepared-query/native-observer work.
V6 run 49357402526 failed its 25K first-row codec unit
test: the old malformed input [1,0,0,0] became a valid
one-row encoding after adding the count header. Six other
unit tests passed, including transactional threshold/rollback.
Failure logs and partial artifacts preserved under
failed-49357402526 with SHA256SUMS. Corrected candidate
880d5ec6367fae402ba5c6bcb8b65ab2cf909ffc also stores
maximum first-occurrence ply in each row block: a u16::MAX
window is not an unlimited window for arbitrary long games.
Exact counts can skip decoding only when the entire block
fits the specified label boundary. Corrected hosted run
49359181068 dispatched.

V7 removes the routed 25M total pair RAM limit from both
construction and verification. It spools 12-byte pairs into
4096 fixed fingerprint-prefix partitions, with at most 4092
buffer bytes per partition, one open writer at a time, sorts
one bucket in memory, removes its scratch file after reading,
and builds the same canonical base membership representation.
Verification independently spills reconstructed memberships,
checks every merged base/delta bucket including empty and
orphan buckets, and incorporates both namespaces into the
seal digest. Scratch directories uniquely owned and removed
on ordinary return/error; abnormal termination may leave
scratch requiring cleanup. Explicit 16 GiB scratch budget
and existing 1,048,576-pair per-bucket format bound remain;
these are not a raised all-corpus in-memory cap. Sort payload
is at most 16 MiB per bucket plus ~16 MiB of spool buffers;
whole-process RSS includes existing replay/hot/metadata
and LMDB work and must be measured. Scratch root currently
OS temporary directory, not yet supported user configuration.
Counters record actual scratch payload and peak bucket sort
records in hosted stderr artifacts. Namespace V7 intentionally
separate from older experimental layouts.

Mutation benchmark selects three distinct nonempty trees
with differing mainline lengths (the standard million source
has empty early slots), records source/target/delete IDs and
plies, and adds paired durable 256-record insert/delete batches
and receipt-retry timings. This fixture is different from
the older V5/V6 fixed-record mutation comparisons; use the
paired controls for attribution. New scale suite runs original
public rich 100K and standard 1M, including full transactional
verification. The manifest does not contain a rich 1M tier;
a reproducible derived rich 1M and same-logical projected
1M comparison are still outstanding. No claim of qualification
before CI evidence. Coordinator owns convergence; no merge
or publication authorized. Candidate integration must reconcile
the new row header and V7 seal/overlay with coordinator
prepared and observer paths instead of copying V5 format.

## V6 corrected 25K and V7 original rich 100K checkpoints

49359181068 corrected 25K passed all query and transaction
checks. Median Bloom/routed/Reference counted ms: middle
.62310/.03551/.05064; terminal .69795/.02643/.05431;
absent .64853/.02737/.02502; all branches
.61201/.03614/147.81718; persistence .62156/.03719/147.58948.
Early (418 matches) .59007/.55857/.03913 remains outside
2x Reference. Rich durable replacement Bloom .3437635 ms,
routed .375931 ms; paired Compact .1363335/.1404775 ms.
Projected V6 routed 14,241,792 B vs 6,840,320 B Compact
(2.082x): failed storage target; position-only bytes almost
unchanged vs V5, total after metadata grew. Investigate
actual LMDB physical footprint, not logical payload alone.

49359850258 original rich 100K V7 passed full query and
transaction checks. Compact 147,542,016 B; routed+metadata
203,878,400 B (1.382x); position build 13.564 s, metadata
.362 s. Bounded spool actual peak scratch payload
202,863,156 B (16,905,263 pairs), largest partition 5874
records (93,984 B sort payload); whole query example peak
RSS 277,508 KiB; mutation example peak RSS 425,936 KiB.
Counted native/routed ms: early 364.170/.05409 (59,449
matches); middle 755.984/.12282; terminal 752.639/.08264;
absent 756.386/.05572; all branches 2262.609/.35973;
persistence 2275.170/.37111. Three measured triples.
New nonempty mutation fixture replaces game 1 (25 plies)
with game 4 (94 plies), deletes game 2. Paired replacement
.3493115/1.482095 ms Compact/routed; not directly comparable
to older fixture. Durable 256-record insert 7.253/138.039 ms,
delete 5.465/155.771 ms, receipt retry 1.379/1.541 ms.
Bulk write amplification remains unacceptable as default
without improvement. Full rollback, cancellation, receipts,
held snapshot, reopen, compact copy and reconstruction passed.
Standard 1M job remains outstanding at this checkpoint.

V7 storage-compatible transaction optimization coalesces
cold fingerprint changes by (fingerprint, stable ID) in
a bounded 32,768-entry transient map. Flush before seal
commit, or when budget is full, within the original native
write transaction. Inverse edits cancel; repeated equal
edits error. Each affected bucket processed once per flush;
large merged batches use linear sorted merges of prior
base, persisted overlay, and pending edits, rather than
per-game rewrite and vector shifts. Small edits retain
64-entry persistent delta overlay. No new physical format;
hot membership updates consider only changed observed keys
instead of cloning/iterating the entire selection. Added
actual transaction unit coverage for 256 queued changes,
inverse cancellation, flush, and rollback. Dedicated
same-runner rich 100K bulk suite compares Bloom and routed
with identical nonempty fixture and full post-edit verification.

## Corrected 100K V6 and coalesced mutation acceptance

49359181068 both tiers passed. 100K projected complete routed
47,611,904 B / Compact 24,588,288 B = 1.936x, Reference
421,773,312 B. Counted routed/Reference ms early
.05373/.04356 (59,449), middle .06806/.04798, terminal
.03692/.05320, absent .01835/.02557: all four <=2x.
Rich complete 203,878,400 B; paired durable replacement
routed 1.4812195 vs Bloom 1.5332575 ms (different runner
from 25K; controls .2428485/.235863). Corrected dense
opening count and full query/transaction parity passed.

49363250104 exact 35278e0 rich coalesced batch passed.
Matched Bloom/routed replacement .6637295/.861349 ms;
256 typed insert 37.031495/50.935882 ms; delete
34.914333/47.771156 ms; receipt retry 1.378191/1.655563 ms.
Paired routed Compact .166144 ms replacement, 5.631241 ms
insert, 3.094676 ms delete. Prior V7 same fixture routed
138.039/155.771 ms insertion/deletion (cross-run, not
paired statistical attribution). Full transaction checks
passed. Storage unchanged at 203,878,400 B, after
mutation compacted 203,923,456 B. Writes still slower
than Compact; routed search/space advantage remains.

49364361971 at 3d0e165: all 13 research unit tests and
derive example typecheck passed. Workflow failed later
because ordinary pgn_compare step was not skipped for
unit engine; preserve all outputs, correct workflow guard.
25K footprint attribution isolates actual named-table
page counts before/after metadata and logical prefix
payloads; same raw meta rows copied in sorted order to
independent LMDB, full row parity. This measures page
packing separately from format size, does not modify
source or propose migration. Derived rich/projected
million use repeated public 100K games, not independent
games. No coordinator branch changes.

## Original standard million V7 PASS; projected 25K attribution

49359850258 both tiers passed. Original standard million:
Compact 407,187,456 B; positions 610,840,576 B; complete
672,202,752 B (1.651x Compact, 3.78% less than prior
Bloom 698,642,432 B, cross-run). Position build 39.690 s;
metadata 4.013 s. Actual scratch 785,388,024 B /
65,449,002 memberships; largest bucket 27,283 pairs /
436,528 B sorting payload. Query example peak RSS
893,488 KiB, mutation example 1,328,184 KiB. Three
measured timing triples; native/routed counted ms early
5706.430/.08205 (36,973 matches), middle 5917.594/.18105,
terminal 5916.315/.18952, absent 5929.574/.23160,
all variations 6572.694/.21021, persistence
6571.978/.21191, combined 1064.813/.07217.
No direct million Reference comparison in this run.
Full mutation/reconstruction/receipt/rollback/cancel/
held reader/reopen/compaction PASS. Original before
coalescing: durable paired replace .137279/.904976 ms,
256 insert 3.384/119.801 ms, delete 1.634/400.448 ms,
receipt retry .835/1.040 ms. Coalesced million mutation
qualification remains outstanding.

49365735899 projected 25K footprint reproduced routed
14,241,792 B vs 6,840,320 B Compact. 4096 cold route
values total 3,648,724 B, all <=1410 B; positions
meta 29 branch +1145 leaf +71 overflow pages; complete
36+1675+97. Adding metadata increases physical file
2,306,048 B despite substantially smaller logical row
payload. Plain sorted repack complete meta 19+1721+97
pages (worse), so simple sorted rewrite not recommended.
New same-fingerprint fanout ablation varies suffix bits
9/10/11/12, preserving complete sorted (22-bit fp,ID)
stream and every nonroute row after compaction/reopen.
Measures isolated meta table physical pages with same
phase order and explicitly estimates full file size;
not a valid index/seal or mutable format change. No
new architecture promotion without integrated parity,
write cost and direct query tests. Derived million
rich/projected still running. Coordinator V7 prepared
49364281818 completed successfully; coordinator owns
prepared mutation parity and convergence.

## Pending-gate focused qualification

New standard million mutation-only suite exercises the
coalesced transaction implementation with the already
qualified original source and nonempty fixture, without
repeating the successful broad query timing suite.
Optional summary scale suite covers original rich 100K
and standard 1M with seven material/Boolean workloads
only, paired native controls and full summary
reconstruction. Rich mutation runs compare routed alone
against routed+summary on the same corpus; report actual
incremental compacted bytes and verify rare-queen and
pawnless count queries after each checked mutation state.
No claims before hosted completion. Derived rich/projected
million, and same-fingerprint fanout screen, still pending.
Draft native-profile-proposal.md describes explicit opt-in,
version and older-reader/writer admission, rebuild,
resource/cancellation policy and independent acceptance;
not a public API change or authorized production migration.

## Fixed 22-bit fanout disposition

49370627485 (55d21ab6) PASS: all 1,550,188 distinct
fingerprint/ID pairs and all nonroute meta rows identical
after compact/reopen. Stream SHA-256
92dfdd600db44cdcc48d9e747a5e2a9a9392ff55517264496f595412ef87a26d.
Suffix bits 9/10/11/12, estimated full bytes respectively
15,474,688 / 14,073,856 / 14,110,720 / 14,082,048.
Actual routed complete 14,241,792 B; target 13,680,640 B.
Repacked 10-bit arm is best, but still exceeds target
by 393,216 B. This difference is isolated allocation
estimate, not integrated footprint proof. Reject changing
fanout: 9 is worse, 11/12 bring no meaningful advantage
over existing 10. Retain V7 format and 100K/million
qualified fanout. The 25K is a screening tier; original
OpenSpec explicitly sets 2x accelerated file stretch
for realistic 100K/1M. Keep small-tier miss visible,
do not trade semantic coverage for size or claim all
tiers pass. Further effort should focus on measured
metadata physical packing or explicit optional profile
selection, not speculative fanout or silent field omission.

Focused gates at 9d1bae028349d68460c1cb78909a40f9afccc4b4:
49371589544 coalesced standard million durable mutations;
49371596412 optional summary on original rich 100K and
standard 1M. Both dispatched. Profile contract proposal
is available for coordinator review. No supported
format or public API change in this checkpoint.

## Owner direction: read-heavy profiles and retention before ADR

Owner authorizes Compact and Full optimization research, one native .pb
format; decide retention after measured evidence, then ADR if justified.
Read-heavy use drives the default. Compact's write advantage is niche;
transfer/copy/conversion/staging and storage are its intended niches.
Measure time to ready-to-search including rebuilding indexes. Proposal:
openspec/changes/qualify-distinct-native-profiles/proposal.md.

Compact Next first candidate reuses borrowed facts for kind/attributes
and caps sequential move skipping at 16 before direct lookup and
cursor reseek. Four-arm ordered screen: replay, current native, prior
ordered, Compact Next; 30 measured blocks and page/resume parity.
Research-only, no production planner changes. Full Next count-projection
and aggregate compression work remains outstanding; tool blocked the
initial implementation call, no Full code change claimed.

49365749744 derived projected million PASS. Repeated 1M records,
67,173,850 mainline plies; logical digest
aa0944826abd65f18746a08d204478a17ced6ef4bb33d6aef0ea6734a26ff888.
Compact 367,579,136 B; routed 598,474,752 B (1.628x).
Build 37.385s + metadata 2.825s. Native/routed counted ms
early 2836.229/.10308, middle 5932.188/.58277, terminal
5889.241/.23373, absent 5904.947/.02411. Not unique games.
49371589544 coalesced standard million mutation PASS.
Compact/routed replace .1385775/.874723 ms; insert 256
3.327768/62.207471, delete 1.485352/59.766767, retry
.708417/.966757. Prior routed 119.801/400.448 ms insert/delete
(cross-run). After edits compacted 672,247,808 B.
49371596412 rich 100K summary tier PASS. Before/after
203,878,400/207,351,808 B (+3,473,408); build 8.488s.
Native/summary counted ms three queens 2039.920/27.314,
pawnless 2044.607/117.472, opposite bishops 659.849/705.947,
terminal shape 2147.490/1898.379, NOT rare 2074.047/30.470.
Same-runner routed/summary replace .8538465/.9106685,
insert 50.249/58.731, delete 47.216/55.121 ms.
Summary optional, opposite bishops adverse, million pending.

## Optional material summary standard million PASS; Full Next first execution arm

49371596412 both tiers PASS. Standard million optional
summary 672,202,752 -> 706,883,584 B (+34,680,832 B,
1.736x Compact), summary build 31.633s.
Native/summary counted milliseconds three queens
7356.667/276.073 (389 matches), pawnless
7385.640/599.059 (24,108), opposite bishops
6638.762/6748.555 adverse, terminal shape
7560.046/918.638 (529), NOT rare 7498.844/292.032,
OR 9042.474/653.822, AND 9432.553/1105.827.
Three timing triples; full independent summary
reconstruction and query parity. Retain optional
capability pending measured default portfolio decision.

Full Next first experimental execution arm reuses
existing exact occurrence groups for positive single
exact Exists with AllVariations, ID projection/sort,
all-game standard-start certified domain, persistence
length one. Explicit label filtering includes branch
occurrences and finite windows; mainline cached total
is never substituted for all-variation total.
Canonical query/cursor admission and fallback unchanged;
no production planner or physical format change.
New dedicated projected 25K/100K paired suite compares
current Reference and Full Next on the same Reference
snapshot, both against Compact replay and routed
candidate; count-only and resumed page parity included.
Projected fixtures do not prove variation-only hits;
rich branch coverage and adversarial branch tests
remain mandatory before adoption. Lossless occurrence
storage redesign remains outstanding; no aggregate
compression implementation claimed.

## Compact Next first screen and rich fixture repair

49375881171 projected 25K PASS (24,813 records, 30 paired
blocks). Current native / prior ordered / Compact Next
counted milliseconds early 141.298/136.329/136.273,
middle 143.361/138.461/138.208, terminal
143.858/139.387/139.207, absent 143.791/139.277/139.380,
combined 28.081/28.697/29.030, sparse combined
19.642/19.454/19.513. Root current .00193ms versus
experimental 6.413ms because the existing shortcut is
intentionally not admitted in the ordered research arm.
Do not replace current native planner; marginal incremental
benefit over ordered, 100K evidence pending. Rich Full
49377292728 failed compilation only: verification APIs
return usize, count returns u64. Corrected checked conversion;
original failed log and SHA-256 retained. No performance
result claimed from failed run.

## Full Next projected 25K and bounded shared-key screen

49376686313 projected 25K PASS at ef3affd9. Seven timing
blocks, same Reference snapshot, cross-profile semantic
parity, count-only and resumed pages. Counted routed /
current Reference / Full Next milliseconds:
all branches .03950/189.88656/.04956;
window .02596/45.84929/.04078;
persistence .03678/188.41304/186.73352;
combined .04061/37.08808/37.10345.
Full Next closes single exact branch/window replay gap,
but does not beat routed on these representative queries;
persistence and conjunction remain replay-bound.
Actual complete projected 25K: Compact 6,840,320 B,
routed 14,241,792 B, Reference 101,695,488 B.
Reference still requires substantial space/read benefit
to justify retention. Original rich branch test pending.

Derived rich million 49365742961 PASS; complete
1,980,194,816 B / Compact 1,469,968,384 B = 1.347x.
All evidence archived; issue #14 checkpoint 7711996932
records exact measured query and construction results.
No independent million or dedicated rich mutation claim.

2508188252cf86ef8457d42481d5845c6a4d302a:
lossless FullPacked(2) experimental page layout combines
the prior 16-bit singleton packing and bounded sharing
of complete 40-byte exact position keys for frequent
posting blocks. Delta-coded bucket IDs and length
framing preserve raw posting payload, full original
key/value order and complete round-trip validation.
Screen compares raw, singleton-only, combined packing,
actual compacted bytes and borrowed point lookup
parity/timing on original projected 25K/100K Reference.
49379009341 dispatched. Not native index admission,
mutation support or format promotion. Prior local
ID projection remains uncommitted and unqualified;
do not include in this physical-screen candidate.

## Rich branch-only PASS and Full conjunctive candidate gate

49378190365 PASS original rich 25K, sample game 82,
branch path [99,0], ply 100, move 50, one actual witness;
mainline negative in sampled game. Thirty paired blocks.
Counted routed/Reference/Full Next ms:
branch-only .03685/160.33472/.06809,
finite window .03543/150.03191/.06627,
earlier window .03682/154.64279/.06645,
persistence .04241/160.99024/160.05339.
Compacted Compact/routed/Reference
10,911,744/19,800,064/111,607,808 B.
Local Compact copy 9.583ms, verified Adaptive construction
2.537s, verified Reference construction 9.210s.
Not network transfer measurements.

49375881171 both tiers PASS. 100K current/prior ordered/
Compact Next counted ms early 267.323/255.833/254.934,
middle 583.635/563.469/562.583, terminal
582.686/563.405/562.151, absent 580.332/558.353/558.075,
combined 90.779/94.199/94.761, sparse combined
74.464/79.363/74.264. Incremental improvement negligible;
do not promote entire Compact Next. Preserve root shortcut.

49376686313 both projected tiers PASS. 100K routed/
Reference/Full Next counted ms all branches
.06760/588.12291/.04436; window .03757/140.87304/.04395;
persistence .06785/586.66273/585.61852; combined
.05554/117.55075/119.83440; nested AND
.34531/684.85496/650.61804. Seven paired blocks.
New distinct Full candidate gate reuses existing
required-positive extraction and exact group visitor,
bounded to min(N/4,65536), selects smallest completed
positive candidate list, retains canonical evaluator
and metadata safety admission. No OR/NOT inference.
Focused 100K 30-block screen for persistence,
conjunction, nested AND and fallback controls. No
unqualified ID decoder included, no physical change.

49379009341 projected 25K packed position-table arm PASS.
All 1,538,110 original raw rows round-trip after reopen.
Isolated compacted raw 51,871,744 B, singleton-only
35,422,208 B, combined 31,399,936 B (-39.47% vs raw,
-11.36% vs singleton-only). 4,098 point probes/sample,
2,094 present and 2,004 absent, 30 samples; all raw
lookup parity. Raw lookup is modestly faster; combined
packing wins space and slightly improves lookup over
singleton-only. Not a whole-database footprint or
semantic query result. 100K pending. Do not promote
until physical and integrated mutable/semantic evidence.

## Full gate and packed 100K PASS; frequency-order follow-up

49380413325 exact 1a51b552 PASS, 30 paired blocks.
100K counted routed / legacy Reference / Full gate ms:
persistence .07136/608.92789/.05572;
combined .05917/117.58061/.05410;
nested AND .34735/662.53853/2.81381;
negative 597.98735/596.95089/595.29935;
OR fallback 670.42999/670.72536/672.92968.
Full closes replay gap but nested AND still 8.1x routed.
Likely unnecessary broad first required position scan;
new candidate ranks required positions by existing cheap
directory frequency hints and chooses first completed
bounded list. Missing header is ranked as singleton/absent,
never interpreted as no match. No hint used for membership.
Final canonical query verifies every candidate. New
focused 100K 30-block nested AND and reverse order test;
not yet qualified. No new physical storage changes.

49379009341 both physical tiers PASS. 100K isolated
raw / singleton / shared exact pages compacted bytes
220,094,464 / 189,726,720 / 169,439,232.
All 6,227,361 raw rows byte-exact after compact/reopen.
23.02% reduction vs raw, 10.69% vs singleton.
Median 4,098 raw point probes: 1.28442/1.60772/1.56433 ms.
Combined ~21.8% slower than raw; storage not free.
These are isolated tables, not a native format or
whole-file savings claim. Do not promote integrated
Full storage merely on this evidence.

Transfer interpretation: original rich 25K Compact
10,911,744 B vs Adaptive 19,800,064 B saves 8,888,320 B.
Measured verified Adaptive copy/build from Compact 2.537s.
Simplified transfer crossover ~3.5 MB/s (28 Mbit/s)
if the destination needs to rebuild and direct Adaptive
transfer needs no equivalent verification/build cost.
This is an illustrative model from local measurements,
not measured network transfer. Archive/copy use without
rebuild still saves bytes. Read-heavy users should not
trade query latency for infrequent writes.

## Frequency-ordered Full and direct witness results

49388336159 PASS, exact 023ec4543bd6e2c98ffc189e3423fdfda4cea3d5,
100K, 30 paired blocks. Counted routed / Reference / Full
ordered gate ms nested AND .385950/663.802271/.059711;
reversed .384780/654.863387/.059849. Full is 6.46x faster
than routed for this selective conjunction, but ordering
is a transferable planner improvement, not a unique
capability of the Full index. Prior Full gate 2.81381ms
was from a different run.

49390042205 PASS, exact b9bfe1020f5bc1419e4c3f477af89bad64442a1b,
rich 25K, 30 paired blocks, first/all evidence exact parity.
All-witness batches routed/Reference/direct Full ms:
64 roots .387816/.387551/.450571;
64 terminals .402128/.392408/1.061239;
66 branch/window probes .389193/.389719/.823781.
First-witness batches similarly adverse. Reject this
direct witness path for tested single-record workloads;
no claim for unmeasured cross-record occurrence analytics.

Adaptive ordering follow-up: use current hot posting
cardinality headers and cold unary-range length adjusted
by bounded delta to rank required positive exact targets.
No additional storage; hints schedule only, exact merged
candidate visitor and canonical verifier remain authoritative.
Keep existing single-target and Bloom paths unchanged.
New same-snapshot Adaptive order arm (mode 5) versus
old Adaptive and ordered Full on both conjunction orders,
30 paired blocks. No new speed claim until hosted result.
Prior blocked ID-only decoder changes excluded.

## Full distinctive corpus-wide evidence benefit; rich 100K scale follow-up

49392897445 PASS at 2654c8226d1bbe6ce0077629d26d9f41ab475ce4,
original rich 25K; 30 paired blocks; complete ordered
witness counts and field digests match canonical replay.
Adaptive candidate stream + replay / Full direct stream
median ms: root (25,184 witnesses) 183.090038/4.193495;
early (14,310) 105.231084/2.399253; early finite window
23.379375/2.388666; rare branch .013062/.014889;
branch window .011204/.014819; mainline absent
.011390/.014524. Full has a genuinely distinct dense
cross-record evidence advantage (43.7x/43.9x/9.8x)
under the measured execution paths, unlike individual
game witnesses. No general search superiority claim.
Compacted 10,911,744 / 19,800,064 / 111,607,808 B
(Compact / Adaptive / legacy Full). Full costs 5.64x
Adaptive size. Further research is justified, not yet
profile retention or format approval.

Scale follow-up uses actual original rich 100K, not
repeated 25K, adds root/e4 mainline-only and finite
mainline window evidence, preserves all previous
all-variation and rare controls and 30 paired blocks,
records actual copy/build and compacted bytes. Existing
25K qualification remains immutable. No new result yet.
Adaptive frequency order run 49392007422 still pending.
Unqualified ID decoder remains excluded.

## Adaptive ordering PASS; selected dense evidence alternative

49392007422 PASS, exact 31580e12ba8c4a06d36f182fb0b9612bf053dac5,
100K, 30 paired blocks. Counted old Adaptive / ordered
Adaptive / ordered Full ms nested AND .375262/.081684/.058372,
reversed .377086/.083126/.056120. Adaptive 4.59x faster
without additional bytes; Full advantage now only 1.40x
on original order, 1.48x reversed. Preserve transferable
ordering optimization subject to coordinator integration
and broader admission/mutation qualification.

New offline dense occurrence alternative: learn up to
17 exact positions (root/e4 explicitly, others by
512 evenly spaced samples, first 16 plies). Build selected
all-variation occurrences from authoritative games, using
existing lossless native posting codec, bounded stable
128-ID groups and 64MiB group budget. Separate experimental
LMDB table, full raw roundtrip after compaction/reopen.
Compare Adaptive candidate+replay, Full direct groups and
selected dense evidence with Adaptive fallback for uncovered
positions against canonical complete evidence digest.
Original rich 25K, 30 blocks, root/e4 mainline and all-branch
controls, rare branch fallback; report actual isolated bytes
and build cost. Sum with Adaptive bytes is an estimate,
not integrated native file measurement. Immutable offline
screen only; no stale/mutation admission or production
profile changes. Prior uncommitted ID decoder excluded.
Rich 100K Full witness 49394699566 still pending.

## Full original rich 100K evidence PASS; dense prototype repair

49394699566 PASS at cb4c2f727079e5c1e44ca49bea8aa4431f867c42.
Actual original rich 100K; 30 paired blocks, all exact
ordered witness digests equal canonical replay.
Adaptive / Full median ms:
root 2080.692321/22.205376 (128,150 witnesses);
e4 1269.231988/13.449514 (76,640);
e4 finite window 212.743799/13.398179;
root mainline 693.862757/20.529339;
e4 mainline 417.957538/12.292250;
e4 mainline window 81.299062/12.354376;
branch 4.448094/.029074 (88 games, 90 witnesses);
branch window .854839/.026579;
mainline target .544492/.019034 (2 games).
Compacted Compact/Adaptive/Full 147,542,016 /
203,878,400 / 1,102,921,728 B. Verified local
Adaptive construction 24.090510069s, Full 132.046829705s,
Compact copy .099554087s. Strong analytical advantage
for tested workload; Full physical cost 5.41x Adaptive.
No claim for other queries or production readiness.

49395447900 dense prototype compiled and built, passed
compacted raw-table comparison, then failed on the
first subsequent prefix iterator: OS EINVAL at
dense_evidence.rs:217. The read transaction opening the
reopened table DBI was dropped rather than committed.
Repair commits this read transaction as UnifiedLab
does, preserving the same codec and benchmark.
Failure log and original artifacts retained and checked.
No dense latency or storage result claimed before rerun.

## Prepared Adaptive witness stream

The earlier corpus evidence benchmark compiled the same
ReplayPlan separately for every Adaptive candidate.
The mode-4 research arm compiles once, precomputes header
demand, resets the same replay state for every eligible
record, reuses scratch, and streams the canonical witness
slice without an extra copy. Scope remains the admitted
single exact length-one AllWitnesses query. Compare old
Adaptive, prepared Adaptive and Full with identical
complete field digest, on original rich 100K, 30 paired
blocks. No storage change; no new measured performance
claim before hosted qualification. The corrected dense
25K run remains independent. Prior unqualified local
ID projection is excluded.

## Selected dense occurrence proof at rich 25K; scale and coverage

49397911853 PASS at 4783df90ccb52d82c076b1d7711b2617053557ef.
Original rich 25K, all nine complete canonical evidence
digests equal, 30 paired blocks. Adaptive/Full/selected
dense median ms: root 240.383743/4.870474/2.126663,
e4 137.655753/2.800443/1.244158, e4 finite
32.963997/2.784108/1.242761, root mainline
222.153149/4.839950/2.098708, e4 mainline
126.571755/2.775842/1.240322, e4 mainline finite
27.214275/2.786959/1.246984. Rare branch
.017377/.022442/.017423; fallback retained.
Isolated compacted dense table 999,424 B, 3,310 rows,
70,995 occurrences, 360,164 payload bytes; construction
.643582729s. Adaptive 19,800,064 B; estimated combined
20,799,488 B (+5.05%), versus Full 111,607,808 B.
Dense root 113x Adaptive and 2.29x faster than Full
on covered target. Sum is only an isolated-file estimate,
not integrated native footprint. Immutable prototype;
no transactional maintenance/admission claim.

Follow-up original rich 100K, 17 selected positions
unchanged. Four-arm rotated 30-block comparison with
old Adaptive, Full, dense+fallback and prepared Adaptive
(mode 4). Dense uncovered path uses prepared replay.
Add 12 depth-stratified exact positions from records
excluded from the 512-record training sample (three
unique positions each at plies 2,4,8,16), without
choosing by accelerator membership. Explicit coverage
flag and source game/ply in evidence. Heldout sample
is a controlled coverage screen, not an estimate of
real-world query frequency. No integrated layout or
new performance claim until measured. Existing prepared
100K run remains independent; earlier unqualified local
ID projection excluded.

## Missing rich million mutation gate

The previous derived rich million qualification
49365742961 established full reconstruction and query
parity, not durable mutations. A focused new workflow
realistic-routed-derived-rich-mutation imports the
original rich 100K, derives the same ten-copy rich
million corpus with canonical digest, then runs only
the existing coalesced routed/Compact transaction
screen. No repeat of the completed query experiment.
Measure full typed-tree replacements, durable 256
insert/delete batches, receipt retry, rollback and
cancellation, pinned readers, reconstruction, reopen,
compact copy and stale generation fallback. Preserve
actual footprint, scratch and RSS evidence. Repeated
corpus remains a scale control, not one million unique
games. No new results before hosted completion.

## Three final outstanding research gates PASS

49398488568 PASS at e0ae09d7688d06d77dd7dc9b695a0518444e7979.
Original rich 100K, 30 paired blocks, full evidence parity.
Old/prepared Adaptive median ms root 2109.860747/2078.276424,
e4 1298.098350/1273.870503, finite e4 211.523264/194.145417,
root mainline 702.838430/674.064142, e4 mainline
419.181048/402.409666, finite mainline 80.148813/65.111575.
Worth retaining bounded plan/state reuse; no replacement for
direct occurrence evidence.

49399170983 PASS at e9dab52fd5bc50527e96f37d695b074f71890d61.
Original rich 100K, 21 workloads, four rotated arms, 30 blocks,
canonical complete witness digest parity. Prepared Adaptive /
Full / selected dense median ms root 1617.930636/18.458454/8.854569,
e4 1001.847903/11.211674/5.495957, finite e4
173.169087/10.910227/5.364544, root mainline
525.800257/16.752728/7.293199, e4 mainline
327.575385/10.201123/4.544291. Isolated dense table
4,726,784 B, 13,156 rows, 376,389 hits, 2,077,564 payload B,
build 5.211988337s. Adaptive 203,878,400 B; estimated combined
208,605,184 (+2.32%); Full 1,102,921,728 B. Coverage only
2/12 heldout positions, both at ply 2; 10 uncovered replay
fallback, not a real workload frequency estimate. Full retains
distinct advantage on arbitrary occurrence queries (including
88-game branch: prepared 3.303081ms vs Full .033926ms).
Recommend optional dense accelerator, not removal of complete
occurrence capability without owner decision. Isolated estimate,
no integrated transactional dense qualification.

49399804486 PASS at 6dbf06724326dc82d31ca9d0735ae0a82d3f1e33.
Derived rich million canonical SHA256
b4058c41ba36328a52d70f673116092b3358209d88f367f2d44deae7217ffcc3
matches prior query qualification. Compact/routed bytes
1,469,968,384/1,980,194,816; postmutation routed 1,980,243,968.
Position build 97.153610016s; 30 paired durable replacements
median .188620/1.079179ms. 256 insert 5.645686/157.935932ms,
delete 3.034334/151.922647ms, receipt retry
1.341319/2.003255ms. Rollback/cancel/receipt/pinned reader/
reconstruction/reopen/compact copy/prior copy/stale fallback
all passed. Ten repetitions of rich 100K, not independent
million. Write overhead remains real; read-first policy unchanged.
No production merge or format decision. Coordinator now requests
separate shared annotation contributor migration; no mixing of
dependency pins or unqualified ID-only decoder.
