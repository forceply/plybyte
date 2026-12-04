# Mandatory CBVault 0.4.0 position-search baseline

Status: integration requirement, not parity acceptance or physical-format freeze.

## Immutable upstream provenance

- CBVault release-preparation commit: 3ce3c52b0f64ff228735ff9099fc84627b1d034d, remote release/v0.4.0, version 0.4.0, dated 2026-12-04. See baseline.json for exact source and GigaChess lock identity. At pin time, GitHub tag/release was absent and public Cargo sparse index ended at 0.3.0; recheck published tag, registry package VCS metadata/checksums and release notes before marking published-release parity. Do not silently follow branch/main or retag.
- Source review: CHANGELOG.md; docs/search.md; docs/search-validation.md; openspec/adr/009-canonical-chess-search-semantics.md; openspec/changes/archive/2026-12-04-search-position/specs/cbvault/spec.md; crates/cbvault/src/query/{mod,position,ending,scan,header,parse}.rs; crates/cbvault-cli/src/search.rs; crates/cbvault/tests/query_position.rs; scripts/bench-corpus/position-bench.py; scripts/{position-audit,test-position-public,query-paired-bench}.py. The separate *active* advanced-position-search-and-index-feeds change has unchecked implementation tasks; its proposed material/index feeds are not a released capability. A stale introductory comment in position.rs describing the old expanded window contradicts the accepted ADR and actual Tracker code; use the strict implementation/spec.
- GigaChess 0.3.1 fixes fullmove advance after White null moves. P0 and P3 must jointly pin one version in all production crates and verify Board96, moves2, custom starts, nulls, exact-key and corpus digests. Existing 0.3.0 historical runs remain historical; never rewrite their identities.

## Capability matrix (inspection, not passed parity)

| ID | CBVault 0.4.0 canonical capability | Current P0 unified native candidate | P3 handoff / gate |
|---|---|---|---|
| F01 | Look for: all specified men | Partial required role/color masks | Preserve; validate conflicts for fragment |
| F02 | Or: at least one men/square alternative; same square alternatives allowed | Missing | Typed disjunction; exact replay |
| F03 | Exclude: none of specified men; unspecified square free | Role/color forbidden masks | Multiple alternatives incl joker; exclude-only |
| F04 | White/black joker any occupied piece of specified colour | Missing | Explicit occupancy predicate; both jokers on Exclude require empty |
| F05 | Horizontal mirror rank flip plus colour swap | Missing | Transform whole conjunction coherently |
| F06 | Vertical mirror file flip, no colour swap | Missing | Ditto |
| F07 | Both includes identity, each reflection and both together | Missing | No mixed-orientation constraints inside a single board |
| F08 | Inclusive first/last labels, defaults 1..40, validated start/final included | Missing | Exact labels; no extra White move; no legacy bug mode |
| F09 | FEN fullmove vs record-relative numbering; preserve initial turn | Missing | Label move just played; increment only after Black including null |
| F10 | Length consecutive counted positions (default 1); can switch mirror orientations | Missing | Branch-local streak, reset outside window |
| F11 | Variations opt-in, branch-local label and streak; sibling branches isolated | Existing AllVariations replay, no streak | Shared replay/matcher; inherited prefix counts once |
| F12 | Games, Analysis, GamesAndAnalysis; deleted/text never playable | No typed kind; existing source projection skips non-games | Preserve typed record kind, stable native source IDs and unknown metadata |
| F13 | Game-data conjunction, cheap header prefilter | Partial: Filter supports text/either player, year, EloBoth, result, boolean combinations | Expand exact equivalent metadata semantics below, don't silently approximate |
| F14 | Mainline final mate/stalemate/check, OR within endings; scores AND endings | Missing | One replay where required; GigaChess authoritative |
| F15 | Ordered deduped game-ID search; streaming visitor, bounded exact count + page plan | Existing exact/partial rows; ID exact pages; partial fallback materializes | Complete membership and stable pagination for new query |
| F16 | Cancellation reports incomplete or error, never exact partial count | Cancel token/scoped reader | Midflight cancel before/during candidates, replay, page/count/aggregate |
| F17 | CBH/2CBH mapped/positioned, 1/N threads semantic parity | Native import 0.3.0, historical projections game-only | Both formats, annotated/full-tree, record-aware import; compare ordered mapped IDs |
| F18 | Invalid empty boards, repeated Look for squares, illegal window/length, invalid square, text+non-default kind; sacrifice refused | Basic mask validation only | Explicit Invalid / Unsupported; no ambiguous silent no-match |
| F19 | Short-circuit after settled match / beyond window, unless final board also needed; corrupt irrelevant suffix not decoded | Native stored games validated on insert; ordinary replay | For valid data exact parity. Source-import corrupt records diagnosed, not converted to valid games; document difference |
| X01 | Exact *placement* via complete fragment with exclusions; separate existing exact-key feeds | Exact semantic Board96 key, rights, legal EP, side, variant | Retain stronger state identity; do not compare with weaker fragment as same operation |
| X02 | Occurrence rows, path/ply/next, first or all | Existing exact/partial hits | Additional PlyByte capability; qualify independently, CBVault advanced API exposes game IDs only |
| X03 | Opening statistics on pattern matches | Existing exact/partial aggregate | Additional PlyByte functionality; define result contribution explicitly |
| X04 | General material counts, exact pawn masks | Not exposed by released PositionQuery; active future proposal | P3 experimental Pattern has these; integrate as extension, not release parity |
| X05 | Arbitrary pawn structures, relational predicates (attacks, pins, passed pawns etc.), arbitrary colour-independent matching | Not exposed by released PositionQuery | Evaluate separately; no claim of support without typed semantics and oracle |
| X06 | Sacrifice | Explicit Unsupported | Not a parity requirement; reject rather than guess |

