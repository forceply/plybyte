# P3 material and temporal execution experiment

Base: current accepted P0 milestone record 2dd9b10. Do not change
accepted 0.2 release. All work is on research/p3-native-material.
Original contribution: Tulio Vianna (tuliovianna-lab), CBVault PR 16.
The contributor head f4a8048 is NOT the corrected reference. Pin review
branch 252ea14d50392a7daf08a700238a60d17b584730 (CBVault CI 47601678592
and material qualification 47601678439 successful); acceptance/merge
still owned by CBVault reviewer and P0. Source and MIT attribution
retained beside material_experiment/semantics.rs. This is an experimental
source-sharing extraction to make native measurement possible before
a common package/type exists, not a competing permanent material engine.
Adapt error/window interface and Rust 2021 syntax only. Replace this
temporary copy with the coordinated shared compiled predicate at adoption.

## Capability matrix

| Predicate | Existing native Pattern | Corrected CBVault review | Experiment |
|---|---|---|---|
| Per-side role counts | yes | yes | reused |
| Minors B+N | no | yes | reused |
| Nonpawn total includes king | no | yes | reused |
| Signed difference Black-White | no | yes | reused |
| Combined total | no | yes | reused |
| Colour swap incl pawn boxes | no | yes | reused |
| Doubled/passed/connected/isolated/backward | exact pawn square masks only | yes, each positive/negative | reused |
| Opposite/same bishop colour | no | yes, exactly one each | reused |
| Good/bad bishop | no | strict pawn majorities | reused |
| File symmetry/asymmetry | no | yes | reused |
| One/both wings | no | yes (pawnless is not one wing) | reused |
| Inclusive last/persistence/initial | fragment only | yes mainline | existing label rule, mainline replay |
| Board-derived exact material | manual per-role range | yes | reused |
| Tablebases/blocked/not blocked | no | explicitly unsupported | refused |

Material remains mainline-only for exact CBVault parity. Independent
Position/Material pages mean independently existential in one record;
the combined record may use Position variation matches, but cannot
satisfy Material exclusively in a variation. Simultaneous board
conjunction and same-branch persistence are distinct possible contracts,
not part of the corrected CBVault page semantics. No final public
query types or bindings. The experiment deliberately does not advertise
new public support in released PlyByte.

## Implemented zero-storage-cost proof

Use existing 12 per-role min/max bounds, ever/always masks, and optional
early union. Sum interval endpoints for minors/nonpawn/combined totals;
signed difference interval [black_min-white_max, black_max-white_min];
evaluate each colour orientation independently. For positive pawn
features require enough possible pawns, bishop-colour boxes require
possible single bishops with reachable square colours, good/bad needs
pawns of both colours and at least one bishop; wing and symmetry
necessary conditions use ever/always masks. Negative pawn predicates,
asymmetry and unconstrained joint conditions remain conservative replay
fallbacks. Early-window maximum counts tighten from popcount of early
ever masks; full-game minima remain lower bounds. Missing early extension
never rejects. Existing summary build already includes promotion and
all variations, so mainline-only filtering cannot be falsely narrowed to
one path. No extra bytes, codec, schema or mutation maintenance introduced.
No claims yet of selective material postings or measured acceleration.

Native hidden scanner merges ordered header/summary cursors or ordered
metadata candidates, projects record kind and filter-relevant metadata,
borrows moves2 and emits canonical ordered hits. Four internal experiment
arms direct, full summary, early summary, automatic. Automatic provisional
heuristic skips summary for first-hit start-eligible predicates or small
metadata candidate sets. Not a public profile selector. All arms use
the same pinned board evaluator and exact endpoint semantics. Stage and
replay counters retained. Compare only after CI. Existing fragment,
variation, opening-cache and count-free API untouched.

## Temporal preparation

