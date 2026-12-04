# P3 handoff: canonical advanced query semantics

Status: working experimental implementation and native membership evidence, not production parity approval. Coordinate the shared contract and authoritative transaction through P0's existing OpenSpec change `integrate-cbvault-040-position-parity`; this extends P3's existing research change rather than creating a competing production schema.

## Authority and provenance

Reviewed merged CBVault source `09326bbcd8232ac766ff0d5530d38267db956930` (workspace version 0.4.0), not an earlier contributor revision. The public release/tag was not available when checked; the CLI was actually built from that immutable source in a disposable checkout. See its `openspec/adr/009-canonical-chess-search-semantics.md`, `docs/search.md`, `docs/search-validation.md`, `docs/position-search-acceptance.md`, `openspec/specs/cbvault/spec.md`, archived 2026-12-04 search-position change, `crates/cbvault/src/query/{mod,position,header,ending,names,parse,text,scan}.rs`, query_position tests, position-audit and corpus benchmark scripts. ADR and tracker supersede the stale expanded-window wording in the position module's introductory comment. Upstream private Mega validation (11,743,083 records; independent replay, controlled ChessBase comparisons and documented Gate A/B) is upstream evidence, not rerun here. Do not mimic ChessBase's window expansion, missing-record or persistence defects.

P3 pins GigaChess 0.3.1 in both workspaces. White null does not advance fullmove, Black null does; Board96 and moves2 remain authoritative. Existing experimental native importer still uses published CBVault 0.3.0 pending coordinated adapter upgrade. Historical 0.3.0 measurements retain their original identity. Canonical preparation now reads versions from Cargo.lock instead of hardcoding them.

## Capability inventory

A working lab predicate is not a production field mapping. All rows below require native adapter and unified contract qualification unless explicitly marked existing.

| CBVault capability / actual field | Canonical behavior | P3 status / remaining work |
|---|---|---|
| white, black, names_match | Last/first names independently; prefix default, exact or contains; Unicode normalization | Typed Player + Needle; identity IDs additional; verify all name-table normalization and split mappings |
| ignore_colours, wins_only | Pair names in either orientation; wins-only follows White-line selected player, not board White | Implemented; validate requires White selector |
| tournament | Match title OR place | Implemented against event/site facts; map native tournament/place |
| annotator | Text match | Implemented typed fact; native mapping and name components needed |
| texts_match | Contains default; exact/prefix supported | Implemented selectable per needle; adapter sets defaults |
| date | Open inclusive bounds, partial dates, absent year not a match | Implemented Gregorian validation and partial bound semantics; native date facts needed |
| eco | A00–E99 and subcode range; Chess960 excluded | Implemented typed bounds; preserve native subcode, no guessed code |
| moves | Inclusive stored mainline move-count range, classic capped at 255 | Implemented numeric predicate; distinguish native stored count vs logical full count in shared adapter |
| elo | One, both, average, inclusive bounds | Implemented; average uses double sum, no rounding; zero/unknown rejected as appropriate |
| elo_difference | Absolute gap, requires two known ratings | Implemented inclusive range |
| results | OR selected 1-0, 0-1, draw, both lost; no selection = all; forfeits count by normalized outcome | Typed Score includes BothLost, Unknown, Unfinished; native forfeit/loss-loss mapping needed |
| endings | OR mate/stalemate/check on final mainline board, AND score predicate | Implemented exact GigaChess classification; scoped path may replay twice; fuse later |
| text_records | Guiding texts, not playable, date/extra only | Typed scope and validation; position query rejected; metadata-only native stream still needed |
| record_scope | Games default, Analysis, GamesAndAnalysis; deleted excluded | Typed scope with NonPlayable/Inactive; scoped test; native source mapping needed |
| any_text | Across players, tournament title/place, annotator/source, optional negation | Implemented fact matching; verify native concatenation and absent-text semantics |
| time_control | Classical/rapid/blitz/correspondence from native facts; classic backend unsupported | Typed enum and adapter capability check; native mapping not qualified |
| extra | Bridge Filter AND rest | Existing Filter composed with Criteria; enumerate bridge-only fields at adapter boundary, refuse unsupported |
| position | Partial fragment predicate | Implemented all three sets, colour jokers, mirrors, strict temporal constraints, variations |
| Look for / Or / Exclude | All required, one of entire Or set if present, none excluded; one coherent orientation | Implemented; conflicting required square/invalid square rejected |
| mirrors | Horizontal rank reversal + colour swap; vertical file reversal; both includes composed orientation | Implemented; persistence on union of orientations, no mixed fragments |
| First/Last/Length | Inclusive strict window, no padding; consecutive eligible positions | Implemented; branch state and streak copied before alternative; no duplicate root increment |
| numbering | Fen or Relative, initial/final label semantics, nulls | Implemented; black-to-move and null regression |
| variations | Mainline default; opt-in independent branch tracking | Implemented nested/sibling regressions |
| sacrifice | Explicitly unsupported by CBVault | No speculative predicate; adapter must refuse |
| source, round, subround | Source is part of CBVault any-text; round/subround not separate GameDataQuery fields | Additional typed standalone predicates; native facts required |
| exact state, occurrence next moves, opening aggregation | PlyByte additionally preserves exact state including variant, rights, legal EP, side; existing exact occurrence and aggregate path | Existing separate API/index unchanged; advanced qualifying occurrence visitor added; unified advanced aggregation/pagination remains |
| material counts, exact pawn structure | Not released CBVault 0.4 GameDataQuery fields | Existing PlyByte Pattern experiment; extension, not required parity |