### Metadata combinations: exact semantics required, not generic text equivalence

CBVault query fields include player last/first name with prefix/contains/exact, ignore-colours pairing, wins-only relative to named White line, tournament title OR place, annotator, date range including partial dates, ECO range including subcodes (Chess960 excluded), native header move count (classic cap), one/both/average Elo, rating difference, OR result selection (including distinct both-lost; forfeits map to result), final mainline mate/stalemate/check (OR group, AND result group), any-text/negated across players/tournament/annotator/source, native 2CBH time-control (classic Unsupported), extra bridge Filter and explicit text-record mode. Unicode Latin accent folding, Greek sigma and canonical normalization are not equivalent to current generic case folding. Missing ratings/dates do not satisfy ranges. Guiding-text search is a separate non-playable operation and must not be treated as an advanced position query. Preserve raw meaningful fields and explicit unknowns; import provenance is needed for native-only fields. Position+metadata parity is tested on fields actually preserved in both inputs. No lossy approximation or implicit unsupported criteria; full equivalent field support belongs in the production metadata/record contract workstream.

## Current source algorithms and evidence

Native CBVault has no persistent position index requirement. QueryPlan compiles fragment bitboards (12 colour/role planes and occupancy jokers) into up to four unique orientations. Header filtering, reused name folds, bounded sequential native header/read-ahead windows and reusable SearchContext reduce replay work. Tracker does early start match, last-window stop, branch-local counter restoration, one shared replay with final-position predicate, and short-circuit once settled. Ordered chunk execution/visit and count/page plans avoid unbounded speculative results; positioned and mapped I/O are separate execution controls. No released material, relational or pawn-structure search API beyond fragment constraints.

Upstream reports 20 synthetic integration tests mapped and positioned (40 executions), 15 Python acceptance tool tests, 22/22 independent oracle checks over 1,213 stratified licensed games, 66/66 exact discrepancy-accountability checks (11 cases x 2 modes x 3 worker counts), and 11,743,083 records/933,185,514 total plies including 3,084 null moves with zero verification failures. Source docs cite hosted 47240221280 (six jobs), 47241618143 (96/96 position configurations, 46/46 independent fragment checks, 24/24 full 25k exact-key configurations), and 47241618350 (six jobs). These are upstream-reported evidence, not independently rerun by P0. Private Mega data/IDs do not belong in this public repo.

