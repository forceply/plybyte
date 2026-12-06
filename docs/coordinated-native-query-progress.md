# Coordinated native query implementation checkpoint

Internal 0.2.0 qualification 47600802880 passed 14/14 and 21 files
hash-verified (integration 4ed9b9e, manifest docs/internal-preview-0.2.0.json).
Native baseline a289b03, version-aligned 3b1e802; no publication.

New change coordinate-native-api-maturity builds on 137c59a, preserving
PR14/PR5 lineage and PR15 independent optimization. Shared foundation
revision 4b6b4620c847073fd7451fe39b0e0ab4b89f9c51 (unpublished
chessdb-core-poc) passes shared-contract CI 47604340812 across Linux,
macOS and Windows. New query.rs uses a typed record expression,
typed board expression and explicit existential temporal clause.
Missing comparisons produce Unknown; only Yes selects. Missing/Present
are explicit. Unsupported fields and invalid expressions preflight all
leaves, including short-circuited ones. Needed undecodable values
are errors. Native errors remain distinct from portable contract errors.
No speculative sequence or repertoire DSL.

PlyByte b45196e exposes shared_metadata_page, shared capabilities,
public BorrowedRecords and BorrowedVariations implementations on
ReadSnapshot. Native header-table scan, no body decode, exact count
or bounded top-(limit+1) sorted IDs; ID count-free early stop.
CBVault 7403499 on experiment/p0-native-query-maturity extends PR14
with MetadataSession over the same nominal types, bounded native
header windows and folded name caches; immutable session-local
cursor, no MVCC or external modification detection. Event/site are
distinct. Exact MainlinePlies unsupported on CBVault rather than
silently substituting native stored moves. A nonnegative 2CBH entity
slot absent from decoded cache is undecodable, not proved missing.
Classic absent name follows the existing fixed-layout namebase's
blank/deleted convention. Need independent fixtures for malformed
slots and first-only names, native entity presence fidelity.

New cross-library consumer pins CBVault 7403499 and the same shared
foundation without a wrapper or conversion. A public CI pair imports
the same 25k/rich 100k 2CBH corpus, verifies a strictly ordered
one-to-one source-record map, then compares eleven metadata
queries' full ordered memberships, exact counts and first/next pages.
Record first-page latency samples, not a no-regression claim.
Native metadata plans are initial conservative header-only paths;
currently no generalized secondary-index pushdown or entity-set
Boolean compilation, and count-free later pages still rescan prefixes.
These are concrete optimization follow-ups after semantic gates.
Existing optimized practical paths remain unchanged.

PR16 acceptance agent handoff 0bb4d0e (CBVault
docs/material-search-acceptance.md) identifies corrected geometry and
proposed extraction boundaries, but licensed independent final receipt
is still pending. Do not extract material matcher yet. P3 owns native
pruning; P0 owns shared contracts. Next implement one replay
evaluating compiled existential clauses, real per-clause witnesses,
simultaneous material/fragment conditions, and temporal branch
checkpoints; backend capability preflight until supported. Exact
position identity, full metadata field coverage, terminal conditions,
cross-backend borrowed variations and native planned performance
qualification remain incomplete. P7 dependency unchanged.

## Consolidated continuation checkpoint

The shared replay plan and state evaluate typed record predicates and
independent/simultaneous temporal clauses during one native traversal.
Both backends preserve branch-local persistence checkpoints, canonical
clause-attributed witnesses and terminal classification on the mainline.
Exact-position identity includes pieces, side, legal en passant, active
castling rook identities and Chess960 mode, without counters or hash-only
comparison. Borrowed alternative lines use the same nominal VariationLine
interface; CBVault supplies a transient decoded line, PlyByte mapped words.
ID-sorted count-free pages resume directly from a validated exclusive ID
anchor; exact totals and other sorts still evaluate the full eligible set.
Measured pages report actual header acceptance/rejection and replay counts.

