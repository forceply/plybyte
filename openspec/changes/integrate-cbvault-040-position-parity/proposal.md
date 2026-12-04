# Mandatory CBVault 0.4.0 advanced position parity

## Why
The provisionally selected unified LMDB architecture must exceed the canonical
position search functionality in CBVault 0.4.0. Exact-position indexing alone
does not provide fragment, window, persistence and record-kind parity.

## Scope and ownership
P0 owns shared contracts, source identity, native LMDB transaction integration,
independent oracle, comparative benchmarks, qualification and public API
acceptance. P3 owns the advanced matcher, reachability and pruning algorithms.
Do not duplicate P3's implementation. Pin CBVault source exactly; independently
verify released package/tag before claiming release parity. Preserve the
existing exact query semantics and previously archived historical results.
No alternate production storage engine or format freeze.

## Dependencies
GigaChess 0.3.1 coordinated upgrade and regression gate; shared annotated
canonical import with typed record kind; P3 reviewed compiled predicate,
summary and visit interface; unified native mutation qualification and
read-only lifecycle. See docs/cbvault-040-position-parity.md and
benchmarks/cbvault-advanced for the evidence registry.
