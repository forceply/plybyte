# P3 — final native search and extensible index architecture

## Accepted baseline and scope

Independent optimized Material source: CBVault
252ea14d50392a7daf08a700238a60d17b584730. Acceptance docs at
f32b19d3a5b3bfe3fef4cc0987803fe3d827c886, especially
material-search-final-qualification.md and material-search-acceptance.md.
Contributor roadmap PR17 head 6863e4bd041f2cbb5357a297f2b62262954b4681
(search-roadmap.md), read as the roadmap, not a finalized classifier or
wire API. Preserve Tulio Vianna attribution. No attempt to reproduce
underpromotion omissions or the proprietary backward classifier.
Blocked, Not blocked and Tablebases remain explicitly unsupported.

The exact P0 experimental native candidate is
a3cc8acf6d9239f105ec2300eb8a36078bbba0e9, pinned common contract
a8226404199d97de4160e0cd15ee8588090c18eb and CBVault experimental reader
9a11eed03b600be7dd110165fa478233064dbb4e. Its coordinated final gate report
is c0655c13c8b78df98b9f838891f82ec80333879d,
docs/coordinated-native-final-candidate.md and JSON: ten workflows,
34/34 jobs, 42 paired workloads per 25k/rich tier, selected million corpus
and independent licensed acceptance. Preserve this source as the
release-candidate dependency; the P3 future extension branch is a
separate internal qualification prototype on c0655c1, not a replacement
P7 dependency. Do not reopen official LMDB 1.0.3, Heed3 0.22.1, 4 KiB,
GigaChess 0.3.1, Board96 or moves2. No new physical tables or schema.

P0 already incorporated the practical native fragment/exact paths,
material count bounds, early-prefix coverage, material transition caches,
projected headers, replay pruning, shared expression truth evaluation,
adaptive strategy, and bounded per-record witnesses. Do not transplant
the obsolete parallel P3 Material scanner. Prior practical independent
review fac5ed16a792461422ae36710f830baa0b650e4e and native Material
handoff 6f6079c765b544b2760e7f0cc45b5738e8b32092 are recovered in
this branch's docs; the historical source/receipt branches remain intact.
The earlier qualification of 204 full ordered oracle vectors x six
native execution arms and nine shared Material unit tests remains valid
for its exact shared pin 28b6091. P0's later exact candidate gates qualify
the authoritative expression contract. Keep independent record
Exists(A) AND Exists(B) distinct from Exists(A AND B); Not(Exists(A))
is not Exists(Not(A)). All leaves validate before execution.
FEN-relative and record-relative inclusive labels, initial ply zero,
null plies, custom starts, Chess960, legal EP, promotion/underpromotion,
branch prefixes and branch-local persistence are already shared
contracts. No silent pagination or count omissions. Bounded witness
projection remains 16 MiB charged allocation, max 64 existential
clauses, path <=256 components. Native streaming witness-page cursor is
not yet implemented; do not imply unbounded evidence retrieval.

## Recovered scale evidence

P3 run 47614099308 is completed success 4/4 for b654513998f045bdf46e2b51e3922a222bc5bdc8.
3,410,497-game corpus archive SHA-256
95884872953a86451e37ec99c4f4ebcb9070e5914d2e154ab7a6996ec29458aa.
The exact aggregate report is already in P0's committed
research/shared-api-poc/evidence/native-47614099308/material-final-scale/report.json.
No expensive Material or practical search experiment rerun. Complete
ordered membership and first/all occurrence digests agree across the
six native arms and accepted CBVault membership for all eight queries.
Full raw original public Actions ZIPs (including per-run CBVault IDs)
preserved in P3's benchmark-work/p3-material-final-47614099308 directory:
standard.zip 16,928,118 B, SHA256
9847af994d299ea021ca3d4890be707af1b64ddda7d37a717cdbe04b2edb6bdc;
scale.zip 58,274,836 B, SHA256
3aadf30216afe42ea9bbae0751b19262a5c7144a408fb6fb60a57c993cf18057.
73 original members per archive hashed by streaming; both report objects
verified identical to P0's canonical committed JSON. Retain those raw
archives as evidence, not disposable build files. Git stores compressed
individual timing/build/resource receipts and hashes under
benchmarks/lmdb-qualification/evidence/p3-final-scale-receipts.
Raw ZIPs deliberately not duplicated in Git. This is reproducible
public corpus evidence, not licensed Mega data.

First-hit 3.41M one-worker median seconds, same isolated runner, same
membership and output policy:

