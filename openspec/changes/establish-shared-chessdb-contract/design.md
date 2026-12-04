# Native shared Rust foundation

## Owner clarification — 2026-12-04

This supersedes the earlier proposal for a common facade or mandatory adapter.
The application uses CBVault and PlyByte's native APIs directly. A small,
neutral dependency is analogous to GigaChess: it owns types and lightweight
traits, not a database object, query engine, or storage conversion layer.
Both libraries re-export shared types. Ordinary users need not depend on
the shared crate by name.

## Source baseline and exact reuse

CBVault v0.4.0 revision 09326bbcd8232ac766ff0d5530d38267db956930,
tree ca0b7d7e60680f13d68ad1a01a30d758b287f609; published packages
verified in benchmarks/cbvault-advanced/release-provenance.json.
Reviewed bridge/{mod,search,convert,sink}.rs, query/{mod,position,scan,
header,parse,text}.rs. Native GameDataQuery, PositionQuery, Man, Fragment,
MoveNumbering, Found, SearchOptions are mature public types. The native
QueryPlan resolves names and scans headers without decoding records;
GameRef borrows native payload through GameBuf. CTG Book stays native.
PlyByte core lib.rs, records.rs, pgn.rs, projection.rs and P3 advanced.rs,
advanced/records.rs provide owned logical games, hit paths, opening stats,
metadata predicates and query compilation. Native Pinned/UnifiedLab
already implement physical transactional access. Keep both scan paths.

## Dependency graph

```text
cbvault -> chessdb-core -> gigachess
plybyte -> chessdb-core -> gigachess
plybyte-native -> chessdb-core + official LMDB binding
chessdb-conformance / bench -> native libraries + shared types
plybyte-import-cbvault -> both native libraries (optional)
BlindBase -> native libraries directly
```

No dependency of core on either database, LMDB, CBH, parsers, runtime,
conformance or a third application-facing facade. Name provisional.
The proof-of-concept crate is unpublished and outside the default
production dependency graph. No changes to CBVault main or published API
until reviewed by maintainers and owner.

## Type ownership and compatibility

Phase 1: extract the exact CBVault Man, Fragment { men }, MoveNumbering,
PositionQuery (including its field names/defaults and unsupported sacrifice
flag), SearchOptions and generic Membership<Id>. Re-export at the existing
cbvault::query paths; native u32 IDs and Found alias retain source
compatibility. A native validation error mapping occurs only at the
boundary, not during scan. In PlyByte consume shared borrowed board lists,
compile its own masks, retain scalar options, never clone query vectors
merely to fit the compiler. Existing owned FragmentQuery remains an
experimental internal compatibility entry point until migration.
Do not change canonical positions, rules, replay or summary algorithms.

Phase 2: converge real metadata definitions, not just similarly named
types. CBVault GameDataQuery has native extra Filter, native Range and
text/ending semantics; PlyByte Criteria/Filter are not interchangeable yet.
Extract truly common fields and leaf types (record scope, names, text
match, date and ECO bounds, Elo modes/difference, results, endings, position).
Where possible preserve the full CBVault shape verbatim by making native
extras an optional generic extension or extracting equivalent Filter
variants. Review Rust default/type-inference and struct-literal compatibility
before using a generic type alias. A single concrete common query with no
native-only extras is the target of both native search methods. Native-only
extra filters belong to an additive native entry point; maintain the old
CBVault signature if necessary. Do not hide conversion/cloning behind Into.
Do not pretend two different generic instantiations are the same query type.
Exact-state query, arbitrary fragment and material/pawn extension remain
separately optimized. Only advertise equivalent supported predicates.

Results: retain u32 CBVault IDs and u64 PlyByte GameId as backend-native
identities; a generic result parameter avoids widening/copying all IDs.
Common occurrence path (local branch parent ply + sibling ordinal), ply,
next MoveWord and first/all semantics; exact_total counts records, occurrence
total distinct. Stable sort and cursor bound to source/query/snapshot.
CBVault native membership Found is not an occurrence stream; a native
occurrence implementation must be independently verified before parity is
claimed. Do not convert annotated CBVault records to owned PlyByte Game
for search or just to satisfy a trait. Shared owned Game/Header can be an
explicit interchange/export type, not a requirement for reading. Borrowed
native views and associated types preserve GameRef/GameBuf and LMDB
transaction lifetimes. Source record kinds/typed missing facts preserved;
native-only annotation data and guiding text support explicit. Native errors
remain native and retain details; share small semantic validation and status
types, optionally classification traits. No forced error boxing.

## Lightweight traits (illustrative)

Prefer inherent/native methods as normal usage. Traits describe existing
operations directly on native types. Use associated types and GATs where
appropriate; no required boxed trait objects, vtables, or mandatory
callback-only facade. Shared query definitions are the same nominal type,
not merely convertible lookalikes.