Paired run 47609095078 (source 90a0c5d) passed smoke 25k and rich 100k:
42 query workloads, complete ordered membership and exact totals, full
canonical occurrence comparison, and 1,428,557 borrowed alternative lines.
Rich independent variation: 27,996 records / 599,940 witnesses; rich
variation persistence: 68,970 records / 828,746 witnesses. The definitive
header rejection test rejected 100,000/100,000 without replay. Earlier
runs 47608416754 and 47608676330 failed an overstrict harness assertion
for missing metadata, not an engine disagreement: 66 missing values were
conservatively replayed by both backends. The corrected gate explicitly
tests both Present+comparison and ordinary missing-value comparison;
the latter returns zero matches and observes the same 66 replays.

Shared 509d4a0 adds date ranges (real calendar uncertainty intervals),
normalized scores, annotator/source and tournament time-control predicates
with explicit missing/present and capability checks. Pure contract CI
47609349582 passed Linux/macOS/Windows. Native adapters are CBVault
a44068e and PlyByte 4d6534a, using header/entity tables and selectively
loading attributes only for referenced fields. Classic CBVault time-control
capability remains unsupported. This is a new provisional typed contract;
legacy date predicates are unchanged. Native 25k/100k paired gate
47609544000, CBVault CI 47609479831, PlyByte CI 47609543971 and selected
million-game gate 47609543909 are separate qualification receipts.

These changes do not extract PR16 material predicates. Reviewer handoff
0bb4d0e exists; independent licensed final acceptance remains required.
P3 should build pruning and acceleration against the same compiled
plan/state, not duplicate semantics. Existing practical preview a289b03
and P7 dependency remain unchanged. No production merge or publication.

Scale run 47609095109 at 90a0c5d passed all six selected workloads:
1,000,000 exact total and complete ID pagination, 216,182 independent
variation records with 1,830,091 exact witnesses, 251,900 terminal mate
records, two missing ratings, zero definitive-header replays, two
Unknown-header conservative replays, and 3,816 identical borrowed
variation lines in a deterministic 10,000-record sample. This is not an
exhaustive million-game borrowed-line comparison or a regression claim
for every planner. Extended metadata pair 47609544000 at 4d6534a passed
all 52 workload/corpus combinations, including typed date, score,
annotator/source presence and rapid-control membership. Evidence
retained under research/shared-api-poc/evidence/paired-native-*.

## Material extraction and P7 explorer qualification

Independent reviewer receipt CBVault 17cf289 records local-agent acceptance
of corrected 97128f5 and public-qualified optimization 252ea14. It explicitly
permits shared extraction, while retaining final optimized private equivalence
and performance as a distinct gate. Source and original attribution from
Tulio Vianna PR16 are retained in material.rs and its MIT license. Board-only
MaterialCondition has no embedded dialog window; PositionSearch supplies
numbering, inclusive bounds, persistence and scope. Blocked/Not blocked and
Tablebases remain explicit Unsupported, not approximations. Native paths
consume one compiled material implementation. The legacy CBVault implementation
is retained at its independent reference revision, not copied into the
experimental backend. The reference consumer separately pins 252ea14.

Shared 28b6091 pure gate 47614093684 passed; CBVault c58f9cf CI
47614185713 passed. Paired 1610360 run 47614322116 passed 25k and
rich100k, six mainline material workloads compared to 252ea14 and one
all-variation workload compared between native engines at each tier;
complete memberships and canonical attributed occurrences agree. Material
scale and final optimized private equivalence remain separate. Shared
49ef4fa reuses promotion-safe hopelessness only for mainline-only plans;
AND/OR proofs are conservative, negation and sibling scopes cannot inherit
unsafe exclusions. PlyByte d32a642 selects the existing compact numeric
header prefix when no text fields are referenced; full text projection
remains available, and score attributes for explorer stats are loaded only
for actual matches when not otherwise required. New combined CI gates these
changes. The smoke material timings exhibit residual shared-execution
overhead against specialized reference; P3 planner acceleration and paired
performance qualification are still required.

P7 Reference lazy pagination integrated at 8345f03; isolated ba7376e
47607462501 and 47607462500 passed, combined 47612654283 and 47613166034
passed all four jobs each. Second combined synthetic release run median
first-page 77.293458 to 0.015533 ms; next 77.558643 to 0.025709 ms;
filtered 64.110561 to 6.070091 ms, all six page/cursor digests identical.
This is not an application latency claim. New shared explorer collector
binds the target, query and snapshot to the cursor; first mainline occurrence
per record; complete continuation statistics with per-color rating sums/counts,
terminal and unscored outcomes; stable bounded ranked page. Shared 74da69b,
PB 42250f7, CB 028c45c passed pure and full native gates, paired run
47613165979 passed exact aggregate and first/next ranked page comparisons
on both corpus tiers. No speculative frequency-selected cache usage.
Numeric projection improvement targets observed full-header overhead, with
new paired qualification required before adoption. No P7 pin change.