| Case | CBVault | native uncached | native auto | replayed bodies (auto) |
|---|---:|---:|---:|---:|
| Rook ending | 22.489 | 30.905 | 4.999 | 421558 |
| Pawn ending | 22.771 | 31.655 | 3.077 | 192574 |
| Backward pawn ending | 23.864 | 32.602 | 3.537 | 192574 |
| Passed, not doubled, length 3 | 21.735 | 28.721 | 23.006 | 3410497 |
| Signed difference | 21.581 | 25.975 | 18.289 | 2457363 |
| Combined total | 19.249 | 23.937 | 7.071 | 770145 |
| Early window | 1.503 | 3.644 | 2.380 | 3410497 |
| Symmetry | 4.888 | 7.991 | 7.097 | 3410497 |

Same-file combined all-witness seconds separate auto / fused replay /
fused auto: rook + Nf3 20.933 / 29.140 / 6.611 (203125 IDs);
metadata + ending + rook .708 / .788 / .236 (3933);
short persistence .689 / .736 / .585 (22109);
variation + rook .881 / .803 / .309 (5637). Exact endpoint digests.
Compacted Personal 3,814,858,752 B (~1118.56 B/record). Builder wall
1646.908 s, includes existing import and compaction steps; don't claim
extra-index construction cost from it. Durable 10-cycle medians us:
insert 2234.603, metadata 659.543, annotation 513.089, body replacement
897.479, delete 2009.768. Existing summary storage, not optional new
index maintenance. Raw per-operation samples retained; sample medians
are not population p95. No new physical overhead.

Optional pawn mask 13,641,988 logical bytes, 67,108,864 Vec capacity
bytes, build 19.344 s, scan 18–25 ms. Passed/no doubled possible
1847182 / actual1440397; backward 2293168 / 1972518; not isolated
3410497 / 3389170; doubled 2324511 / 1170308; not connected
677992 / 615998. All positive witnesses retained. This is an in-memory
necessary-condition experiment, not an end-to-end persisted index
benchmark. Do not make mask or material postings mandatory. Broad
passed, symmetry and early are genuine residuals in the isolated arm;
P0 final specialized Material paired rich comparison against its legacy
execution passed all six cases (47649922154); not an assertion that
the final shared native API has a new 3.41M paired performance receipt.
No new claim of cross-worker superiority. Keep postings for selective
exact targets when coverage/estimates justify; avoid global ordered
batching (earlier million 6–8% gains with short-query regressions);
no new engine/driver research.

## Annotation and medal execution

Roadmap's first future page is stored annotations. Text1/Text2 and
whole-word combination and blank handling are unresolved; do not
invent query text semantics. Current native logical Line/Annotation
contains initial comments, before/after text and NAG u16, plus
variation-moves. Native facts don't contain a normalized medal field.
Physical CBVault Kind/type numbers stay adapter-private.

Prototype (cb215d9, e7b70db, 8e69484) uses the existing split LMDB
annotation column. A borrowed, bounded parser streams UTF-8 strings,
symbols and canonical (variation path, optional line-local node)
locations from existing bincode-varint bytes; validates counts, UTF-8,
path and node order, path existence, line length and trailing bytes;
no owned game or copied text. Variation descriptors validated by
existing compact-record visitor, capped at 16 MiB charged descriptors;
column max 16 MiB, paths max 256 components. Decode failures propagate
Corrupt, cancellation propagates Cancelled; callback results provisional
until successful complete validation. No payload parsing for the cheap
row-presence screen, existing annotation/variation row keys supply a
coarse necessary condition without adding any index bytes. Full decoded
presence can distinguish text/symbol/variation. Row presence alone is
not a proof of a particular text or NAG. Missing row is confirmed
absence in stored representation only. Native supported fields do not
imply source completeness. Shared Fact::Value(false) is known absence;
Fact::Missing is unknown/unavailable, Undecodable and Unsupported
remain distinct. Use shared strong Kleene truth. No known source
annotation fact from edited/normalized stored data unless provenance
and coverage are established. Unsupported leaf rejected at preflight
even under NOT or a short-circuited branch. Need not decode annotations
for unrelated metadata/position clauses. No new stable public types.

| Roadmap feature | Native treatment |
|---|---|
| Text, any text, symbols, any symbols | borrowed strings/NAGs; use shared Needle only after text semantics agreed |
| Variation presence | existing variation-moves column; validate payload if exact decoded fact required |
| Position, Chess960, deleted | existing start and typed record/variant facts; deleted IDs excluded from live eligibility, no fake annotation bits |
| Colours, training, multimedia, diagrams, piece paths, critical positions | unsupported as typed features until lossless logical import/representation exists |
| Logical medals | unsupported; source header and move-level mappings/provenance not established |

