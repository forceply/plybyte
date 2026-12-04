# Design

## Pinned input and reuse

CBVault v0.4.0 revision 09326bbcd8232ac766ff0d5530d38267db956930,
tree ca0b7d7e60680f13d68ad1a01a30d758b287f609; published packages independently
verified in benchmarks/cbvault-advanced/release-provenance.json. Source review:
bridge/mod.rs (Database, ReadMode, header_ref, metadata, game_with,
game_pgn_with_options), bridge/search.rs (Filter, exact PositionQuery,
metadata_page, position key traversal, cancellation), bridge/convert.rs
(GameSink, ordered range conversion), query/mod.rs and query/scan.rs
(GameDataQuery, position fragment, SearchOptions, QueryPlan, QueryPagePlan,
Found), query/position.rs (mirroring, windows, branch persistence).
CTG Book remains a separate extension; it is not a game database.

PlyByte: crates/plybyte-core/src/{lib,records,pgn,projection}.rs already owns
GameId, Header, Game, annotation tree, Start, MoveWord, Filter, Query, Hit,
Page, OpeningStats, Cancel, ResourcePolicy, Error, Database/Snapshot/
Transaction/Backend. P3 advanced::{FragmentQuery, Man, Fragment,
MoveNumbering, records::Criteria} are the existing semantics to extract.
Native Pinned and UnifiedLab implement transactional storage, not yet the
public facade. Do not duplicate these types or reimplement matcher.

## Dependency direction

GigaChess 0.3.1 -> shared chessdb-core -> CBVault and PlyByte independently.
In dependency notation (consumer -> dependency):
```
cbvault -> chessdb-core -> gigachess
plybyte -> chessdb-core -> gigachess
plybyte-native -> chessdb-core + maintained heed3 + official LMDB
chessdb-conformance -> chessdb-core
chessdb-bench -> chessdb-core + adapter crates
plybyte-import-cbvault -> cbvault + plybyte (optional edge)
BlindBase -> chessdb-core + whichever backend adapters it selects
```
No core dependency on either database, LMDB, CBH, conformance or bindings.
An initial compatibility module can live in plybyte-core; only after both
maintainers approve extract the identical types into the neutral crate and
re-export via plybyte-core. CBVault 0.4.0 remains untouched; use an external
adapter or future additive feature. Never make CBVault depend on PlyByte.
Version the logical contract separately from native files and wire formats.

## Proposed interface (illustrative, not a finalized ABI)

```rust
pub trait ReadableDatabase: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn with_snapshot(
        &self, policy: &ResourcePolicy,
        visit: &mut dyn FnMut(&dyn ReadSnapshot) -> Result<()>,
    ) -> Result<()>;
    fn writable(&self) -> Option<&dyn WritableDatabase> { None }
}
pub trait ReadSnapshot {
    fn identity(&self) -> SnapshotId;
    fn consistency(&self) -> ReadConsistency;
    fn header(&self, id: GameId) -> Result<RecordHeader>;
    fn game(&self, id: GameId, cancel: &Cancel) -> Result<PlayableRecord>;
    fn page(&self, query: &ChessQuery, page: &PageRequest,
            cancel: &Cancel) -> Result<ChessPage>;
    fn visit(&self, query: &ChessQuery, cancel: &Cancel,
             visitor: &mut dyn FnMut(SearchRow) -> Result<()>) -> Result<()>;
    fn aggregate(&self, query: &ChessQuery, cancel: &Cancel)
        -> Result<OpeningAggregates>;
    fn export(&self, format: ExchangeFormat, out: &mut dyn std::io::Write,
              cancel: &Cancel) -> Result<ExportReport>;
}
pub trait WritableDatabase: ReadableDatabase {
    fn begin_write(&self, expected: SnapshotId,
                   policy: &ResourcePolicy) -> Result<Box<dyn WriteTransaction + '_>>;
}
pub trait WriteTransaction {
    fn insert(&mut self, game: PlayableRecord) -> Result<GameId>;
    fn replace(&mut self, game: PlayableRecord) -> Result<()>;
    fn delete(&mut self, id: GameId) -> Result<()>;
    fn commit(self: Box<Self>, cancel: &Cancel) -> Result<CommitReport>;
    fn rollback(self: Box<Self>) -> Result<()>;
}
```

Scoped snapshots need not be Send/Sync and cannot leak native pointers;
parallel execution is backend-owned. Callback returns owned results or a
bounded visitor; existing Box<dyn Snapshot> API kept as adapter only where
safe. A read handle's capabilities are explicit: stable pinned transaction,
verified immutable generation, or checked external source; CBVault must not
claim LMDB MVCC, atomic writes or durable commit. For a changing multi-file
source, require caller-supplied immutable copy/external coordination for
strong snapshot semantics, otherwise label best-effort/checked source and
reject stale cursors. Size/mtime alone is not proof of immutability.
Writable capability is exposed only if the returned extension is usable.
Transaction dropped without commit rolls back; bulk import is a helper
over bounded transaction batches with explicit partial-progress report,
not one unbounded transaction. Publication and compaction are optional
extensions, not required for CBVault. Open via a backend factory with
read mode and resource policy; read-only creation is unsupported.

