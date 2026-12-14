# Engineering design and experiment gates

## Authority and baseline

PlyByte production candidate bfd066974d6709604c125054a4e0f1bf3e6a5e86;
bench-only replay e84506fe57fda3896af05352750a0670367c75fa.
ChessDB published 0.4.0 tag 86bdaeb75f037595f6a580a410e8b636ea8bb2b3.
GigaChess 0.5.1 tag 77d860fa7750a26a4ddac70a98a20f5616c75d9b.
Official SCID comparator 4a0d935680980ef135db089d7292bac18f76b1ca.
Brett comparator 61cf21fa7f9a05f7031df5287e20b04741d9a7be.
Read public comparator architecture only for this independent PlyByte program;
implement original algorithms from public semantics and chess invariants.
Do not distribute comparator code or send comparator implementation into
ScidVault's restricted clean-room workspace.

Completed run 49234644353: 100,000 standard mainline records, 6,717,385
plies, identical ordered UCI digest 6b6afd2db17db829. Median milliseconds:
PlyByte Compact raw words 42.633929, checked fast replay 275.941698,
checked full replay 306.765740; official SCID GameView 124.128081, owned
game decode 287.367573. Reference replay comparable to Compact.
Raw words and UCI replay are different sinks. The replay benchmark includes
MoveEvent projection and output digest; it is not an isolated board-update
measurement or proof of any particular microarchitectural cause.

Compacted 100K Compact 24,588,288 B; Reference 421,675,008 B.
Position-index 311,197,696 B; secondary 66,535,424 B; fragment-summary
19,353,600 B; moves 16,371,712 B. SCID SI5 companions 13,066,115 B.
Only the projected mainlines are included, not full rich annotations.
94.2% of the Reference compacted file is in those three accelerators.
Existing P3 research: docs/p3-position-index-research.md and
openspec/changes/research-chess-position-indexes/tasks.md. Run 47224222068
built a separate 1.274 GB index for 55.54M distinct positions at 1M games,
with selected-key parity; not equivalent to current mutable Reference.
Reuse prior singleton-page and ordered streaming work rather than redoing it.

## A. Replay and scan recovery

A01. Attribution: compare borrowed word streaming, checked full/fast,
trusted full/fast on explicitly verified snapshot, and isolated same-sink
transition vs observation costs. Use paired A/A2/B, shuffled blocks, fixed
thread count, compiler flags, cache states. Measure cycles/ply, instructions,
branches, cache misses when runner permits, allocations and actual bodies/
positions visited. Report unsupported counters rather than fake numbers.
Experiment a41138aa adds verified-snapshot trusted replay and final FEN
parity for all games plus sampled intermediate FEN checks. It is test-only.

A02. GigaChess: audit play_fast, make_move_fast, make_move_hinted,
king_safe_hypothetical_role, piece lookup, MoveEvent::from_validated.
Check duplicated mover/destination/capture lookup; fuse demand-selected
move event with forward transition, avoid constructing Undo when never
unmaking, specialize hash/checkers only when required. Existing trusted
replay_moves2_trusted maintains full state; do not duplicate it gratuitously.
Trusted production entry requires explicit validated-stream provenance,
snapshot and start binding, corruption policy and checked fallback; an
arbitrary imported or corrupted file is not trusted. No board ABI changes.
Test null, EP, all promotions, Chess960 overlapping castling, counters,
rights, legal EP, hash/checkers when demanded. Prove zero regressions in
existing chess primitives and downstream consumers.

A03. ChessDB Exec: compile exact atom reachability using existing
GigaChess ReachSignature (home pawns, total men/pawns, promotion budget)
plus independently proven rights and pawn invariants. Current
CompiledBoard::future_impossible and cached variant early-return without
material bounds and handle only Material, All, Any; Exact does not inherit
these proofs. Only necessary conditions; no false exclusions, no inference
through Not; line-local reachability must never exclude siblings. Nonstandard
starts, analysis/null and variants require proof or conservative fallback.
Avoid repeating invariant work on quiet reversible moves: epoch-based
rechecks, bitboard masks, target side-to-move check before equality, and
active-window arithmetic. Use original implementation, not SCID code.
Compare per-clause proof counters and exhaustive witness digests.

A04. ChessDB Exec: mainline membership-only specialization. Current
SharedWalk::line constructs OccurrenceRef, calls observe_native, decided
and line_exhausted per ply, and carries branch/checkpoint machinery even
without variations. ReplayState::observe_impl checks endpoint structure,
iterates clauses, computes labels and persistence; decided and
line_exhausted repeat Boolean evaluation. Compile single exact/mainline
and simple material/fragment kernels, fused observation/stop result and
active clauses; no witness/branch allocation on ID-only lanes. Keep
reference interpreter independent. Support all windows, repeated positions,
negative/OR semantics, evidence, terminal queries via correct specialized
or fallback lanes. Poll cancellation at bounded intervals with explicit
latency tests; preserve checks on external operations.

A05. PlyByte: general execute_query_page scans header table, fetches
record_kind and optional attributes per ID, then summary and moves through
separate LMDB gets. Benchmark aligned cursors/ordered block scans, borrowed
headers + move streams, certified all-game scope and direct plan selection.
Do not assume sparse ID alignment; prove corruption/missing-key handling.
Reuse native parallel machinery across bounded ID ranges, same snapshot
generation, one/four workers, deterministic ordered merge, cancellation and
memory cap. Predicate-specific summary gates rather than broad header
decode; exploit metadata intersection before any body read. Measure compact
and personal before optimizing the large index.

## B. Compact index portfolio

