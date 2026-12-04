# Establish a shared native chess database foundation

## Why
CBVault 0.4.0 and PlyByte should converge naturally on shared logical types
in the same way both use GigaChess. A mandatory wrapper or translation layer
would harm native performance and compatibility.

## What changes
- Extract naturally common query definitions, result types and lightweight
  Rust traits into a small independent crate (provisional chessdb-core).
- Both native libraries use and re-export the same nominal Rust types
  directly. Preserve CBVault existing field names, native functions,
  borrowed views and errors wherever practical.
- Keep physical records, indexing, native query plans and optimizations
  independent. No automatic record conversion or mandatory boxed database.
- Distinguish readable, writable and transactional capabilities; optional
  indexes affect acceleration, not query support.
- Prove the initial extraction in disposable copies and benchmark real
  native before/after search and static dispatch.
- Reuse common queries for conformance and comparative benchmarks.

## Impact
Additive convergence, not a third database library. No new storage-engine
research, published packages, format freeze or BlindBase migration.