Ordered board/next-edge event visitor uses existing validated moves2,
initial/terminal endpoints, inclusive FEN/relative labels, cancellation.
Actual before/after placement delta supports future capture, promotion,
castling and EP observation without inventing piece identity. Experimental
single-mainline combined endpoint visitor preserves independent material
and fragment runs and an explicitly separate simultaneous run. Regression
requires independent matches with no simultaneous match. Branch-local
state restoration, same-path semantics, bounded event distances, true
piece identity, terminal combination and native combined planner are
remaining work, pending contract. No manoeuvre language.

## Qualification

Pinned contributor tests include independent coordinate-level pawn
geometry. Additional checked GigaChess replay fixture compares complete
first/all occurrence vectors for many count/flag/window/colour combinations,
FEN starts, underpromotion and EP, and asserts every actual hit survives
both full and early proofs. Combined experiment distinguishes independent
and simultaneous results and tests capture deltas/cancellation. Tests
not yet executed; formatting and Python syntax checked. Disk near 6 GiB:
hosted normal correctness plus 25k, rich 100k, 1M paired workflow,
same Personal compacted file, rotated arms, exact membership and full
occurrence digest comparisons, fresh pinned corrected CBVault CLI
membership/timing. Existing builder records physical table sizes/import
time; process RSS from time -v. New summary storage/maintenance zero by
construction; measure any optional new structures before adoption.
The CBVault CLI only supplies membership IDs, not occurrence identities;
native checked fixture is independent replay control for occurrence
numbering. 3.41M, explicit material transition summaries, richer pawn
possibility summaries, selective postings, native combined replay/ending,
full branch-local temporal execution, and acceptance of shared nominal
query types remain outstanding. Do not promote this branch before gates.

## Independent occurrence follow-up

Local focused tests at ff88ed3: 9/9 reused contributor semantic tests
(including coordinate pawn geometry) and 2/2 new checked replay and
combined endpoint tests passed. No native corpus timings claimed.
Dedicated target cleaned (112.1 MiB reclaimed). Independent fixture
branch research/p3-material-oracle does not restart the three-tier
performance workflow. Fourteen authored PGN records include empty
games, FEN-relative starts, both-color underpromotion, all promotion
alternatives, en passant, Chess960 castling, null move, branch-only pawn
loss, bishop/pawn structures and ordinary moves. Reclassify ID 2 to
Analysis and delete ID 3 after durable native import; compare Games,
Analysis and GamesAndAnalysis separately. Reuse the exact pinned
CBVault independent Python-chess coordinate oracle for every supported
standalone case plus all ten negative side-specific pawn flags, late
FEN boundary, null persistence and empty predicate. Compute every
endpoint including canonical next moves2 (king-to-rook castling,
promotion nibble and null), not just first witness. Native fixture
compares all four arms and both occurrence policies, then exact JSON
against the independent reference. Test-only CLI case adapter is not a
public grammar. Hosted qualification pending. Branch-local combined
replay and optional new material-summary research remain separate.

## Initial measured results and transition-aware follow-up

47604604130 smoke passed all eight CBVault membership comparisons and
both occurrence modes across four native arms. 47605043131 independent
oracle passed 204 complete case/scope/occurrence vectors across all four
native arms, including next moves2 words. Exact artifacts archived with
expanded SHA256. At 25k, warm first-hit median ms (CBVault / native replay /
native auto): rook ending 112.188/168.394/32.300; pawn ending
113.969/172.085/18.821; backward pawn ending 120.367/174.720/21.206;
combined total 92.565/132.621/42.649; difference 101.069/143.317/121.695;
passed 102.924/143.630/148.705; strict early 6.873/16.464/31.146;
symmetry 24.270/38.921/44.318. Pawn ending replays 1352 of 25000,
94.592% eliminated, rook ending 2946. Passed and symmetry eliminate none;
early eliminates only 998 and incurs extra early-mask decoding.
Personal file 27938816 B, existing summary live pages 4829184 B,
build 3.867 s on this runner. No added persistent bytes.