## P3 handoff integration

P3 handoff 6f6079c and implementation ade6e0a were reviewed on the
experimental branch; no competing MaterialQuery or executor imported.
Shared 404fe08 ports P3 count/mask necessary-condition proofs with
Boolean-safe AND/OR/NOT handling. Native 1d5acd0 decodes existing summary
formats and early coverage, chooses summary or replay via provisional
64-record sampling, and propagates only globally proved false existential
lanes. No format or index-schema change. Missing summaries/early data
remain conservative. Rejected or negated records are resolved by the
shared record expression, not an unconditional candidate drop.

P3 correctness 47614678123 is now 8/8. P3 optimized standard/scale jobs
47614099308 were still running at the handoff review; smoke/rich passed.
P0 pre-summary 1M gate 47614322123 passed: rook 66,050 records / 1,442,915
witnesses; passed length3 373,084 / 6,160,673; legacy reference membership
agrees. P0 compact-header combined correctness 47614906280 8/8 and paired
47614906295 passed. P0 summary-only same-snapshot run 47615808704 passed
25k/rich100k with exact memberships and full native occurrence parity.
Rich rook median auto 312.36 vs replay-control 763.52 ms, 20,191 replays;
total minors 424.14 vs 570.56 ms, 51,322 replays; negative early
105.79 vs 151.03 ms, 24 replays; independent conjunction 107.14 vs
152.17 ms, 24 replays. Opposite bishops 746.74 vs 723.66 ms despite
15,224 avoided replays: provisional selector threshold needs remeasurement
after transition reuse. Broad backward/passed bypass summaries. Same-file
control for this run disabled summaries only.

Shared ed18fc4 ports P3 transition reuse per compiled material leaf.
Count and pawn-geometry epochs invalidate on captures, promotions,
en passant and relevant pawn moves; never cache mixed expressions as
a whole. Native mainline traversal uses reuse; variation plans retain
uncached semantics. 3dd8a70 adds targeted cache/uncached special-transition
parity; local pure tests 35/35 and strict Clippy passed. The final
qualification control disables both summary and transition reuse, and
compares complete cached/uncached material witnesses on 25k/rich100k.
Final public platform and combined gates remain required.

Do not import the optional pawn sidecar, flat material adapter, or
experimental manoeuvre/event contracts. Retain practical a289b03 and
P7's pin; optimized private PR16 performance gate remains separate.

## Final candidate ranking and explorer integration checkpoint

Integrated cache+summary pair 47616472795 at f14212d passed all 76
workload/corpus combinations, including complete material witnesses against
uncached replay. Rich auto/control medians (ms): rook 378.45/1097.71,
minor total 555.32/793.41, opposite bishops 883.14/1086.97, backward
526.84/614.24, passed persistence 861.95/1010.31. Earlier opposite-bishop
summary-only overhead did not recur. CBVault shared first-page/count versus
specialized legacy full-ID search still shows 3--25% observed overhead
across six rich material workloads; these are differing output workloads
and the legacy sample is a single timing. Do not claim qualified legacy
performance parity from these measurements.

Extended strongest/black-rating/date rank and bounded first-occurrence
rows implemented at 48acb3c, PB 40804a2, CB c583219. Paired runs
47616871075 and 47617265796 passed both tiers; CB 47616805639 passed 6/6.
Local 82b7de7 native preview 31/31. The prescribed 1.88 CI Clippy gate
remains authoritative; broad local 1.97 Clippy flagged an unchanged PGN
modulo expression, not a regression in the new source.

