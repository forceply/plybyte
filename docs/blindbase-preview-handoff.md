# Native PlyByte 0.1.x evaluation handoff

Experimental integration only. No BlindBase production change,
database conversion, release or public API freeze. P3 and P6 retain
their research assignments. No experimental driver or checksum patch adopted.

## Dependency

Pin the verified source from native-preview-candidate.json, not a moving
branch. At this checkpoint the previously six-platform verified native
revision is 29d715a89b8fd23433320451df008453eb77f5f0.

    [dependencies]
    plybyte = { git = "https://github.com/itshak/plybyte.git", rev = "29d715a89b8fd23433320451df008453eb77f5f0", features = ["cbvault"] }

Commit the consumer lockfile. Use Rust 1.97.1, C compiler and libclang.
Official LMDB 1.0.3, GigaChess 0.3.1 and optional CBVault 0.4.0.
Do not independently link a second LMDB into the Rust executable.
Private application integration runs on aiserver only; no private
source or private database in public CI.

## Native API mapping

- NativeDatabase::create/open/open_read_only/close; NativeOptions
  sets a 16 GiB default address-space map and 120 s max read age.
- ReadSnapshot::header/game/record returns owned logical values.
  visit streams typed playable records. Internal search uses borrowed
  LMDB values/moves2 replay; no public borrowed mapped record or
  variation lifetime contract yet. Do not expose mapped bytes across
  UI events or invent an unsafe borrowed view.
- GameId(u64), EntityId(u64), source-local SnapshotId with generation.
  Keep source identity alongside IDs. IDs survive edits and dictionary
  maintenance; imports assign new local IDs. A compacted copy
  represents the same generation, not another independent source.
- Query/Filter/Sort/PageRequest for ordinary search. exact_total
  is optional; next cursor opaque and snapshot/query bound. On
  StaleCursor refresh rather than guessing offset. Advanced pages
  are ID ordered; do not offer unsupported advanced sort.
- Cancel is cloneable, supports deadlines and cooperative cancellation.
  Perform operations on workers. ReadSnapshot borrows the transaction
  only for the read closure. No transaction stored across UI events.
- ReadSnapshot::aggregate returns next-move OpeningStats. Same
  Query semantics as exact search; FirstPerGame vs All and Mainline
  vs AllVariations matter. Independent opening cache accelerates
  selected unfiltered keys; arbitrary filters fall back.
- advanced::FragmentQuery + advanced::Criteria, Filter, Occurrences;
  ReadSnapshot::fragment streams membership and Hit occurrences,
  fragment_page returns counted pages. Pattern supports material/pawn
  predicates with separate traversal. Keep exact, fragment and
  temporal semantics distinct.
- NativeDatabase::commit(expected, mutations, cancel) is one durable
  transaction. Mutation::InsertRecord, ReplaceRecord, Delete.
  Returned generation and new IDs are authoritative. Conflict means
  refresh/reconcile; Busy is retryable admission refusal. Match
  non-exhaustively and distinguish Invalid, Corrupt, Unsupported,
  ReadOnly, Cancelled, NotFound, StaleCursor and Io.
- import_pgn, import_records, native_import::import_chessbase return
  ImportReport committed count and snapshot. ImportFailure retains
  committed prefix plus error. import_batches producer callback
  can report consumed records; distinguish consumed from durable.
  No dedicated public asynchronous progress channel yet.
- IndexOptions flags metadata/exact_positions/advanced_search are
  independent. COMPACT, PERSONAL, REFERENCE are presets, not formats.
  configure_opening_cache separately controls selected positions.
  Maintenance may reject writes. Staged prepare_indexed_copy
  verifies a new file; application owns publication and generation
  comparison. Never replace a mapped database. Reclaim dictionary
  explicitly; editing one game association is not global rename.
- LMDB snapshot isolation; admission gate is per handle/process,
  not a distributed coordinator. Use one shared handle per path and
  an application write coordinator; keep reads scoped, respect
  map/reader limits. Stale writers must not overwrite later edits.

## Minimal application evaluation

Use a disposable PGN/native database. Build an adapter in a dedicated
experimental BlindBase worktree, keeping BBDB/BBRB/CBVault available.
Exercise create/open, import, counted header page, annotation retrieval,
opening explorer, fragment occurrence navigation and insert/replace/delete.
Test focus restoration and cancellation during real search; do not hold
a read snapshot across UI interaction. Verify canonical JSONL roundtrip,
compacted backup, partial import failure and stale cursor/writer conflict.
Compare profiles with identical results. Record UX failures and timing
before proposing API changes. Do not migrate production data.

See native-developer-preview.md, contract-v1.md, cbvault-040-position-parity.md
and crates/plybyte/tests/native_preview.rs. Natural convergence remains
experimental (PlyByte PR #5, CBVault PR #14). PR #15 is independent.
