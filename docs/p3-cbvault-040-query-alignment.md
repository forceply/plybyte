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

## Follow-up: exact shared prefix proofs for broad searches

The previous broad-query slowdown was chiefly repeated game-body materialization for identical starts/short opening prefixes. A new storage-neutral `MainlinePrefix` and optional bounded `PrefixCatalog` (0..=8 plies) group a canonical complete Board96 start and exact moves2 prefix. The start is evaluated once per distinct Board96. A shared prefix is then evaluated once, using the same compiled predicate/window/streak implementation. A proof has three states:

- Match: an eligible board completes the persistence run. This proves membership for either mainline or all-variation scope.
- NoMatch: the start is beyond the last eligible label, or a complete mainline or exhausted move window establishes no mainline match. For all-variation scope, a failed nonempty mainline never proves absence; an empty complete game has no variation.
- Unresolved: fall back to the full canonical matcher. Capped-out start/prefix groups remain in the complete universe and are unresolved, not discarded.

Full Board96 keys deliberately preserve FEN numbering and variant/turn/castling/EP information. No fingerprint equality shortcut. The source is snapshot-bound; the disk visitor rejects stale or incomplete universe coverage. The source can override `Source::fragment_prefix` with a bounded native prefix read; default loads the full body during catalog construction only. Prefix membership proofs do not stand in for all-occurrence queries or ending predicates. The scoped path checks record eligibility, metadata, and required final-board evaluation before accepting; if the fragment is already proved, it does not repeat fragment replay. Existing exact-position and reachability codecs unchanged.

25,000 annotated public games, same corpus SHA256 6a29253d82a9e20da8ecbc92f7fb33a3b92cbf79192643e606f294be74840dff. Redb warm in-memory source, GigaChess 0.3.1, five samples per plan. All ordered IDs agree with canonical replay. Raw report `benchmarks/p3/advanced-prefix-redb-25000.json`.

| Case | Matches | Replay ms | Inverted ms | Four-ply prefix ms | Body reads |
|---|---:|---:|---:|---:|---:|
| initial | 25000 | 101.078 | 96.085 | 0.609 | 0 |
| opening-last1 | 0 | 114.675 | 53.982 | 6.005 | 0 |
| opening-last2 | 2965 | 123.002 | 60.151 | 7.283 | 0 |
| exclude-only, Length=2 | 24875 | 105.964 | 99.029 | 5.474 | 0 |
| rare-bishop | 546 | 609.851 | 11.397 | 14.298 | 589 |
| strict-castle | 11174 | 256.177 | 175.541 | 191.161 | 17395 |
| bishop-draw | 13 | 31.710 | 0.400 | 3.060 | 18 |

One start group. Zero-ply catalog two prefix groups; 25,038-byte estimated encoded payload, 9.997 ms build. Four-ply catalog 3,460 groups; 197,842 bytes (7.91 B/game) estimated encoded payload, 21.358 ms build. The estimates exclude Rust allocation/map overhead and are not a persisted file size or RSS measurement. Existing redb file 67,907,584 B; no persisted catalog changes. Peak whole process RSS 339,080 KiB. Optional inverted projection included separately, 3,824,104-byte serialized payload and 246.158 ms construction.

The expensive four-ply evaluation hurts selective and long-window cases; do not make it universal. Prefer start-only proof for broad start hits and a short-prefix catalog for bounded early-window or cheap early persistence workloads, otherwise use metadata/reachability/inverted candidates. Auto currently does not select this experimental projection; integration should measure a cost model and avoid doing any prefix evaluation for empty numeric selections. Catalog cap is a group cap, not a hard heap-byte cap; whole universe membership still scales with games. Incremental upkeep and cross-snapshot proof updates not implemented.

Tests cover all five depths (0,1,2,4,8), 178 fragment/window/numbering/scope combinations over rich controlled games (custom Black-to-move FEN, Chess960, promotion, EP, null, nested variations, empty game), capped catalog, duplicate IDs, invalid limits, cancellation, wrong snapshot, incomplete universe, scoped record eligibility and final ending. Existing correctness test suite remains applicable. P0 can consume `MainlinePrefix::new/classify` and `PrefixCatalog::observe/resolve` using the existing native start/move columns or a lightweight native prefix adapter; no dependency on the experimental redb disk layout. Do not store a full game clone per prefix. Need actual native build/update cost and paired 25k/100k/1M/3.41M measurements before choosing a permanent layout. P0's independently verified full native smoke oracle is now available; this report is a separate same-input replay screen, not a new independently replayed native corpus gate.

## Follow-up: compact summary ablation

Implemented experimental lossless codecs in `advanced/compact.rs`, with unchanged canonical matcher and existing 217-byte persistent format. The compact subset codec stores 96 bytes of ever masks, one bit for every set ever-mask bit (indicating whether it is always present), and the existing 25 material/turn bytes. It reconstructs the full summary exactly. Sparse-lane encoding stores a 12-bit nonzero lower-mask map, the nonzero u64 lower masks, and the same material/turn fields. Both have explicit versions and checked length/subset/padding; neither changes the authoritative native schema. The fast fragment-only methods require complete prior validation in the same pinned snapshot. They skip irrelevant material checks and, for the bit-packed codec, lower-mask reconstruction if there is no Exclude or upper masks already reject. Do not call the verified fast path on unvalidated records.