Selective existing full-key posting path added at cfee318/82b7de7.
0b24832 widens the provisional cutoff to 75%; 47617705404 smoke passed
with e4-date 17.616 vs 82.457 ms same-snapshot replay, e4-Nf6 0.578 vs
136.087 ms (364 candidates), broad root retained replay. Rich pending.
No new physical schema. Exact candidate and application limitations are
recorded in p0-shared-native-adoption-handoff.md. Superseded P0 CI runs
were canceled only to prioritize the exact latest revision; no P3/PR16
review or independent application work was canceled.

## Equivalent material and independent explorer outputs

Owner accepted df341fb and all seven workflows. The independent PR16
reviewer committed f32b19d, accepting exact optimized source 252ea14
after the designated local licensed test: 82/82 independent oracle
checks, 72 paired configurations with exact membership/diagnostic
parity, 12 full-database reproduction checks. Residual small timing
differences documented by reviewer; no unexplained semantic discrepancy.
No licensed raw records are transferred. P7 isolated df341fb evaluation
explicitly authorized in issue #7 comment 7453534448; practical and
application baselines unchanged.

Equivalent complete ascending ID output, one worker, exact count from
returned membership, no occurrences or pagination, one warmup and nine
alternating repetitions: 47622028629 passed both public tiers. Rich
shared/legacy ratios: total minors 1.330, signed difference 1.242,
passed length3 1.199, backward 1.174, rook 1.086, opposite bishops 1.053.
Static shared MaterialExistence state 1e340ce and CBVault native sink
3bd58b6 use the existing validated material matcher, numbering,
persistence and transition primitives only for a positive single mainline
material existential with ID projection. Compound/variation/witness
queries still use the generic executor. Equivalent run 47622627085
passed 12 workload/corpus pairs with identical full membership and replay
counts. Rich ratios respectively 1.038, .978, .993, 1.016, .843, .849;
smoke worst 1.008. These are repeated same-run comparisons, not universal
statistical bounds. Evidence archived; no duplicate predicate matcher.

Unoptimized root profile 2485dd7, workflow 47622186512, measures per-record
facts, header/filter, move body, initial board, continuation, aggregate,
rank and wall time, with timer overhead. No root-specific micro-optimization
adopted before these measurements. Independent output contracts 98f168b,
CBVault e10bb72 and PlyByte 863708b expose OpeningStatistics (sort-normalized
selection, exact target and snapshot identity, total and buckets) and
OpeningRows (ranked rows and optional count). Stats-only skips ranking;
rows-only skips aggregate/score reads unless a filter needs them. Count-free
ID row pages resume from an exclusive validated cursor and stop after one
extra match; non-ID sorts may still scan all candidates. No persistent
aggregate cache, format change or implication that all sorted pages are
constant-time. Caller can retain stats across sort changes and pages if
OpeningStatistics::matches verifies the same selection/target/snapshot.
Combined route remains unchanged. 870fa61 adds a local parity and full
count-free pagination regression; local native preview 32/32. Public
split explorer 47622855235, CBVault 47622746738 and final native gates
remain pending. P3 3.41M 47614099308 still executing; three smaller tiers
passed. Keep df341fb as accepted isolated application pin until final
consolidated qualification.


## Final exact candidate — 2026-12-06

All technical gates passed. Immutable PlyByte a3cc8ac, common a822640,
CBVault 9a11eed. Final paired 47649716060 passed 42 workloads per tier,
million 47649716065 passed all eight workloads, final indexed/split/count
explorer 47649715827 passed both tiers. Final equivalent Material
47649922154 passed all six workloads on both tiers; rich one-worker
complete ID output improved on legacy in all six cases. P3 47614099308
passed all four tiers, including 3,410,497 games. Independent optimized
PR16 review f32b19d accepted 252ea14. Common contract 47649420127 3/3,
PlyByte 47649716051 8/8, convergence 47649716073 5/5, Reference pagination
47649716139 4/4, Tantivy 47649716058 1/1, CBVault 47649685223 6/6.
Earlier CBVault split CI missing documentation was corrected; exact final
revision is green. Portable cursor and explicit count-only/split explorer
routes are included. No storage format change. Practical 0.2.0 bundle
reverified all 21 files. See coordinated-native-final-candidate.md and
.json for the final P7 pin, scope, limitations and evidence. P7 accepted
df341fb independently; final a3cc8ac application acceptance remains the
adoption gate. No production migration, package publication or breaking
merge authorized.
