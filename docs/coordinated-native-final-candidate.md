# Coordinated native dependency qualification

Status: all exact-revision technical gates passed and P7 isolated
application acceptance completed (2026-12-06). This remains the exact
qualified experimental dependency candidate. It is not publication, production migration, API freeze or
breaking-merge approval.

## Immutable source identities

| Component | Exact revision |
|---|---|
| PlyByte experimental native candidate | a3cc8acf6d9239f105ec2300eb8a36078bbba0e9 |
| Common native contracts | a8226404199d97de4160e0cd15ee8588090c18eb |
| CBVault experimental native candidate | 9a11eed03b600be7dd110165fa478233064dbb4e |
| Independently accepted optimized PR16 | 252ea14d50392a7daf08a700238a60d17b584730 |
| Accepted practical PlyByte 0.2.0 implementation | a289b03439ba40f7846e9a75d4dae74e2f1e2f90 |
| P7 independently evaluated experimental checkpoint | df341fb99c7537b55faaea78b4eacb4c12e82e91 |

P7 must use the exact candidate Git revision, not a moving branch or
the independently accepted legacy PR16 reference. Common contract type
identity is shared through the pinned dependency; do not create a second
local copy of the public query model. Keep the practical and legacy
application routes available. Provisional coordinated version targets:
PlyByte 0.3.x, CBVault 0.5.x, common foundation 0.1.0.

## Application migration

Use the existing versioned typed route, with `plybyte::native_query` as q.
Construct the native `q::Query` from the typed record expression and explicit
eligibility, sort and projection. Do not rerank only the returned page or
silently reinterpret the legacy Polyglot/ply-cutoff/rating/partial-date route.

- General IDs: `ReadSnapshot::shared_query_page(&query, &request)`.
- Exact general membership count only: `shared_query_count(&query)`.
- Attributed evidence for one selected record:
  `shared_record_witnesses(GameId, &query)`, with the explicit witness projection.
- Opening aggregates: `shared_opening_statistics(&query, &target)`.
- Opening ranked rows: `shared_opening_rows(&query, &target, &request)`.
- Exact opening membership count only: `shared_opening_count(&query, &target)`.
- Existing combined `shared_opening_page` remains available for compatibility,
  but avoid it for repeated pages or a changed sort when aggregates are retained.

CBVault's matching session methods are `page`, `count`, `record_witnesses`,
`opening_statistics`, `opening_rows`, `opening_count`, and `opening_page`.
`search_ids` intentionally returns complete ascending ID membership in one
serial native traversal. The typed session is currently a one-worker
executor; retain CBVault's existing independently qualified optimized legacy
parallel API. Do not present the one-worker equivalence qualification as a
4/10-worker replacement qualification.

Use `q::PageRequest::new(1..=1000)`; request `with_total()` only when required.
`PageRequest::count_only()` has no rows or continuation, and rejects a resumed
cursor. The explicit count-only convenience methods normalize sort to Id.
The query must use ID projection for pages/counts. A count is exact, not
an estimate. Count-free ID rows can seek from the exclusive native cursor
and stop after one extra match. Non-ID sort pages may still scan all
eligible candidates. Counted/selective position traversal retains existing
postings where appropriate. Native execution chooses its plan; do not force
every filter through postings.

`OpeningStatistics` contains a sort-normalized selection, snapshot, exact
target, total and complete continuation buckets. Reuse it for another page or
sort only if `stats.matches(snapshot, &query, &target)` returns true. A
different source/generation, selection or target invalidates it. Ranking and
counts can be requested independently; the application owns retention of
this bounded aggregate object. There is no new persistent cache or mandatory
index. `OpeningRows` contains the snapshot, rows and Page (optional exact
total and next cursor). Each row has source-local ID, first matching mainline
record-relative ply, optional moves2 continuation. None means terminal; a
null move is a real moves2 word. Each eligible game contributes once, at its
first mainline target occurrence. Buckets distinguish wins, draws, both-lost,
unfinished and missing/unscored; positive available ratings contribute to
per-color sum/count, not zero or missing ratings.

### Portable cursor

