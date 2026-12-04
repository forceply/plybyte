# Coordinated native API evolution (experimental, 2026-12-04)

Owner-approved direction, not public adoption. PlyByte production work remains
on integration/p0-lmdb-qualification; CBVault main remains independent.
Approximate maturity target PlyByte 0.3.x; no automatic version/date merge.
Shared crate name provisional; no crates.io publication.

## Baselines and current evidence

CBVault production main = released 0.4.0, 09326bbcd8232ac766ff0d5530d38267db956930.
PlyByte production development at 6b225e0 (main 7c3d910 is not the mature P0
integration). Hosted type-extraction gate 47320796094 passed: 25k annotated,
five queries, 1/4 workers, 21 samples/arm; identical memberships and replay
counters; CBVault position tests 20, P3 matcher tests 9, borrowed consumer.
Four-worker median original -> extracted -> static ms: initial
1.704/1.712/1.722; bishop 42.445/39.660/39.761; opening
12.505/11.540/11.727; strict 7.365/6.980/6.976; joker
19.326/18.132/18.128. Earlier synthetic regressions not reproduced on
these queries, but initial-position tail increase and broader shared
matcher/identifier/allocation gates remain. Raw evidence preserved.

## API inventory and direction

| Domain | CBVault 0.4 | PlyByte existing | Proposed direction / unresolved |
|---|---|---|---|
| Game identity | native u32 source slots | GameId(u64), source + generation | prefer one public u64 newtype if measured cost acceptable; checked narrowing on CBVault I/O; no identity equivalence across sources |
| Entity identity | native signed offset/entity ids | EntityId(u64), optional name/id | one logical source-local identity if lossless; native sentinel/offset private, explicit absent and source provenance |
| Headers | GameHeaderRef, HeaderRef, typed metadata | owned Header, RecordFacts | borrow native views and share scalar field/metadata semantics, explicit owned interchange |
| Games | GameBuf/GameRef, decode sinks | Start/Line/Node/Annotation, native split moves/text | borrowed/streaming native access; no compulsory full Game materialization; preserve unsupported native annotations |
| Metadata | GameDataQuery, Range, extra Filter, Unicode names, dates/ECO/elo/ending | Filter, Criteria, typed facts | CBVault vocabulary strongest starting point; share typed fields, date precision, normalized matching, absent facts, separate native-only extras |
| Exact position | bridge::PositionQuery/native replay | Query + exact postings | same canonical state, scope and occurrence modes; no change to fast path |
| Fragments | PositionQuery, Tracker | FragmentQuery + compiled active masks | actual extracted nominal query; shared validation and reusable primitive candidates; keep native compile/prune |
| Results | Found Vec<u32>, QueryPagePlan counted IDs | Page with headers/hits and optional total | common membership, optional count/page/occurrence output; avoid fetching headers merely to return IDs |
| Occurrences | native membership, limited native feed | Hit {game, variation path, ply, next} | one source-local path convention; CBVault native occurrence visitor to implement/test, not fake from membership |
| Opening stats | native CTG stats and game scanning | cached aggregate + replay | common game-derived next-move counts/rating/result; CTG-specific extension stays |
| Sort/page | native bounded offset pages, ordered IDs | generation cursor, sort + ID tie | common page request/results with native cursor/consistency guarantees; stale or different-query cursor rejected |
| Cancellation | borrowed Fn + Sync, incomplete Found | Cancel + ResourcePolicy | lightweight borrowed poll/token, explicit complete/partial/error, worker/deadline limits |
| Import/export | native PGN and conversion sinks | transactional import/export, canonical interchange | common stream semantics where equivalent, preserve native formats/extensions |
| Errors | native format/query error | typed Error | shared classification, backend details remain; no boxing solely for trait |
| Capabilities | read mode, read-only sources | readable/writable/sealable/index profiles | distinguish semantic support, acceleration, isolation, atomicity, durability and write availability |
| Interfaces | native Database + SearchContext | boxed Backend/Database/Snapshot traits, native Pinned | inherent native methods first; small static operation traits, scoped borrowed readers, independent writable/transactional extensions |