B00. Inventory current live namespace bytes, entries, leaf fill,
frequency distribution, singleton vs rare vs dense, occurrence vs
distinct-game counts, build scratch and mutation write amplification.
Current mutable code: 40-byte full keys for repeated positions, 48-bit
collision-verified singleton routing per LMDB key, 128-ID-range blocks,
delta-varint game/ply/path/next, four cached statistic scopes each eight
u64 per continuation. Do not claim exact percentage attribution within
position-index until measured. Metadata duplicates legacy lowercase and
canonical-folded per-record keys, and stores numeric/duplicate keys.
Prior sealed P3 singleton pages are not the current per-key mutable layout.

B01. Packed transactional position routing: sorted fingerprint buckets
with many singleton entries per value, bounded splits/merges and restart
points, independently replay verified complete semantic keys on all
candidates. Compare 40/48/64-bit routes and forced collisions; no exact
identity from hash alone. Compare singleton omission plus conservative
cold candidate filters. For repeated keys use dictionary/key-prefix
sharing. No second copy of every position unless measured benefit.

B02. Adaptive membership and occurrence columns: separate game IDs,
ply, repeated occurrences, variations, next move. Tiny sorted lists,
delta/bitpacked blocks, Elias-Fano/partitioned Elias-Fano, Roaring,
dense complement/runs for ubiquitous keys; choose actual measured encoded
bytes and intersection/seek latency. Derive next word from stored moves
where cheap; don't duplicate path/continuation for membership-only
workloads. Retain exact occurrences on demand; no discarded evidence.
Maintain bounded mutation blocks in same LMDB generation; no external
authoritative index, no full rebuild per edit.

B03. Hot opening index: bounded frequency/depth/utility-selected hot
positions; exact counts, first-occurrence continuation statistics,
compressed memberships where justified. Independently compare existing
101-position cache, root aggregate, depth windows and automatic hot
selection. Cold exact queries use conservative filter + verified replay,
not empty result. Aggregate scope semantics, per-side ratings and
invalidation must match ChessDB, not legacy aggregate approximations.

B04. Cold candidate index: test bit-sliced Bloom signatures by game or
ID block, partitioned by game phase, with complete canonical semantic
hash and conservative branch coverage. 8/10/12 bits per distinct position
and measured saturation/FPR; 10 bits per occurrence at 6.717M plies is
~8.4 MB theoretical payload, before overhead and extra roots. Compare
packed short-fingerprint game posting directories and phase/pawn
partitioning. Exact collision/false-positive verification against stored
moves. A mutable block must be rebuilt or use safe deletion handling
within the same transaction; never clear bits that another live game
needs. FPR/false positives may cost time; zero false negatives mandatory.
Benchmark rare, absent and late positions, not just opening queries.

B05. Chess-specific reachability summaries: existing FragmentSummary/
EarlySummary and sparse profiles already exist. Compare 16/24/32/56-byte
projections, home-pawn irreversible event order, final material lower
bound and promotion allowance, stored opening-prefix dictionary learned
from corpus (not copied from SCID), terminal code and phase min/max.
Build transactionally and version/verify; use bounds only when they
prove impossibility for the requested scope. Test custom starts,
underpromotions and all variation branches; no global pruning from
mainline facts on variation queries.

B06. Metadata: dictionary-to-canonical-folded entity ID plus packed sorted
postings/CSR-like immutable chunks with bounded mutable overlays, numeric
columns/bitmaps and direct rank/select. Unify duplicate lowercase/folded
names only when exact legacy/ChessDB semantics survive. Count from
maintained exact cardinality. Compare Brett's small sidecar and prior
ScidVault public F03 measured architecture, not code transfer from
restricted research. Include long/Unicode/unknown facts, duplicate
detection, exact/range/prefix and combined queries.

## Acceptance and optimization objective

Screen isolated candidates at 25K; promote at 100K and 1M with realistic,
rich annotations, synthetic/adversarial distributions. Preserve current
Compact/Personal/Reference as control arms. Measure post-compaction actual
file bytes, allocated writable bytes after representative mutations,
peak build scratch/RSS, build/import time, open/reopen, warm and file-local
cold latency, first page no-count and counted, deep cursor, count-only,
opening preparation and statistics, full memberships, annotations and
witnesses. Include selective/absent/dense exact early/mid/late, material,
pawn, mirrors, Boolean combinations, persistence and variations. External
comparators only admit equivalent semantic projections; report validation
and materialization differences. Use the actual released external pins.

Research stretch: accelerated file <=2x current Compact for realistic
100K/1M, and near current Reference latency (<=2x for selected common
indexed workloads, not just root), no material regression on advanced
queries; aim <=1.1x Compact where feasible. Also screen full exact coverage
packed indexes for >=4x accelerator-byte reduction vs current Reference.
These are research goals, not claimed achievable results. If no candidate
dominates, report measured Pareto frontier and precise structural limits,
do not silently drop cold coverage or change semantics. For replay seek
SCID parity or better at equivalent work, with quantitative ablation
of all remaining costs; never weaken correctness to meet speed.

No adoption until independent full correctness, forced-collision and
malformed-data tests, all existing native/ChessDB conformance, atomic
commit/abort/crash/receipt, cancellation, stale cursors, snapshot read
during mutation, compaction/reopen, Windows ownership, MSRV and six
platform package qualification. Pair old/new on same host and corpus,
minimum 30 samples for decisive small-tier timing gates, A/A2 controls,
median/p95 plus paired confidence and absolute latency. No arbitrary
outlier removal or declaring noise without control. Maintain exact
revision/run/raw evidence and explicit rejection reasons.