Native cursors now have an experimental v1 bounded binary encoding
(`Cursor::encode()`, `Cursor::decode(bytes, expected_snapshot, &query,
Option<&ExactPosition>)`). `CURSOR_WIRE_MAX_BYTES` is 256 KiB. Encode after the
native reader returns a cursor. Decode against the expected *live* snapshot,
not an identity taken on trust from client bytes. In PlyByte, construct
`q::Snapshot { source: snapshot.id().source, generation: snapshot.id().generation }`
inside the pinned read. In CBVault use `session.snapshot()`. Pass None for
ordinary query pages and Some(target) for explorer pages. Use the decoded
native Cursor as `request.after(cursor)`. No page-local reranking or
prefix+offset masquerading as an actual cursor.

The wire token is little-endian, versioned, and carries the exact structural
typed query, sort, eligibility, projection, target, snapshot and rank
boundary. It contains query text; it is not authenticated, encrypted or a
credential. The application must authenticate externally supplied tokens
(e.g. MAC/signing or a server-side opaque handle) and enforce transport size
bounds. The native decoder refuses stale snapshot, changed query/target/sort,
unknown version, malformed flag/key and oversize payload; execution
revalidates the binding. Do not promise cursor compatibility across changed
experimental wire versions or dependency revisions. CBVault uses a
process-random namespace plus session serial; it is session-scoped, not
persistent across reopens or processes. The caller must keep the native
source files immutable; CBVault has no LMDB-style MVCC.

### Supported predicates and validation

| Category | Current shared native support |
|---|---|
| Metadata | Boolean All/Any/Not; white/black, event, site, ECO, round, annotator, source text (prefix/contains/exact folded); year and per-color Elo ranges; partial date, score, time-control, Missing/Present |
| Exact/advanced board | full exact position, fragment required/alternative/excluded/jokers and mirrors; role-count ranges; exact pawn mask |
| Material | qualified per-color Q/R/B/N/P/minors/non-pawn total including king; signed Black minus White; combined totals; ignore colors; positive/negative doubled, passed, connected, isolated, backward pawns; qualified bishop, symmetry and wing predicates |
| Temporal | inclusive window, FEN or record-relative move labels, consecutive-position persistence, mainline/all-variation scope; mainline terminal classification |
| Eligibility | Games, Analysis, GamesAndAnalysis; inactive/deleted/nonplayable excluded; GuidingTexts unsupported |
| Sorting | ID, year asc/desc, white/black Elo desc, strongest desc, partial-date asc/desc; missing last and ID tie-break |
| Deferred or unsupported | Tablebases, Blocked/Not blocked, sacrifice, unspecified annotation/manoeuvre/repertoire/medal/cross-database semantics; no silent approximation |

PlyByte provides exact MainlinePlies and time-control field capabilities.
CBVault does not expose exact MainlinePlies, because the native header move
count may be capped. Time-control flags are supported in 2CBH, not classic.
On PlyByte require nonempty playable mainlines with Games AND
MainlinePlies >= 1 where the application requests that scope. Do not remove
this criterion when adapting to another backend; refuse unsupported scope.
For strongest ranking use twice the exact mean of available positive ratings,
then highest individual rating then ascending ID. Partial date ranking
uses known year/month/day with absent components zero and entirely missing
dates last. Other sorts retain stable ascending ID ties.

Call `Query::validate`, inspect `shared_metadata_capabilities()` or
`session.capabilities()` (field/eligibility/sort), and preflight with
`ReplayPlan::new(query, &caps, true)` for general native execution or
`CompiledMetadata::new(query, &caps)` for explorer metadata-only selection.
Compile before replay. Validation includes all leaves, even short-circuited
ones. Material total/difference are exclusive, invalid ranges and
contradictory flag pairs fail. An unsupported predicate is not a valid empty
result. The common Fact type distinguishes missing, undecodable, unsupported
and value; three-valued Boolean evaluation does not turn missing into a
positive NOT result. Only Yes selects a record. Common QueryError retains
Invalid/Unsupported/Undecodable/Cancelled/StaleCursor/CursorQueryMismatch/
SnapshotConflict/ResourceLimit/Backend. CBVault exposes Contract errors
separately from native Database errors. The present PlyByte adapter maps
Invalid and cursor mismatch/resource limit to Error::Invalid with specific
messages, undecodable to Corrupt, snapshot conflict to Conflict,
Unsupported/Cancelled/StaleCursor to their corresponding variants, and
backend failure to Io. Preserve structured preflight errors at the transport
boundary; do not claim the current native error enum has separate variants
for every common error.