```rust
pub trait Search<Q: ?Sized> {
    type Id;
    type Error;
    fn search(&self, q: &Q, opts: SearchOptions<'_>)
        -> Result<Membership<Self::Id>, Self::Error>;
}
pub trait Readable {
    type Error;
    type Id: Copy;
    type Reader<'db>: ReadView<Id=Self::Id, Error=Self::Error>
    where Self: 'db;
    fn read(&self) -> Result<Self::Reader<'_>, Self::Error>;
    fn read_consistency(&self) -> ReadConsistency;
}
pub trait ReadView {
    type Id: Copy;
    type Error;
    type Header<'a> where Self: 'a;
    type Scratch: Default;
    type Game<'a> where Self: 'a;
    fn header(&self, id: Self::Id) -> Result<Self::Header<'_>, Self::Error>;
    fn game<'a>(&'a self, id: Self::Id, scratch: &'a mut Self::Scratch)
        -> Result<Self::Game<'a>, Self::Error>;
}
pub trait Writable: Readable {
    // Native write API / capabilities; writing need not imply transactions.
}
pub trait Transactional: Writable {
    type Transaction<'db> where Self: 'db;
    fn begin(&self) -> Result<Self::Transaction<'_>, Self::Error>;
}
```

These signatures illustrate lifetimes and associated types, not final ABI.
Do not force even these traits on CBVault if a smaller operation-specific
trait suffices. For future write-capable CBVault distinguish writable,
atomic commit, rollback, durability and read isolation; do not promise
native MVCC for externally changing multi-file ChessBase data. Native
PlyByte readers remain scoped to their transactions, not universally
Send+Sync. Shared Cancel/deadline/resource policy may support native
callback borrowing; cancellation/incomplete results explicit. Compaction,
sealing, native import/export and CTG remain backend extensions. Explicit
owned interchange is allowed when requested, not automatically.

## Semantics and optional index policy

Same exact logical result for supported queries, native or verified
fallback. Exact state includes variant, side, castling, legal EP; counters
are not part of identity. Fragments retain CBVault inclusive window,
FEN/relative numbering, null moves, required/or/excluded and jokers,
mirroring, branch-local persistence; unsupported sacrifice explicit.
RecordKind distinguishes playable games/analysis from guiding texts.
Metadata missing != zero/empty. Opening stats record occurrence/next move,
rating sum/count and results; CTG stored statistics separate. Stable
cursor/order/exact totals and resource cancellation are common behavior
where supported. Query plans and indexing remain entirely native.
Separate semantic capabilities from available acceleration manifest.
P0LAB05 already supports summary-free replay; optional exact and metadata
indexes are proposed, not completed. Normal APIs expose no summary codec,
pruning flag or replay profile. Optional developer explain/override separate.

## Small proof of concept and acceptance

research/shared-api-poc contains a source-derived neutral crate and
reproducible patch script that modifies only disposable copies of pinned
CBVault and PlyByte. Native CBVault scanner and replay unchanged;
re-export query, result and options directly; static generic Search
implementation calls existing native search. PlyByte matcher compiles
same borrowed nominal PositionQuery, no game conversion or wrapper.
Cross-library consumer verifies pointer identity and occurrence equality
against existing matcher on a variation fixture. It does not prove full
metadata query or native database adapter parity; native CBVault search
still accepts GameDataQuery containing the common PositionQuery.
See evidence and README for local synthetic benchmark, hosted registered
25k annotated gate and limitations. No claim of universal zero measured
overhead until controlled native benchmark passes.

Benchmark native direct original versus native direct extracted types
versus monomorphized trait call. Equivalent worker counts, result arrays,
replay counters, same corpus, compiler settings, alternating binary order.
Actual native time, not a microbenchmark of wrapper construction. Verify
existing CBVault tests and P3 existing matcher tests. Expand to complete
shared metadata and occurrence conformance and larger corpora after review.
Do not claim equivalence from counts alone.

## Transition

1. Review POC with P3 and CBVault maintainers; resolve common field and
   error compatibility; approve the neutral crate and first extraction.
2. Move actual existing type definitions and re-export from both libraries.
   Keep native search entry points and storage intact; no facade.
3. Converge full common query type, borrowed result/record interfaces and
   optional traits incrementally. No rewrite of native query engines.
4. Use shared nominal query objects in cross-library benchmarks and
   conformance, independently verify exact memberships/occurrences/metadata.
5. Finish existing native qualification and developer-preview packaging.
6. With owner approval only, integrate BlindBase against native libraries
   using generic operations where useful or a local application enum for
   runtime-selected backend. No forced shared application wrapper, no
   publication, permanent format freeze or BlindBase migration yet.

## Coordinated pre-1.0 evolution (owner decision)

Both libraries are maintained together; existing CBVault APIs are not
immutable. Prefer a technically superior common API over unnecessary
historical generics or translation layers. Evaluate unified u64 public
GameId with compact native u32 slots; no source identity conflation.
Separate independently useful nonbreaking changes, experimental shared
types/primitives, and breaking convergence. Dedicated draft branches,
regular controlled synchronization, reproducible revision-pinned
benchmarks and an evolving compatibility matrix. No public adoption
until practical PlyByte maturity (roughly 0.3.x, not automatic),
complete independent conformance, no material regressions, migration
guide and explicit owner approval. See docs/shared-api-convergence-roadmap.md
for the API inventory, contributor evidence, readiness gates, branch
maintenance and release strategy. No public contributor communications
beyond requested draft review artifacts.