Reported four-worker positioned medians after GigaChess 0.3.1: Pe2 Last=1 0.466586s; Bh7 default 9.765316s; Kg1 First=Last=10 relative 2.561676s, on licensed Mega 2026 M1 Max. Earlier canonical mapped ten-thread medians Pe2 Last=1 0.274s, Bh7 5.677s, Bh7 EloBoth>=2700 0.101s, mirror hv 6.725s, branch search Bc4 1..15 4.983s. These are internal search times and different data/hardware; do not calculate a PlyByte speedup from these numbers. Actual comparable performance requires matched public corpus, equivalent returned IDs/count/page, modes/workers and same runner.

## Integration interface for P3 review (proposal, not permanent API)

Keep shared logical types in plybyte-core, not CBVault or LMDB types. One Pattern predicate with LookFor/AnyOf/Exclude lists of typed piece or colour occupancy constraints, optional mirrors, inclusive move window and length, explicit Fen/Relative numbering; keep legacy Exact and Partial semantics (unbounded position query) distinct. Use explicit logical White/Black and role types (existing PieceMask convention 0 White/1 Black is not GigaChess enum ordinal). Prefer a new advanced Position variant and typed record scope in shared Query; P3 should review exact shape before P0 changes contract. RecordKind (Game/Analysis) must be a real typed source property, not magic PGN tag or unknown result heuristic. Default old Game-only projections remain readable, but new kind-bearing import identities must be versioned and separately hashed.

P3 supplies a single storage-neutral compiled predicate and cancellable walker with per-game summary builder and conservative may-match function. Proposed interfaces: compile(logical request)->validated plan; summarize(Game)->versioned reachability; may_match(summary,plan)->bool; visit_hits(Game,plan,scope,occurrence,cancel,visitor)->Result; explicit mainline-ending evaluation. P0 wires Source with pinned LMDB transaction and ordered candidate ID visitor (metadata candidate intersections and kind check before game read). Same matcher for writable and sealed. No dependency on a second persistent engine, no duplicate matcher in CBVault adapter, no independent writes to a derived index.

Summary necessary conditions only: union of ever masks, always masks, occupancy and min/max material may eliminate impossible candidates but cannot prove simultaneity, OR/Exclude, mirrors, persistence or temporal windows. All-variation summary may safely over-admit for mainline; do not reject based on a branch-specific constraint unless sound. P3 should propose compact summaries and optional proven window bins; measure summary bytes and selective/broad read counts. Exact replay for every remaining candidate. For missing or unrecognized summary, explicit replay fallback or corruption error; never empty results. Preserve exact postings/caches for existing exact queries; do not duplicate all positions per fragment. Candidate optimization must preserve order and metadata residual checks.

LMDB integration: one native transaction for game body/header/annotations, record kind, secondary keys, summaries, exact postings, hot aggregates and generation. Recompute summary only for changed start/tree; pure annotation/text/rating edits must not rewrite summary/unchanged moves. Insertion/deletion, rollback, map-full/ENOSPC, old pinned reader and compaction must cover summaries. Include summary in independent content digest; sealed readonly opens same authoritative schema and same matcher. No new pager/WAL. Tests on actual native mutation before format decisions.

Occurrence proposal for persistence: qualifying occurrence is a position completing (or continuing) a length-satisfying run, not every earlier position in it; shared branch root inherits already evaluated run and is not counted again toward length. Existing Hit branch path/absolute ply/next semantics remain explicit; branch-root alternate next move can be a separate occurrence without a second persistence increment. FirstPerGame uses documented mainline-first canonical traversal, not arbitrary first worker. CBVault comparison projects distinct sorted game IDs. For pattern aggregation, explicitly state whether first qualifying occurrence or all qualifying occurrences and actual next moves; no duplicate contribution from mirror orientations; reject unsupported aggregation modes rather than miscount. P3 review before freezing semantics.

## Independent benchmark contract and acceptance

cases.json contains 20 exact CBVault-compatible position/metadata workloads, including no-result/strict-window, mirrors, OR/exclusion, variation, persistence, numeric metadata, endings and record scope. compare.py independently evaluates the full smoke annotated PGN through test-only chess==1.11.2 (not production chess computation), verifies native manifest members and export SHA, confirms exact dense live source identity, compares ordered full memberships, repeat timings, counted first page and cross-mode/format/worker parity. Local oracle and acceptance harness unit tests (9/9) cover strict boundaries, custom Black start, null moves, mirror-switch streaks, sibling variations, promotion/castling/EP, metadata, invalid requests and equal-count wrong-ID negative control. Analysis-only on all-game fixture is a negative control, not proof that analysis records import correctly. Add native synthetic analysis and Chess960/zero-move/repeated/nested variations positive/negative cases, lossless record mapping and full occurrence oracle before closure.