### Occurrences

The exact identity includes piece placement, side, variant, active castling
rook squares, and legally capturable EP. Clocks are excluded. Construct an
ExactPosition from a valid GigaChess board with the correct variant and live
check caches. Mainline start is ply zero; null moves consume plies normally.
Windows are inclusive counted move labels; persistence is consecutive
positions. Variation parent prefix is preserved, branch root is not counted
twice, sibling runs do not leak. `Exists(A).and(Exists(B))` means independent
existence, while `Exists(A.and(B))` means simultaneous board conjunction.
`Not(Exists(A))` is not `Exists(Not(A))`.

Witnesses identify source-local game, compiled positive existential clause,
path of pairs (parent-line ply, alternative ordinal), record-relative
endpoint ply, start_ply of the persistence run and optional continuation.
Mainline path is empty. Sort order of witness output is variation path,
ply, continuation, clause. FirstWitnessPerClause returns the canonical
first positive witness for each satisfied positive leaf; AllWitnesses
returns all exact positive witnesses for the selected record within the
charged allocation limit (`MAX_WITNESS_BYTES`, 16 MiB, not serialized
wire length; up to 64 existential clauses, path length <=256 components).
A negative conclusion is not assigned a fabricated positive witness.
Nonmembership is None; Some(empty) means membership without positive
evidence. No silent truncation: ResourceLimit on budget exhaustion.
The application may page a bounded already-materialized vector, or use
first-per-clause by default. A native streaming witness-page cursor is not
implemented in this milestone; do not promise unbounded witness retrieval.

### Physical compatibility

No storage engine, page-size, physical table/index schema, record encoding,
LMDB/Heed3/GigaChess version or Board96/moves2 contract change is introduced
by the final read-API changes after df341fb. Official LMDB 1.0.3, Heed3
0.22.1, GigaChess 0.3.1 and 4 KiB pages remain the established baseline.
The source diff against df341fb leaves vendor, core record types,
compact-record encoding and posting implementation unchanged. Reference
uses existing exact postings; Personal/Compact retain native replay
fallback. No new material index/sidecar. Preserve closed-handle backup and
snapshot/source/generation checks, Windows single owner sidecar constraints,
and no simultaneous mixed-version writers. Use a read-only copy first for
application acceptance, verify source bytes and actual query results. Prior
six-platform physical interchange and practical durability qualification
remain independent; the new API does not reinterpret logical export as a
physical snapshot or migrate database bytes.

## Evidence

- Owner accepted df341fb, all seven workflows passed.
- Independent corrected/optimized PR16 accepted at exact 252ea14, reviewer
  f32b19d: 11,743,083 licensed physical records, 82/82 independent licensed
  oracle checks, 12 full-database reproduction checks and all 72 paired
  configurations with exact membership and replay diagnostics. The local
  agent checked sizes/timestamps unchanged (not full licensed member hashes).
  The aggregate receipt is public; private raw records stay local.
- Equivalent complete ID benchmark 47622028629 versus specialized
  47622627085: same frozen public corpus per tier, same one worker, exact
  full ascending ID membership and count, no witnesses or pagination,
  one warmup and nine alternating measured repetitions. Both tiers exact.
  Rich shared/legacy median ratios total minors 1.038, signed difference
  .978, passed length3 .993, backward 1.016, rook .843, opposite bishops
  .849. Generic mixed/variation/witness paths retained.