No commitment to generic ID forever; quantify native u32 result payload vs
direct u64 emission, not a post-hoc conversion. At 1M IDs 4 vs 8 MB raw,
at 10M 40 vs 80 MB; actual capacity, peak during aggregation, streaming pages
and timings need measurements. Source identity never inferred from ordinal.
Avoid altering CBVault ID width internally unless proven beneficial.
Metadata field names/date semantics and native extra Filter need actual
conformance, not blindly aliasing two nonidentical structs.

## Shared implementation boundaries

GigaChess owns Board96, moves, legal replay, bitboards, check/mate computation.
Shared foundation owns query definitions, validation, mirror transforms,
pure bitboard fragment matching and persistence/window transition semantics
when measured; terminal classification policy, metadata normalization,
material/pawn predicates candidates. CBVault owns mapped/positioned bytes,
native decode/MoveSink, scan plan, CTG, source-slot eligibility and early
stop. PlyByte owns LMDB, exact posting/aggregate and summary codecs,
candidate filters, borrowed moves2, mutation and publication. Generic
static borrowed primitives may operate on Board without materializing
record or converting native move encoding. Never move native index logic
into shared foundation. Preserve P3 active-lane matcher as benchmark
control and native summary logic; test extracted CBVault pattern primitive
as an alternative, not mandated production matcher. Compare both at full
native search and isolated compile/evaluation stages.

## Contributor review (observed 2026-12-04)

No open PRs returned by GitHub. Last main merge #13 released 0.4.0; #12
integrated #11 by tuliovianna-lab (position search, GameDataQuery.position,
mirror/window/joker/persistence options and native sink). #9 (Game Data)
closed after maintainer integration into 0.3; contributor's original
functionality and authorship retained. #8 merged CTG reader, separate Book
API and native parser, not a dependency of game-query convergence.
Contributor suggested future annotations/material/manoeuvres/medals in
#9; no open implementation PR or specific API stability demand observed.
Historical remote experiment/integration branches predate 0.4.0; latest
nonrelease branches are Nov 30 query-manifest/empty-set optimizations.
Do not assume all stale refs are active work or delete them. The query
fields, parser/CLI and native scan touched by #9/#11 are the main merge
surface; CTG largely independent. Preserve source attribution and ADR-009.
No new public contributor policy or public discussion post without owner
approval. Draft PRs for review only.

## Workstream and branch discipline

A. Nonbreaking: independent native fixes/tests/benchmark or borrowed-data
improvements from current CBVault main; separate PRs only if individually
useful; no automatic merge. B. Shared foundation: single experimental
PlyByte branch carries unpublished crate and native experiments; CBVault
experimental branch depends on exact shared source revision. Separate
incremental commits for matcher and common metadata; avoid giant
unreviewable diff. C. Breaking convergence: later explicit experimental
commits/draft PRs for ID/record/query changes, no production merge.
Both experiments synchronize with current development by controlled
merge (no force-push/rewrite of others), record production bases, shared
revision, changed public contracts, conflicting paths, effort and CI.
Pinned benchmark matrix for reproducibility; evolving compatibility
matrix with current main + experimental branches; detect stale pin,
run native tests and paired conformance separately. CI results not
authorization. If sync effort grows disproportionate, reduce experiment
surface or split independent refactors, not rush public adoption.

## Readiness and migration

All twelve owner criteria are release gates: practical PlyByte read/write/
search/aggregation maturity; CBVault feature parity; real workflows;
infrequent major redesign; common independent oracle; no material
performance regressions; sustainable dependencies; user migration docs;
contributor conflicts assessed; coordinated release plan; explicit owner
approval (no automatic adoption based on version/date). Real application
tests: open CBH/2CBH and native reference, filter/page, explore opening,
inspect annotations/variations, edit only writable native collection,
cancel long search during import. No production BlindBase migration.