## Logical query model

Reuse Header, Game, Line, Node, Annotation, Start, Hit, RecordAttributes
and RecordKind. Introduce RecordHeader { header, attributes } or projection
to avoid fetching annotations for header searches. Scope defaults Games,
Analysis and GamesAndAnalysis explicit; guiding texts are non-playable,
separate operation/capability. Non-PGN native annotation types are
reported as unsupported/lossy where not mapped, never silently certified.
Missing values distinct from zero/empty; preserve source-local IDs and
source record provenance. Internal dictionary IDs not public.
ChessQuery = existing Filter + extracted Criteria + PositionPredicate
(None / Exact / Fragment / MaterialPawn), scope, occurrences, sort.
Record eligibility and metadata combine conjunctively; retain native
extra filter composition only if mapped exactly. Exact identity is
variant, turn, pieces, castling rights, legal EP, not counters. Fragment
supports required, alternative and excluded pieces, colour-specific
jokers, horizontal/vertical semantics, inclusive move windows, FEN and
relative labels, null moves and branch-local persistence. Material/pawn
patterns are an extension; temporal combinations must be specified and
verified before advertised. Opening statistics for game occurrences,
not CTG stored stats: count, results, known rating sum/count, next move
including terminal None, first/all and scope explicit. No false hits
from fingerprint or summary; all fallback results exact.

Page ordering stable with ID tie-break; cursor binds source generation,
query and sort, rejects stale or different query; exact_total counts
matching records, occurrence total separate and optional. Request
full occurrences only if needed; bounded pages and streaming independent
of count. In CBVault use native membership query where equivalent,
otherwise native record iteration and canonical matcher for exact
occurrence fallback. Native membership alone does not imply occurrence
identity; verify against canonical oracle. Do not pretend native
CBVault search returns occurrence streams or arbitrary material patterns.
Reuse existing header and typed metadata conversion, PGN reader,
GigaChess and shared matcher; do not implement a second rules engine.
Resource policies include memory/worker budget, deadline and cancellation;
unsupported hard limit guarantees reported. Distinguish corruption,
unsupported predicate, invalid input, cancellation, busy/resource limit,
stale/conflict, I/O and read-only. Cancellation must not return a successful
complete count. Explicit partial report only through a streaming mode.

## Optional index and planner contract

Separate semantic capability (native, exact fallback, unsupported) from
acceleration manifest (available, building, absent, invalid). P0LAB05
already supports summary-off with identical direct replay; exact postings
and secondary indexes currently mandatory. Future optional profiles:
authoritative-only; metadata; exact positions; cached aggregates;
advanced summaries. Each optional table has a committed generation
and coverage state. Missing or stale accelerators cause exact replay,
not empty results. Index build/drop atomic on maintenance generation;
ordinary writes maintain present indexes in the same native transaction.
No user-selected replay/codec in normal queries. Optional developer
explain and explicit experimental overrides in separate diagnostics
namespace, not query semantics. Index-only aggregate only when exact
cache coverage matches requested predicate, scope and occurrence mode.
Do not promise all profiles implemented yet. Compare authoritative
bytes, index bytes and structural overhead independently; same
corpus, same semantic result, same worker/resource policy.

## Benchmark and migration

Shared conformance runner accepts ReadableDatabase, canonical corpus ID
and query registry, verifies logical records plus ordered memberships,
hit paths/plies/next moves, exact totals, pages, statistics and errors.
Run CBVault-native membership and shared occurrence fallback separately;
independent python-chess oracle and deliberate controls retained.
Benchmark real automatic route, forced eligible routes separately,
warm/cold semantics, full/count/page, indexed/unindexed, import and
footprint. No minimum-of-experiments presented as automatic timing.
Use verified public 25k/100k/1M/3.41M tiers when feasible.

1. Review with P3 and CBVault maintainers; settle semantic gaps and crate
   naming. Keep current compatibility while this is a proposal.
2. Extract/re-export existing types in one neutral logical crate,
   including advanced metadata/fragment predicates; move proven matcher
   into a shared pure query module only if both adapters need it.
3. Implement scoped adapters over existing native Pinned and CBVault
   Database. Test consistency, cancellation, read-only and typed records.
4. Move native production code out of research into a feature-minimal
   workspace; replace experimental dependency edges and share CLI/Py/JS
   adapters. Add optional index manifest/fallback incrementally.
5. Run shared conformance and equivalent performance/footprint gates.
6. After owner approval only: publish developer-preview packages,
   adapt BlindBase DAL with one trait object and capabilities for editing.
   No automatic migration, no permanent format identifiers.