Medal API requirement: shared logical enum (no physical type numbers),
per-source coverage and provenance (record-header vs move-level,
original format and mapping revision), explicit supported known-absent
vs unknown vs undecodable; conjunction of confirmed medals only when all
are requested. Any raw source bit belongs in adapter diagnostic evidence,
not a cross-backend public medal identity. Classic 16-bit mapping past
bit 8 and 2CBH header location remain unresolved per roadmap. Do not
pretend native current NAGs encode logical medals. No lossless import
of the future annotation kinds or medals yet.

Planner: header decision -> optional safe candidate proof from exact
postings, summary masks or annotation column absence -> selective
annotation decode and/or one shared native replay -> final shared
truth and bounded attributed evidence. Evaluate only fields needed
under boolean clauses. Choose cheap/selective annotation stage before
or after replay based on measured selectivity and cost; never a
hard-coded exclusion of records lacking annotations. Keep same-board
and same-move annotation conjunction explicit, record-level independent
witnesses separate. Future persistent mask (one logical byte/record for
basic kinds) competes with current sparse rows and existing facts; no
recommendation until native scan, true storage, mutation and latency
cost measured. New same-file smoke/rich benchmark compares borrowed
vs owned all text/symbol/path digests and presence on all records and
a deterministic 1/32 selection, records row-screen candidate counts and
timings, and builder's physical table bytes. The 1/32 selection is
synthetic, not a real metadata selectivity claim. No persistent mask
introduced, therefore added physical storage and maintenance zero.
New qualification workflow pending; do not relabel prototype as
production annotation search.

## Static Attack and Strategy

PR17 direct attack/defence count is geometric, not engine evaluation.
Prototype direct_counts calls GigaChess attackers_to with actual
occupancy and intersects role planes. No legal move generation or
unnecessary check caches. Counts direct geometric attackers including
a pinned man's geometric ray; roadmap phrase "pins not counted" still
requires explicit clarification (no extra pin/x-ray motif versus
exclude geometrically pinned attackers). Don't silently infer a
legal attack definition. Target role/side/square, role-count ranges,
extra attackers/defenders and exactness belong to a shared compiled
BoardAtom, not backend-specific selectors. Static role and square
eligibility can short-circuit before ray evaluation; compute attack
geometry only if requested. Strategy themes compile to independent
existential clauses with their own windows/persistence, not a
simultaneous board expression unless explicitly requested. Reuse
shared material predicates for passed/backward/symmetry/bishop themes;
space, outposts, pins etc need classical definitions and oracle.
Evaluation-dependent Win, Only move, Successful defense, Sharp etc
remain Unsupported.

Safe existing proof: required target role/square must be in ever mask,
individual required role maxima may bound attack count (including
promotion). No union of squares proves simultaneous rays or attack
counts; unknown bounds retain replay. Promotion-aware role bounds,
custom initial positions, mirror orientations, variation scope,
and prefix coverage use the same conservative contract as Material.
Do not add attack-pair postings or tactical motif indexes without
a qualified definition and paired empirical benefit.

## Manoeuvre execution design

PR17 proposes <=16 steps, square wildcards, bounded move distance,
ordered/unordered witnesses, color mirror and negative whole-game
query. Do not finalize its grammar now. Existing SharedWalk/ReplayPlan
is the single authoritative traversal. Add optional move-event
consumer with before, encoded word, after, shared MoveLabels, source
record, path and ply; static-only plans must pay no new copies, flags
or allocations. Compute checkers/legal-move count only on demand.
MoveFacts prototype derives mover, encoded from/to, capture role
(including EP off-target), promotion, castle; null has no piece/squares
but consumes a ply. Castling encoded king-to-own-rook differs from
final king square; future step API must explicitly choose meaning.
Color mirror maps squares xor56 and swaps mover color; file mirror
separate. PieceTracks preserved from 198a55e: initial-square local
identities survive promotion and Chess960 overlapping castling sources,
capture removes identity. Restore piece/temporal state at actual fork;
no sibling leak, no duplicate inherited board/edge. BoundedEvents
inclusive distances 0..256 and one starting event per ply; bounded
clone at fork. Prototype fixture covers null, EP, promotions and
Chess960. No final tactic/strategy classifier catalogue.