EarlySummary is an optional 98-byte conservative projection of the first ten relative move labels, retaining the original FEN start label. It includes all variations and branch roots, whose duplicate appearances do not change the union. Relative labels are derived from absolute ply and initial turn, consistent with null moves and Black-to-move starts. Only queries whose last label is within coverage can be rejected by the early mask; other windows fall back to full summary. It never proves membership, co-occurrence or persistence. Mainline-only searches can be overinclusive but not falsely rejected. This is a single early union, not a general temporal index. Terminal-board flags and block/window variants remain separate future ablations.

### Measurements

Verified public annotated 25k PGN, GigaChess 0.3.1, seven isolated physical bundled-heed LMDB tables, same 12 fragment queries, three warm repetitions per layout. All complete ordered memberships agree with canonical replay. On the optimized run, every table record is checked against its input encoding or decoded full original summary in the same read transaction before timing. Raw evidence `benchmarks/p3/summary-ablation-lmdb-25000.json` (initial five layouts) and `benchmarks/p3/summary-ablation-optimized-lmdb-25000.json` (seven layouts).

| Layout | Average payload B/game | Isolated LMDB file bytes | Notes |
|---|---:|---:|---|
| Ever only | 96.00 | 3043328 | No lower masks/material/turn |
| Both planes | 192.00 | 5730304 | No material/turn |
| Full | 217.00 | 6443008 | Existing lossless baseline |
| Bit-packed compact | 133.01 | 4083712 | All fields; 125–159 bytes |
| Bit-packed compact fast | 133.01 | 4083712 | Same data, prior validation |
| Sparse lower fast | 144.68 | 4403200 | All fields; 123–219 bytes |
| Compact + early union | 231.01 | 6873088 | Extra 98 bytes |

Logical savings vs full: bit-packed 38.7%, sparse 33.3%; isolated physical files 36.6% and 31.7% smaller. At one million games these are approximately 84 MB and 72 MB logical payload savings, **not measured native file-size savings**. A full native transaction's page packing, headers, allocation and mutation costs can differ.

| Case | Ever candidates | Full/compact/sparse candidates | Compact + early candidates |
|---|---:|---:|---:|
| rare-early | 589 | 589 | 41 |
| strict-castle | 17395 | 17395 | 11535 |
| or-exclude-persist | 7222 | 7219 | 5106 |
| exclude-stable-pawns | 25000 | 10296 | 10296 |
| colour-joker-or | 9745 | 9745 | 270 |

Actual matches respectively 33, 11174, 4175, 8888 and 270. Lower masks matter: stable-pawn exclusion eliminates 58.8% of all game bodies, so don't make ever-only the universal representation. Early projection eliminates 93.0% of rare-early candidates and 97.2% of colour-joker-or candidates relative to full. For the latter case the median scan plus replay fell from 4.461+74.917 ms to 2.510+2.745 ms. On rare-early the corresponding times are 3.793+4.007 ms vs 1.726+0.216 ms. These are separate stage medians, not a median end-to-end native latency.

For rare-bishop, scan alone (ms): full 3.855, original compact 10.270, compact fast 1.167, sparse fast 1.949. For stable-pawn exclusion: full 4.123, original compact 10.580, compact fast 8.733, sparse fast 1.845. Sparse is the best current all-round candidate; packed is smallest and particularly attractive for positive fragments, but exclusion decoding costs more. Keep both experimental, use the same verification discipline when comparing native paths, and do not select solely on scan speed. A fixed validated 192/217-byte record could also skip unnecessary material validation; current Full arm deliberately measures existing decode and validation, not a lower bound on achievable fixed-width scan speed.

Material/pawn extension checks preserve full and compact candidate equivalence: queenless 10878/25000, eight white pawns 25000/25000, exact e4 white pawn structure 20413/25000, no white rook 6771/25000. These are conservative candidate counts, not final match counts. The existing pattern conformance tests independently cover exact material/pawn replay; this ablation does not implement new native material/pawn API or full terminal/window query parity.

### Reproduction and integration

```sh
cargo build -p plybyte-index-lab --example summary_screen --features persistent --release --locked
zstd -dc /path/to/realistic-25000.pgn.zst | target/release/examples/summary_screen /path/to/owned/scratch
```

The benchmark builds and disposes one small LMDB table at a time. The timed scans use a pinned read transaction, borrowed in-memory game replay, no game-body I/O. Peak process RSS 299372 KiB includes corpus, all generated summaries and oracle. The summary construction pass with early union takes 1.189 s. No paired native comparison or isolated per-codec heap measurement, no native durable update/compaction/portability qualification. Both compact codec roundtrips, malformed lengths/flags, conservative early windows and exact replay on rich fixtures pass; strict isolated Clippy passed. Prior prefix commit d717765 cross-platform and Tantivy CI passed. P0 should evaluate actual native marginal bytes and update costs, early-window benefit vs prefix proofs, and pin a format only after comparative official-LMDB evidence. No storage-engine selection reopened.