Missing fact and unsupported capability are different. RecordSource must validate requested fields before execution. Positive missing numeric/text criteria do not match; negation is an explicit predicate, not a fabricated value. RecordKind is logical metadata, not a proprietary storage enum. Unknown records cannot default to ordinary games by convenience.

## Matcher and storage-neutral API

`plybyte_index_lab::advanced::{FragmentQuery, Fragment, Man, CompiledFragment, MoveNumbering, FragmentSummary, Work}` is the candidate shared semantic engine. `CompiledFragment::new` validates and compiles up to four 14-lane masks; `matches` delegates to `visit_hits(game, occurrences, cancel, work, visitor)`. The occurrence is the board ending or continuing a qualifying streak, not the earlier prefix. Mainline precedes alternatives; path pairs, absolute ply and next move retain existing Hit meaning; terminal next is None. An inherited qualifying branch root can emit a distinct alternate next move, but cannot increment the streak. A qualifying final board is not lost at a strict upper move limit. Cancellation and invalid/overflow errors propagate; incomplete visitor output is not a successful complete result.

`FragmentSummary::{VERSION, BYTES, build, encode, decode, may_match}` is a portable v1 217-byte conservative reachability payload (same existing reach record). Build walks all variations; no index-specific dependency in matcher/summary. For a given orientation, a required man must appear in ever mask, an OR must have at least one possible member, a forbidden man cannot be always present. Rejection combines these necessary conditions, unions possible orientations. Colour occupancy lower bound (union of always-piece masks) may under-reject but cannot over-reject. Summary cannot prove temporal co-occurrence, move range or persistence. Exact replay remains mandatory. Scope filtering and metadata are independent of these necessary conditions.

`advanced::records::{Criteria, CompiledMetadata, RecordFacts, RecordSource, RecordKind, RecordScope}` is a typed proposal for P0 review. Backend implements facts and validate_metadata, including explicit unsupported fields. Header predicate applies before replay; endings classify final mainline. `DiskIndex::visit_fragment_scoped` composes existing Filter with typed facts. It is ID streaming, not a full implementation of stable public pagination, sorting or aggregation. The unscoped lab visitor is for already eligible playable corpora.

## Reuse assessment and recommendation

A (independent implementation plus shared conformance) is working in P3. B (extract primitives into existing appropriate library) could share validated pure masks, mirror transformations, streak/window semantics, branch traversal policy and normalization if maintainers agree. C (new public shared crate) adds release coordination and API obligations without demonstrated benefit; do not create it now. D (common logical contract, backend-specialized execution) is recommended for the product boundary: CBVault adapter uses its upstream API, PlyByte native uses one reviewed canonical matcher integrated into the existing transaction. Reuse the matcher and conformance cases across all PlyByte storage profiles now; do not maintain another private native matcher. GigaChess owns chess moves, not application query policy. CBVault name resolution, record eligibility extraction, byte decoding and scan scheduling belong to its adapter, not a shared bitboard library. Extract across projects only after maintainer/P0 review and measured regression qualification. No upstream changes made.

## Physical experiments and planner

Existing exact postings remain unchanged. Reachability scan screens candidates without decoding game bodies; MetadataFirst point-reads only the numeric candidate set. Auto uses a small numeric candidate set (<=4096), otherwise samples up to 128 summaries; >=90% possible chooses replay, otherwise reach scan. These are research heuristics, not correctness conditions. Diagnostics expose chosen plan, sample counts, summaries, records, headers, bodies, matches, positions and replayed moves. The replay plan's ID source is the reach table, without decoding its summaries.

Optional FragmentPostings transposes the sealed summaries into 1792 compressed RoaringTreemap bitmaps (ever/always x 14 lanes x 64 squares). Intersect required postings smallest first, union Or, subtract always-forbidden, union orientations, then intersect metadata candidates. Snapshot identity is checked. No physical format change: currently rebuilt in memory, not persisted or incrementally maintained. Explicit Inverted plan avoids scanning every per-game summary; typed scoped adapter and Auto integration remain. Compare serialized bitmap payload separately from heap/RSS. On annotated 25k: 3,824,104 bytes serialized, 232.355 ms projection construction, 67,907,584-byte redb file, 338824 KiB total peak RSS (not isolated bitmap memory).