Matching kernels: compiled per-ply u16 predicate mask, max 16 steps
and max 256 retained plies. Ordered subsequence greedy earliest is
correct inside a fixed window; contiguous checks every aligned
segment. For unordered distinct witnesses, augmenting-path bipartite
matching finds one injective assignment with O(S^2 W) worst-case
work, O(S+W) storage, fixed 256-slot owner/seen arrays. A subset DP
needs O(2^S) storage and O(W S 2^S) worst case. Cheap union reachability
and minimum number of plies reject before matching. For tiny S the
simple DP or direct tests may still win; compare actual local/hosted
microbench, don't mandate one global algorithm. Exhaustive 8^5 small
mask cases compared DP and matching, checked every returned distinct
witness; deterministic assignment is not yet a negotiated lexicographic
canonical sequence witness. Ordered/contiguous and cancellation
regressions passed. No complete streaming sliding-window matcher yet:
choose ring buffer + incremental greedy/automaton, or bounded window
matching only on candidate endpoints, compare after public window and
evidence semantics agreed. Negative result requires all eligible
windows/paths examined or a conservative impossibility proof;
cancelled, corrupt or resource-limited execution never proves absence.
Sequence witness should include source-local ID, clause, path, each
distinct ply and encoded edge, first/last labels; budget and stable
ordering analogous to shared position witnesses.

Existing summaries prune only necessary move/position facts (role
and square reachability before/after where semantically valid;
promotion may change role, castling encoded destination is rook
square, EP capture off-target). Sequence_possible uses existing
FragmentSummary and optional known mainline length; never supply a
mainline-length bound to an all-variation proof. Unions cannot prove
ordered, distinct or branch-compatible events; no new sequence index
until qualified workloads demonstrate selectivity. SEE, tactics
classifiers and engine-dependent evaluation outside this milestone.

## Repertoire membership

PR17's simple Zobrist set is not a sufficient native contract.
Proposed prepared exact membership object bound to secondary source
identity and generation, record eligibility, explicit source depth
window, branch policy, root eligibility, exact key version. Current
prototype builds an exact BTreeSet of shared 104-byte reversible
position keys from borrowed native mainline moves, explicit source
min/max ply >=1, bounded node count (max one million; 104 MB raw keys
plus tree overhead, actual memory not yet measured). Use live check
caches for legal EP identity. Exact key includes pieces, side, variant,
active castling rook squares and legally capturable EP; ignores
clocks. Polyglot-compatible hash is not exact equality. If future
hash prefilter used, verify exact bytes before reporting membership.
Transpositions naturally unify exact positions. Source and target
depth policies independent. Always exclude target ply0 in this
prototype, including custom starts; intentional starting-position
membership would be an explicit different policy, never default.
A later actual return to starting position may qualify under positive
depth policy; if unwanted add explicit root-key exclusion and test.
Test uses separate source/target DBs, transposed move order, distinct
snapshots, source node only ply4, actual target occurrence and next word,
stale source rejection, exact EP difference. Native prototype refuses
branch inclusion; actual branch source/target extension should use
the same shared replay walker and scoped occurrence path identity,
not a new variation grammar. Games/analysis explicit; guiding text
unsupported.

