# Independent developer preview milestones

Production branch integration/p0-lmdb-qualification, no experimental
shared-core Git dependency. Reuse P0LAB05 native columns and exact
adaptive postings, sparse+early+terminal summary and GigaChess 0.3.1.
Official LMDB 1.0.3 pinned, 4KiB; sustainable dependency integration
remains release gate. One authoritative transaction. No additional engine.

M0 qualify compact records and close measured regressions: compact
footprint at 25k/100k/1M, root exact pages, short-window auto selection,
typed import, dictionary reclamation, durability. This commit removes
temporary header vector and dictionary key allocations and changes only
the short-window heuristic; remeasure, do not claim a win before CI.

M1 promote native code into a default native crate without rewriting
completed components. Extract only required exact posting/summary,
metadata, codec and runtime modules; gate dependency tree so SQLite,
redb, Tantivy, sealed lab and benchmark code are not pulled by default.
Retain experimental qualification code as comparison harness. Move
native API ownership in coherent increments: open/create/read first,
transactional insert/edit/delete/import/export, queries/aggregation and
compaction/seal. Preserve scoped transactions and no escaped mapped bytes.

M2 exercise actual downstream workflows with native Rust and installed
Python/JS artifacts, no production database migration: create a working
collection, bulk import, page and aggregate, edit while searching,
cancel, reopen and compact; native bindings should call the same API.
Repeat physical interchange six platforms with selected schema and
runtime. Test resource limits, writer fairness, long readers and map
resizing. Verify packaging/licenses/symbol coexistence/external Cargo
consumption. Explicitly report unsupported features.

M3 internal developer-preview acceptance: stable enough daily API,
actual performance/correctness, documented experimental format and
version constraints, migration guide and distribution plan. Owner approval
before publish or permanent physical format freeze. Experimental CBVault
convergence PRs remain separate and do not block M0-M3. Later readiness
around mature 0.3.x is separate, not a release condition for initial preview.
