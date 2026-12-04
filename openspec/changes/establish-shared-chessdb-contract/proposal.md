# Establish a shared chess database contract

## Why
CBVault 0.4.0 and PlyByte already have complementary mature read implementations.
BlindBase should not maintain two incompatible query/result models. The
current PlyByte logical core is a good starting point, but its Database trait
combines read, write and seal and its Snapshot requires Send+Sync, unlike a
thread-scoped native LMDB read transaction. Extract only shared logical
contracts; retain independently optimized native storage.

## What changes
- Propose chessdb-core as the neutral home of existing logical record types,
  position and metadata predicates, result/page semantics and cancellation.
- Separate readable snapshots from optional writable transactions and
  generation publication. Make read-consistency guarantees explicit.
- Map CBVault 0.4.0's native header, annotated record, exact and advanced
  query APIs through compatibility adapters; reuse P0's importer and P3's
  matcher and semantics rather than introduce another chess engine.
- Define optional index capabilities separately from semantic support.
- Add shared conformance and paired benchmark contracts.
- Preserve existing API and package identities until owner approval;
  no publishing or BlindBase migration in this change.

## Impact
PlyByte core/facade, CBVault future additive adapter, common conformance,
developer-preview CLI and language bindings. No physical format freeze.
The shared crate name is provisional pending registry/name and owner review.