The pair.py harness is ready for the P0/P3 adapter: it requires the pinned binary hash, verified independent oracle report, source/mapping/revision/native version/snapshot identity, same worker count, full source IDs and exact page/total parity; wrong-ID/equal-count and stale-generation negative controls pass. Adapter invocation and results are not implemented or claimed.

Comparison uses exact full ID stream SHA256 of ascending u64 little-endian source IDs (not only count), same annotated input and scope, 5 paired measured repetitions plus warmup, alternating execution order on same runner. Distinguish end-to-end open/CLI, native internal search, first page without total (CBVault no equivalent), first page + exact total, full IDs, and full rows/occurrences/aggregation (CBVault no equivalent). Report query/build time, physical indexed footprint and source bytes, replayed games/positions, candidate counts, native pages and cold file-local I/O vs warm reuse. For full-scale baseline without full independent oracle report determinism only; no parity acceptance on that evidence alone. No performance winner from one unrelated source. Verify mapping and full ordered result digest and exact totals against independent oracle before timing claims. Scale existing 3.41M public corpus is sufficient; no new 10M requirement. Preserve historical 0.3.0 exact-index runs as distinct baseline.

P0 owns API/contract review, adapter and benchmark acceptance. P3 owns algorithms and optimizations. Do not merge implementation or freeze storage layout until all relevant correctness and qualification gates pass. No stable packages, upstream submission or BlindBase migration.

## Independently retrieved upstream CI evidence

P0 downloaded public upstream 47241618143 smoke/extreme reports at 671014d, checked both source archive SHA-256 values, all 96 full-ID configuration signatures and three raw timing samples per cell, 46 completed public fragment checks (512-record stratified fixture), and 24 full 25k exact-key checks. Source diff from 671014d to 3ce3c52 is release metadata/version/spec/doc changes, not search implementation changes. Evidence archived in benchmarks/cbvault-advanced/evidence/upstream-47241618143. Smoke native 2CBH mapped internal medians 1/4 workers (ms): Pe2 Last=1 3.596/1.946; Bh7 78.482/41.931; Kg1 First=10 Last=20 33.741/17.784; mirrors/Length/OR/exclude 108.385/55.072; Nf3 EloBoth>=2200 1.096/0.825; Pe2+mate 81.825/41.140. Not paired against PlyByte. P0 independently re-evaluated all 23 controlled upstream requests over 15 synthetic games with its own evaluator; exact event memberships agree 23/23. Record analysis positive cases, full P0 corpus oracle, actual native integration and matched performance still outstanding.

## Acceptance extension and native integration checkpoint — 2026-12-04

The owner accepted the inventory and added explicit three-route, marginal
summary-cost and three-arm competitive requirements. Production acceptance
remains gated on advanced search. No change to storage-engine selection.

Published v0.4.0: Git tag object a5f2d5f8ffcdcc95a68b214fa7fc5e90371cfdde
peels to 09326bbcd8232ac766ff0d5530d38267db956930. Its Git tree
ca0b7d7e60680f13d68ad1a01a30d758b287f609 equals 3ce3c52 exactly. All three
registry archives match sparse index SHA-256, embedded release VCS metadata,
original Cargo.toml and packaged Rust/test/example/bench source contents
(78+17+67 files). See release-provenance.json. Retain baseline.json as the
historical immutable evidence identity rather than modifying archived reports.

P3 handoff a5547b47fbcb8526efab9c68bb14659a9109bf7d reviewed. P0 imports the
existing matcher, typed metadata proposal, and reachability codec into the
integration branch; only a scope accessor added to the matcher. The separate
sealed-only disk adapter and optional bitmap projection are not included in
this native arm. No second matcher. Existing exact postings untouched.
GigaChess pinned =0.3.1 in all active manifests, CBVault =0.4.0 in importer;
lockfiles refreshed. GigaChess source diff v0.3.0..v0.3.1 changes runtime
src/board.rs null/fullmove semantics and corresponding Board96/replay fixtures;
release/docs/tests also change. Canonical preparation obtains dependency
versions from actual lockfile. Full corpus regeneration and cross-platform
regression still require CI. Preserve old evidence.