Future tradeoffs: block-level ever/always summaries can cheaply reject broad ranges; move-label bins can reject candidates for narrow windows only if FEN/relative and branch semantics are sound; position-range postings and rare anchors need storage/update measurements. Material/pawn summaries remain useful. SIMD and incremental masks may help but need same-membership benchmarks. Do not construct every fragment combination. For broad first-position queries, avoid full body loads when safe via explicit start-position postings or lightweight prefix replay; current broad queries lose to CBVault native scans. Add parallel ordered replay with bounded workers and cancellation, not an SQL optimizer. Planner estimates must never alter acceptance.

## Evidence and reproduction

Raw files under benchmarks/p3/:
- advanced-fragment-redb-25000.json: initial reachability screening.
- advanced-fragment-inverted-redb-25000.json: seven workloads, five samples per plan, adaptive and inverted screening.
- cbvault-040-controlled-oracle.json and cbvault-040-controlled-inverted.json: 23 cases over 15 independently generated synthetic games with Python-chess.
- cbvault-040-native-25000.json: actual merged CBVault executable, both native formats, five I/O/worker configurations, complete ordered IDs compared; independent Python-chess prefix 250 games for every case. Both complete native PGN exports SHA256 6e6eb235825d0d44891765b173333afeb48048a65b83cc3097ef66a168f13995 match manifest, 25k records/games, zero failures, no guiding texts. Dense ID mapping 1..25000 only for this verified fixture.
- cbvault-040-native-25000-inverted.json: inverted and adaptive plan conformance against all 23 full native reference sets.
- cbvault-040-final-walker-controlled.json and cbvault-040-final-walker-native-25000.json: repeat external membership gate after shared occurrence-walker change.

Build P3 example with cargo build --release --locked -p plybyte-index-lab --example advanced_screen --features persistent. Build cbvault CLI from immutable merged source with cargo build --release --locked -p cbvault-cli (this screen set CARGO_PROFILE_RELEASE_LTO=false and CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8). Obtain verified smoke native files per benchmarks/upstream/native-manifest.json. Run scripts/p3-fragment-crosscheck.py --cbvault /path/to/cbvault --plybyte target/release/examples/advanced_screen --audit /path/to/pinned/scripts/position-audit.py --native /path/to/verified/native --scratch /path/to/new/scratch --output /path/to/result.json --python-sample 250. Requires Python-chess (observed version 1.11.2); the pinned audit script hash is checked. For the controlled fixture, use the upstream script's fixture mode and pass its PGN and generated cases to advanced_screen --audit. Use verified source IDs, not result-list ranks. Do not publish private IDs or corpora. P3 has not independently replayed all 25k native games in Python; full native independent gate is P0's outstanding task.

The full native cases agree across 2CBH mapped 1/4 workers, 2CBH positioned 1, CBH mapped 1 and CBH positioned 4. All 23 exact memberships match the replay, reachability, adaptive and inverted plans. Timing is warm screening, separate runs; native CLI internal time vs PlyByte visitor on RAM-resident game bodies, no universally valid competitive ratio. Example native mapped1 medians: H mirror 157.589 ms, V mirror 160.722 ms, initial pawn 6.859 ms; P3 inverted 20.877, 19.231, 86.280 ms respectively (single native-inverted screen). The broad slowdown is real in these measurements and must be addressed. Independent prefix and controlled validation supplement but do not replace full independent native oracle. Metadata comparisons across actual record types and native fields remain unqualified.

## Integration contract and gates

P0 should promote reviewed logical types to the common core and bind one matcher/summary implementation to the authoritative native transaction. Use explicit adapters for stable source IDs, record kind, name fields, dates, scores, header move count, native capabilities, and GigaChess enum conversion (never assume colour discriminants). Version changed projections; regenerate source fingerprints after null numbering fix. Store summary atomically alongside changed start/tree and metadata/postings. Reuse unchanged summaries on annotation-only edits; deletion, rollback, reopen, compaction and generation changes must never expose stale candidate membership. No independent production index write or physical schema selection by P3.

Expose typed composable query, stable record identity and ordered visitor plus explicit snapshot, pagination/count/sort/aggregation options, cancellation, progress, completeness/errors and capability discovery. Define occurrence endpoint and opening aggregate semantics in common contract before accepting them. Preserve existing exact-query speed. P0 can reuse current typed visitor/summary with its native transaction, while CBVault adapter delegates to actual upstream query. Do not alter BlindBase GUI/MCP yet.

Open gates: full independent native memberships (P0), native metadata field/record-kind mapping including analysis and guiding text, combined advanced ending/metadata comparisons, stable advanced pages and aggregates, atomic edits/rollback/compaction, incremental bitmap experiment, broad-query improvement, cold/warm/tail/first-result/cancel/concurrency and paired 100k/1M/3.41M advanced performance. P0's change owns final release and schema decisions. No claim of complete production parity or final architecture selection.