- P3 47614099308 passed 4/4. Scale report: 3,410,497 games, corpus archive
  SHA-256 95884872953a86451e37ec99c4f4ebcb9070e5914d2e154ab7a6996ec29458aa,
  source b654513998f045bdf46e2b51e3922a222bc5bdc8. Six execution modes,
  8 workloads x first/all, exact membership/occurrence identities; mutation
  and combined predicates passed. Rook first 30.905 -> 4.999 s,
  225,226 matches; all 4,865,810 witnesses, 31.928 -> 5.623 s.
  Pawn endings first 31.655 -> 3.077 s, passed all 31,131,070 witnesses.
  Broad passed/symmetry use replay rather than ineffective summaries.
  No implication that PlyByte is faster than CBVault for every workload.
- Baseline root profiling 47622186512 rich 100k: facts 49.778 ms,
  header/filter 14.777, moves 19.034, board start 3.483, continuation 5.945,
  aggregate 4.003, rank 10.498, instrumented wall 137.374;
  uninstrumented combined 92.421. Per-record clocks introduce overhead.
- Split output 47622855235 both corpus tiers passed. Rich root next combined
  86.115 ms vs next count-free ID row page .043 ms, stats 76.065,
  counted rows 54.083. Non-ID rankings still scan candidates.
- Root fast-path f3910eb run 47648335682 both passed. Rich root combined
  98.638 vs 122.444 ms same-snapshot unoptimized root control, strongest
  99.017 vs 123.045. Count-only selective posting fix at final candidate
  avoids the f3910eb counted-ID fallback; smoke e4-Nf6 count .283 ms,
  root next count-free ID .034 ms. Do not compare absolute times across
  independent runners as an exact speedup.
- Final equivalent rerun 47649922154 at the exact candidate also passed both
  tiers; every workload's ordered digest equals both earlier equivalent
  runs. Rich shared/legacy medians: total minors 499.619/530.008,
  signed difference 152.768/166.707, passed length3 626.100/697.009,
  backward 372.469/411.920, rook 633.226/784.425, opposite bishops
  604.754/767.852 ms. All six improve in that paired run; no claim of
  universal statistical performance or multi-worker equivalence.
- P7 df341fb isolated application acceptance, issue #7 comments 7453749460
  and 7457330064: final 3191/3191 frontend tests (404 files), 304/304 native
  adapter, strict Clippy, authenticated native/standalone/tandem parity.
  Exact 100k generated CBH and 2CBH imports each, full common-fact/moves and
  imported-record readback equality, four logical explorer digests and
  unchanged source bytes. Independent immutable Reference 100k results:
  33 count-free pages cover IDs 1..1000, sort-independent totals, filtered
  rank oracle 250 members, unchanged statistics across sort, mismatched
  cursor rejection, GUI retention of same-selection aggregates.
  Debug shared-host earlier medians practical/projection/convergence: root
  4082/1682/1379 ms, e4 3735/1526/407, deep 3716/1594/327,
  count-free first 1026/51.5/45.8, next 1061/44.5/43.4.
  Highly selective metadata and either-player cases slightly trail the
  independent projection baseline; timing is not an isolated release-build
  performance guarantee. Recheck the new native count/split/cursor paths
  on the same frozen app corpus, including metadata selection, score/rating
  buckets, stale cursors, terminal/custom/variant behavior and source bytes.
  Preserve versioned legacy route for cases with different rank/identity.
- Practical version-aligned 0.2.0 bundle preserved at exact source 3b1e802
  (run 47600802880). Reverified all 21 entries against SHA-256 and byte size;
  archive SHA-256 026515d5d343fe6aa4287534fd46209100b96e97bbdfd72071868e6fe7084c30.
  Public release and tag list remains empty.


## Exact final gate receipts

The following workflows qualify a3cc8ac and the pinned CBVault revision.
Do not substitute a moving branch or a prior checkpoint's green badge.

| Gate | Run | Final status |
|---|---|---|
| Shared contract matrix (a822640) | 47649420127 | Passed |
| PlyByte platform correctness | 47649716051 | Passed |
| Paired native conformance | 47649716060 | Passed |
| Million-game selected | 47649716065 | Passed |
| Native convergence | 47649716073 | Passed |
| Reference pagination | 47649716139 | Passed |
| Tantivy compatibility | 47649716058 | Passed |
| Indexed/split/count-only explorer | 47649715827 | Passed |
| Equivalent specialized Material | 47649922154 | Passed |
| CBVault platform and native formats | 47649685223 | Passed |