Repeated query: retain prepared set only while actual source snapshot
and complete selection identity are unchanged. Caller must obtain
live source identity from pinned secondary snapshot (never trust a
client's old token); bind target query/cursor to BOTH snapshots and
the exact repertoire policy/fingerprint. No need hold transactions
across user interactions if rebuilding/revalidating source identity.
On mutable native source generation change invalidate; immutable
CBVault session namespace and caller's read-only invariant apply.
Prepared membership does not produce opening statistics. For few
selective keys in Reference, estimate union of existing exact-position
postings, stream bounded dedup by game ID and verify scope/window/
exact position during canonical replay. Existing postings coverage
must justify pruning (otherwise scan borrowed native moves); no
assuming branch postings or early-depth coverage. Large or frequent
repertoire keys: one borrowed replay and exact lookup may dominate
posting union; estimate fanout, unique keys, memory and expected
first hit. Rank or count independently; no aggregate recomputation.
No persistent repertoire index proposed until actual paired native
repertoire workload measurements; prototype proves constraints, not
performance superiority.

## Integration and qualification requirements to P0

P0 owns shared BoardAtom / record-expression and future sequence
contract, capabilities, cursor versioning, witness accounting and
application adoption. Request:
1. Typed stored annotation facts and source completeness/provenance,
   record and move locators, shared annotation capability preflight;
   optional logical medal mapping only when authoritative.
2. Static board atom extension for explicit geometric attack predicates,
   per-leaf dependency/checker flags, independent theme windows and
   conservative proof hooks; no dynamic trait-object matcher in hot path.
3. Optional borrowed before/after move-event hook and branch-local
   checkpoint state, explicit temporal window units, castling square
   semantics, bounded sequence evidence and negative result semantics.
4. Secondary prepared repertoire identity with independent node
   eligibility/depth/branch policies, both snapshot identities,
   exact verification and posting coverage contract.
5. Any new index decision requires paired corpus evidence, actual live
   B-tree pages/bytes per game, build/import time, mutation, memory,
   read amplification, elimination and end-to-end latency. No
   physical migration for hypothetical future classifiers.

The extension branch is qualification-only; keep P0's a3cc8ac
dependency accepted and P7 work untouched. Local focused tests and
scoped Clippy passed at 8e69484; hosted correctness 47655115471 and
new annotation/temporal 25k/rich qualification 47655115463 were
submitted. Earlier e7b70db CI superseded, not accepted. Do not merge
future prototype into coordinated release while these gates or public
semantics remain unsettled. Final accepted Material/Position and
planner qualification is recovered, not rerun.

## Completed extension benchmark receipts

Both hosted annotation/temporal corpus jobs at 8e69484 succeeded
(47655115463). Local native library tests 26/26 and scoped Clippy
passed. The first strict cross-platform run 47655115471 failed
on a single benchmark-only uninlined-format-args lint on all
four OS jobs; all four feature-boundary jobs passed. f6e9a5d fixes
only println formatting, no algorithm, identity, storage or timing
arm changes. Do not rerun successful corpus jobs for this fix.
The handoff branch triggers the ordinary correctness workflow.

Same-file warm five-repetition medians, identical full ordered
annotation item/path/record presence SHA-256:

| Corpus / selection | Owned ms | Borrowed ms | Speedup |
|---|---:|---:|---:|
| Smoke, all 25000 | 67.142 | 18.967 | 3.54x |
| Smoke, ID stride32 (781) | 7.759 | 5.249 | 1.48x |
| Rich, all 100000 | 940.664 | 591.846 | 1.59x |
| Rich, ID stride32 (3125) | 57.214 | 44.710 | 1.28x |

Smoke: 1144 annotation rows (4.576%, 95.424% elimination for
stored-text-or-symbol candidate proof), 1059 text-bearing,
657 symbol-bearing, 607 variation records; 17902 ordered
items and 279998 text bytes. Rich: 100000 annotation and
variation rows, 100000 text and 99173 symbol-bearing records;
2349386 ordered items, 28256634 text bytes. Cheap row-presence
scan 14.117 ms / 90.689 ms respectively (one measured sample;
not an isolated page-I/O cost). Existing physical table pages:
smoke annotation 520192 B, variation-moves 335872 B;
rich annotation 57716736 B, variation-moves 56967168 B.
Same Personal compacted file sizes as prior experiments
27938816 / 220680192 B; logical SHA matches original corpus
build. No additional persistent bytes or mutation path changes.
The dense hypothetical 1-byte mask would need 25k/100k logical
bytes before B-tree overhead and could not eliminate the rich
annotation-row candidates. Retain sparse existing column lookup;
do not add mandatory annotation masks/postings. Real text/whole-word
query selection, richer import fidelity and a persisted optional
kind index remain future measured work. The benchmark measures
complete item enumeration and digest cost, not a pure presence query,
and the stride selection still scans headers.

Temporal kernel same-mask existence medians on hosted rich runner,
nanoseconds (subset DP / distinct matching including one witness):

| Steps | Disjoint | Dense | Distinct failure | Overlap |
|---|---:|---:|---:|---:|
| 4 | 80 / 190 | 110 / 221 | 190 / 150 | 90 / 181 |
| 8 | 1442 / 220 | 3185 / 411 | 3896 / 371 | 1452 / 221 |
| 12 | 28272 / 290 | 101449 / 801 | 116641 / 802 | 30946 / 290 |
| 16 | 601255 / 440 | 2744025 / 1432 | 3055052 / 1473 | 636075 / 551 |

All 16 cases exact on both hosted runners and local release build.
Recommend simple/DP or direct kernels for very small step sets if
useful, polynomial distinct matching for larger overlapping step
sets. Times are small synthetic fixed-window kernel timings;
the DP control returns existence only, the matching arm verifies
one distinct assignment. Not an end-to-end sliding-window,
branch-local or future Manoeuvres classifier benchmark. Canonical
sequence-witness ordering remains to coordinate. No new indexes.

Complete original hosted evidence archived with expanded member SHA256
at benchmarks/lmdb-qualification/evidence/p3-search-extensions-47655115463,
including build and process resource reports. Local release kernel
report and compiler/CPU environment retained. Source pin a822640
unchanged. Previous accepted P0 native paths untouched.