P0LAB03 is an experimental generation, not production format. Same native
transaction contains optional fragment-summary table with P3 v1 217-byte
payload, domain-separated content digest, explicit persisted summary profile,
old/new move-tree comparison, and measured summary builds/writes. Annotation,
text and rating-only edits skip summary construction; changed tree recomputes
one game's summary and writes only if encoded bytes change; deletion removes
summary and digest. Verify reconstructs each summary and checks counts and
digest. Mainline advanced route reads split moves2 without annotation table;
variation route currently reconstructs full tree because alternatives share
the annotation payload. Both use P3's same compiled matcher. Current native
API is game-only and supports existing Filter + ending predicates; typed
analysis and extended facts, material/pawn integration, general advanced
pagination/aggregation and resource-safe large query streaming remain open.
P3's material/pawn Pattern remains an experimental separate route, not a new
production integrated feature. Local bundled-binding tests: 3/3 native
including rollback, old native reader across writer, annotation no-write,
compaction/read-only and deletion; 9/9 P3 advanced tests; adapter and CBVault
0.4 importer type-check. Official-native CI required.

Three-arm benchmark (lmdb-advanced-native.yml) builds the released baseline
and official 1.0.3 native candidate on the same runner. Full annotated 25k
dense live-game source mapping is checked against verified native corpus and
archived complete independent oracle. A CBVault; B physically no-summary
unified store; C same schema with 217-byte summary; one worker, identical
membership/count/page, five warm and three file-local eviction trials, rotating
order, actual compacted file sizes/import costs, per-query replay and summary
read counts. Cold eviction is advisory and process block-input counts recorded,
not a guarantee of cold physical storage. Both PlyByte arms retain exact index
for equivalent storage, but advanced queries do not use it; counted pages
currently collect IDs before returning prefix. No comparative results yet.

Baseline run 47249904324: 160 exact full independent 25k native configurations
(20 cases x 2 formats x 2 I/O modes x 2 worker counts, three samples per cell);
counted first pages also passed. 28 focused configurations per rich/standard/
scale tier passed determinism and recorded IDs; independent full replay only
smoke. P3 native 25k report independently checks a 250-game prefix and all
23 external membership sets, not a replacement for P0's complete oracle.
Need positive analysis fixture, independent full occurrence stream, precise
metadata facts, final-board classification, advanced edits/cancel/cursors and
broad workload optimization before declaring parity.

Existing qualification checkpoint (before P0LAB03): 47245425306 passed all
six package jobs and 72 consumer + 72 return legs. P0 verified package hashes,
sealed images, all exchanged data hashes and return identities. 267 games,
17 queries. 47245425218 checksum-free representative C workflow succeeded;
all 36 return reports show 1.0.3 4096-byte pages, 140977 occurrences, 127956
groups. 47249904181 official layout/lifecycle workflow succeeded; raw reports
archived. Native checksums still disabled due to known compact-copy defect.
47245425242 durable edits at 25k/100k succeeded, million tier remains pending.
Individual durable edit medians 25k/100k: header .278/.286ms, annotation
.237/.251ms, rating .833/.817ms, mainline .346/.356ms, variation .394/.398ms,
insert .458/.499ms, delete .465/.489ms. SQLite 100k respectively .185/.149/
.161/.202/.174/.163/.151ms; existing control maintains less index state.
No write-speed superiority claim. Historical 25k/100k unified physical files
214595712/645810304 bytes including side files, unchanged during trace; no
compacted size claim. New summary update overhead still needs paired measurement.
P0LAB02 portability evidence retained, must repeat on new generation.

P3 next work: compact summary ablation (ever-only, lower/upper masks,
material/pawns, terminal flags, move-range/block summaries), actual marginal
native bytes and pruning, broad initial-position fast path, ordered parallel
execution and exact occurrence digest. Avoid a full persistent inverted
index unless measured benefit justifies bytes and update overhead. Request
P3 independent test/benchmark evidence and interface review before final
schema. P0 coordinates official-native three-arm and mutation/packaging reruns.