All ten workflows completed successfully (34/34 jobs). The independent
P3 scale workflow also passed all four jobs. The final 25k/rich pair
qualified 42 workloads per corpus. Million-game report: all 1,000,000 IDs;
373,084 passed-pawn length-3 matches and 6,160,673 witnesses; 66,050 rook
ending matches and 1,442,915 witnesses; 216,182 independent variation
matches and 1,830,091 witnesses; terminal mate 251,900. All eight workloads
complete.

Final rich 100k explorer median milliseconds, same snapshot:

| Workload | Auto combined | Replay control | Statistics only | Counted rows | Count only | Next count-free rows |
|---|---:|---:|---:|---:|---:|---:|
| Root ID | 69.203 | 86.531 | 68.379 | 46.546 | 46.392 | .041 |
| Root strongest | 69.612 | 90.932 | 67.937 | 47.358 | 46.083 | 47.412 |
| e4 date | 52.697 | 264.620 | 48.504 | 35.153 | 34.573 | 35.193 |
| e4 either-player | 40.095 | 102.942 | 37.981 | 33.687 | 34.124 | 33.581 |
| e4 both/year | 28.558 | 28.623 | 29.153 | 29.067 | 29.258 | n/a |
| e4-Nf6 selective | 1.880 | 493.371 | 1.351 | 1.186 | 1.144 | 1.178 |

The both/year filter chooses header-first scanning; the selective e4-Nf6
path examines 1,017 candidate headers. Root next combined page 71.231 ms
versus count-free ID rows .041 ms; retaining validated statistics avoids
recomputing them. Non-ID rankings remain potentially full-candidate scans.
These are public-corpus native medians, not frontend latency promises.

All technical gates and the P7 isolated application acceptance gate passed
on the source pins above. Consolidated application release acceptance and
explicit owner approval remain separate requirements. No publication, package version tag, breaking
merge, production migration or unrelated feature work is authorized.
Machine-readable gate identities and report digests are in
coordinated-native-final-candidate.json.


## P7 isolated application acceptance — accepted

Source: [P7 final receipt](https://github.com/itshak/plybyte/issues/7#issuecomment-7458250651).
BlindBase implementation 91e5006f, acceptance ea7439be, branch
experiment/p7-final-native-acceptance; practical fallback 4902e4cd and
preceding checkpoint 41d3a749 preserved. The existing application CBVault
bridge remains 0.4.0; the independently qualified upstream revision
9a11eed is not an application dependency adoption claim.

Reported checks: 3191/3191 frontend, 304/304 owner, 35/35 independent
differential, six compatibility profiles, authenticated native/standalone/
tandem transports, strict Clippy, TypeScript and bundle checks. The preceding
same-pin checkpoint passed 17/17 ChessBase integrations and equivalent
100k classic/2CBH readback with unchanged source hashes. General and explorer
pagination crossed 1000 records. P7 corrected empty optional fragment Or/
Exclude adaptation and retained native exact counts/statistics/rows.

Paired same-corpus application debug transport medians (practical / shared,
ms): metadata first 1256.87 / 51.26, next 1063.88 / 50.70, root 4750.24 /
1454.66, e4 4116.32 / 439.61, filtered e4 2651.86 / 678.18. Owner peak RSS
105952 / 59760 KiB, including mapped pages. Measurements predate the final
fragment-only correction; they are not release-build latency predictions.
Some either-player ranked-only projections regress versus df341fb.
Investigate with equivalent outputs on the same snapshot; do not conceal
regressions by substituting incomplete or approximate rankings.

The original isolated adoption gate is closed. Seven integration conflicts,
physical VoiceOver/JAWS on exact packaged binaries, consolidated application
release certification and owner approval remain. New annotation, geometry
and future search development is isolated and not an adoption authorization.
No production dependency replacement, publication, migration or release tag.