Transition branch research/p3-material-transitions retains the original
uncached replay and uncached full-summary controls. Cache exact compiled
predicate and hopeless result between non-material-changing moves.
Ordinary bishop moves preserve square colour; captures, promotions and
diagonal pawn moves (including EP) invalidate, and any pawn move
invalidates when pawn geometry is requested. No other piece placements
are read by the pinned evaluator. Legal null and castling preserve
counts/pawn geometry/bishop colours. Persistence still advances at each
eligible endpoint. A pure-count query through move 1 on Start::Standard
has invariant counts across the initial board and first two plies;
test enumerates every legal GigaChess pair plus legal nulls. Exact
prefix endpoints retain actual next words, no invented matches or
implicit exclusion of custom starts. This prefix proof is not a
general record integrity validator. Predicate evaluations and actual
replayed moves are separately counted; compare their measured counts,
not an inferred avoided-moves counter. Automatic planner skips summaries
for last <=2 or start-eligible first-hit, small metadata set, or sample
with >=56 of 64 possible candidates. These are provisional thresholds
only; the sample does not reject any candidate. Six-arm 25k/rich CI and
six-arm independent occurrence oracle pending. No changed persistent
summary or new storage. Initial strict CI 47604607229 failed on
collapsible_if, fixed in cbf43be; new validation and transition gates
required. Broader combined branch-local native execution and optional
material-specific summary/postings remain outstanding.

## Transition and planner experiment — follow-up

Transition-aware material reuse and adaptive summary selection passed the
six-arm exact identity comparison in both the 25k and annotation-rich 100k
corpora (run 47605486024). The independent coordinate/PGN oracle passed all
204 complete query/scope/occurrence vectors across six native arms (run
47605486117). On the 100k corpus, same-run first-per-game medians in ms:

| Query | CBVault corrected | Native uncached replay | Native auto |
|---|---:|---:|---:|
| Rook ending | 489.39 | 687.63 | 169.43 |
| Pawn ending | 498.87 | 706.32 | 107.59 |
| Backward pawns in pawn endings | 526.67 | 722.75 | 122.81 |
| Passed pawns with persistence | 448.67 | 586.16 | 494.81 |
| Signed difference | 443.70 | 570.94 | 436.01 |
| Combined total | 409.13 | 540.41 | 220.42 |
| Early window | 30.61 | 66.85 | 42.45 |
| Symmetry | 107.48 | 159.55 | 140.40 |

Rook ending: 20,191 bodies, 458,721 full predicate evaluations versus
6,469,557 uncached replay. Pawn ending: 10,208 bodies, 257,193 predicate
evaluations versus 6,695,589. The planner bypassed summaries for passed-pawn,
early-window and symmetry cases. No additional persistent bytes. Personal
100k compacted file 220,680,192 bytes, existing fragment-summary live pages
18,407,424 bytes, import/build 38.953 seconds on the transition runner.
Build times across separate runners are not a controlled import-speed
comparison; the unchanged logical hash and physical size agree.

The first transition strict correctness run 47605485942 rejected an unused
assignment under -D warnings; the redundant assignment was removed in the
combined branch 219adda. No claim of strict qualification for that branch
until 47606101262 completes.

## Combined/temporal prototype

219adda (research/p3-material-combined) refactors the native material scan
into a shared candidate/metadata/summary pipeline and adds a private fused
Material + Position + optional ending visitor. It preserves independent
membership witnesses, emits separate mainline simultaneous endpoints,
borrows variation lanes through the existing native variation decoder,
and clones temporal state at each fork. The ordinary mainline/variation
ordering and inherited occurrence edges are explicit. No public DSL,
nominal query type, or disk-format change. Added nested branch parity test
and native fixture comparison against independently executed material,
position and terminal controls. Pending hosted correctness and combined
oracle 47606101323. Combined performance has not yet been measured.

## Final benchmark repair and combined qualification