Before/after examples (experimental, not frozen): existing
cbvault::query::search(&db,&GameDataQuery{position:Some(q),..Default::default()},4)
continues. Both native APIs re-export identical PositionQuery and accept
&PositionQuery directly in the future full query API. Generic application
traits optional. Existing HeaderRef/GameBuf usage preserved; no owned
conversion unless explicitly exporting. Potential u64 migration:
u32 slot -> GameId(u64::from(slot)); checked narrowing for CBVault native
operations; native result vectors emitted directly, never convert a
materialized result list just to satisfy a trait. If public break accepted,
one deliberate CBVault minor bump (ADR-008), patch reset, coordinated
minimum shared dependency and GigaChess revision, full API diff,
examples, changelog, explicit unsupported features, inexpensive
temporary shims only where useful. No unnecessary removal or repeated
breaking patch releases. Release order after approval: neutral crate,
native backend releases, downstream adoption separately. No package
publication before approval.

## Stage labels

Research -> experimental implementation -> reviewed production-ready
implementation -> owner-approved public adoption. Passing the POC is
stage 2 evidence only. Current production LMDB qualification continues
unmodified; 25k/100k compact and mutation jobs passed; million-game jobs
pending at review. Remaining qualification tracked independently.

## Experimental implementation and results (2026-12-04)

Drafts only: CBVault PR #14, PlyByte PR #5 (base P0 integration). Both
native packages pin unpublished chessdb-core-poc Git source
0a3a2dfdd2c34e6e38ed1ec321d0dec45. CBVault experimental code
97ef83047bb7cc6bd5b93c3fc0ffe13b61115f9b; 5654396 is its docs-only naming
fix. PlyByte experimental code 5a187789f00c2c148f0c611092b2db9f16cb3ebb;
5b35090 updates consumer/independent locks. CBVault main remains
09326bb. Neither draft merged. Shared matcher extraction preserves native
CBVault traversal and early stop; optional active-lane alternative uses
the same bitboard primitive as PlyByte. PlyByte retains native summary
pruning and automatic planner and exposes a borrowed shared fragment
entry on Pinned. Both shared kernels pass four local tests including
4096 generated oracle cases and deliberate negative controls.
No compulsory game conversion or query-vector cloning.

Run 47333318625: five jobs passed (both evolving compatibility tracks,
three-arm CBVault, native official LMDB PlyByte at one/four workers).
All CBVault memberships/replay counters and PlyByte ordered membership,
counted pages, full occurrence digests and replay counters agreed on
verified 25k annotated input. PlyByte before/after same physical file,
same plan, same official LMDB 1.0.3. Raw results in
research/shared-api-poc/evidence/convergence-47333318625.
CBVault active-lane four-worker original->candidate medians ms:
initial 2.724->2.534, rare bishop 57.048->50.804, opening 18.015->16.302,
strict 10.893->9.975, joker 26.994->25.194. Extracted original kernel
single-worker joker 47.008->57.796; active candidate 44.208.
PlyByte median ratios vary: four-worker strict-last-1 +9.2%,
variation-length +8.7%, rare -2.2%, ending+position -8.3%; single-worker
compound mirror +8.3%, metadata-result +7.9%, exclude-only -7.3%.
No global zero-regression conclusion; investigate inlining/codegen and
separate query compilation from replay before adoption. Benchmark
absolute latencies vary by runner, compare only paired arms.

Direct native visitor width probe (25k matches, retained native u32
scan slots): one worker narrow/wide medians 5.198/5.213 ms, four
2.590/2.609 ms. Both widths same allocation counts 63/68 per respective
worker count; output capacity 131072 vs 262144 bytes, allocation request
sum 463696 vs 725824 bytes at one worker. Compile median .922 us
(one worker) / 1.523 us (four); one allocation 1376 bytes. Request
sum is not live peak; process RSS evidence retained. Favor u64 public
candidate, not yet final; 1M/large output, counted pages, cancellation,
peak/RSS and complete native API migration remain gates.

CBVault first draft CI all three OS check/test jobs passed; standalone
branding check failed on new proposal wording, fixed in 5654396. The
Tantivy independent lockfile needed the shared dependency pin, corrected
in 5b35090; reruns 47333751109 and 47333678816 pending at checkpoint.
No public contributor discussion posted. Native API migration inventory,
readiness and release order above remain provisional. Full metadata
nominal type, CBVault native occurrence visitor, borrowed common
header/game traits, optional write traits and large-scale qualification
not implemented completely. Coordinate next work via the draft PRs.

## Metadata and native record contracts

Shared experimental pin 5b80e3ef89a59d7a1b8f15993cd9f2d40bafc2c2.
13 local shared tests passed. CBVault 5f82829 re-exports the actual
MetadataQuery as GameDataQuery, keeps native resolver and scan, shares
validation/text folding/rating/colour/endings, and moves native filter
extension to search_with_filter. CBVault CI 47336682561 passed.
PlyByte e15cdf3 uses that same nominal type with native compilation,
indexed candidates and borrowed replay. Shared BorrowedRecords GAT
exposes backend-native header/record views; CBVault uses caller GameBuf,
PlyByte transaction-bound moves and dictionary name slices. Owned
interchange remains separate. Material/pawn board predicates now shared
on PlyByte path; no public CBVault material/pawn query claimed.

Native run 47337569138 passed all five jobs. 25k same-file PlyByte
membership, counted pages, occurrence identity and replay counters
equal. Median full-query ratio candidate/base 1.0004 (one worker),
0.9942 (four). Four-worker strict-last-1 +9.05%, horizontal mirror
+8.07%; no global no-regression claim. Native per-stage profiling added
for residual queries, still requires measurement. Arbitrary Boolean
composition, separate event/site predicates, explicit missing operators,
common sort/pagination and complete borrowed variation iteration remain
open. Guiding-text import unsupported in PlyByte. Backend-specific
metadata ranges/fields must fail explicitly if not representable.

CBVault 44515db adds native per-record branch-path occurrence visitor
without owned annotated game materialization; canonical endpoint sort
and bounded result allocation, explicit cancellation/resource policy.
Nested classic/2CBH identity fixtures passed in compatibility run
47338724322 (all five jobs). Documentation lint corrected in 945c239.
Broad corpus and native resource/cancellation conformance remain open.

## Independent optimization and million-result identifiers

Draft CBVault PR #15, 5579978, private active-lane matcher only, no new
dependency or public API change. CI 47337763785 all six jobs passed.
Independent paired native run 47338724437 both jobs passed: four-worker
medians ms initial 2.723->2.553, rare 56.939->50.991, opening
18.890->16.608, strict 11.057->9.911, joker 27.745->25.152. One-worker
initial unchanged, remaining four improved. Owner review required.

Same run, actual standard 1M source, three repetitions per mode:
one-worker direct narrow/wide 206.216/211.135 ms, four-worker
85.923/89.268 ms. Median process peak RSS KiB one worker 466632/470412,
four 466736/470580; includes mapped pages, not live heap. Output vector
capacity 4/8 MiB. Four-worker streaming 86.879 ms, counted page
preparation 82.474 ms; page native capacity 100 bytes, all IDs checked
individually; no second full-width vector. Sort check used reversed
ordered IDs, not arbitrary metadata sorts. u64 remains provisional,
native u32 slots preserved, source-local mapping required.

Evidence: metadata-47337569138 and native-scale-47338724437 under
research/shared-api-poc/evidence. Neither convergence PR nor independent
optimization merged. Production preview remains independent.