Initial final run 47613303363 stopped at a benchmark JSON macro syntax
error; strict run 47613303195 likewise stopped before the full test suite.
b654513 fixes the harness expression and redundant Copy clone, adds a
14-record preflight that executes all four combined cases, all five pawn
possibility checks and ten durable mutation cycles before corpus builds.
All five focused local regressions passed and strict scoped Clippy passed
(with only inherited newer-compiler modulo lint allowed). Corrected
hosted correctness 47614099105 passed all eight jobs. Final smoke/rich
jobs in 47614099308 passed; exact reports and resource receipts retained
losslessly in evidence/p3-material-final-47614099308.

Median warm combined query milliseconds, separate automatic / fused
direct replay / fused automatic, all ordered endpoint digests equal:

| Case | 25k | Rich 100k |
|---|---|---|
| Rook ending + Nf3 | 108.711 / 159.951 / 33.149 | 517.075 / 657.546 / 207.911 |
| Metadata + ending + rook | 1.989 / 2.533 / 0.558 | 0.0699 / 0.0382 / 0.0371 |
| Short position persistence | 1.970 / 2.350 / 1.848 | 0.0446 / 0.0369 / 0.0346 |
| Variation + rook | 2.545 / 2.550 / 0.692 | 0.0893 / 0.0617 / 0.0587 |

The rich selective metadata cases have only two candidate records;
short persistence returns no matches, so their timings are not a
representative annotation-heavy combined workload. The unfiltered rook
case has 5640 matched records, 135340 Material endpoints and 97043
Position endpoints; automatic fused executes 18475 bodies and 1868701
moves versus separate 108715 bodies and 5532091 moves. Fused direct
replay alone is slower for the broad workload. Keep conservative
automatic summary selection.

Optional mainline pawn possibility sidecar is not persisted. Logical
100k bytes 400000; actual Vec capacity 2097152 bytes (ID, mask, padding).
Construction 467.269 ms on rich 100k (114.959 ms at 25k), scans
0.45–1.02 ms for 100k in-memory entries. Possible versus actual rich
matches: passed/no doubled 53907/42590, backward 67098/58063,
not isolated 100000/100000, doubled 68158/33832, not connected
21123/19346. No false negatives against full direct replay. This
establishes a conservative proof and potential selective index, not
end-to-end acceleration by a persisted index. Do not make it mandatory
or build material postings from these marginal selectivity figures
alone. Actual persistence overhead and optional-index maintenance are
unmeasured. No format change.

Ten durable mutation cycles on each compacted native file, medians
in microseconds (insert/metadata/annotation/body replacement/delete):
25k 161.974/153.720/108.936/200.136/182.018; rich 100k
167.717/132.886/111.365/202.013/204.076. Actual native mutation operations
were checked; no new material index exists to maintain. These are
existing-summary costs, not a comparative claim about an optional
sidecar. Physical file size unchanged at 27938816/220680192 bytes.
Optimized 1M and 3.41M qualification remains running.

## Shared material convergence

P0 shared evaluator 28b60912021ae6656b916b4e528c73828bbe518c is now
the explicit locked git dependency on research/p3-material-shared.
Remove duplicate board matcher and validation code. Reuse the actual
nominal MaterialCondition, Material, Count, SideMaterial and PawnFlags;
a temporary flat native qualification adapter only maps the shared
condition to existing inclusive window arguments. CompiledMaterial
accepts the shared condition directly. Existing native conservative
bounds, transition reuse, metadata projection and temporal events are
unchanged. The optional mask now uses ten shared predicates compiled
once, not copied private geometry; its build-cost timing must be
requalified separately. Contributor MIT notice retained. Eight native
adapter semantic tests and five replay/temporal tests passed locally,
scoped strict Clippy and complete native preflight passed. Shared
coordinate-level test retained in the authoritative shared package and
run explicitly by the new independent oracle workflow. Additional 25k
six-arm matched benchmark and independent full occurrence oracle
submitted on the shared branch; existing four-tier performance jobs
remain untouched. No final public window or manoeuvre language
introduced. P0 must reconcile its currently pinned dependency version
and shared expression API at adoption.
