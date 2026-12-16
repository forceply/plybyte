# Changelog

## 0.3.0 — native developer preview

- Canonical ChessDB 0.5.0 query, identity and evidence contracts.
- GigaChess 0.6.0 and optional CBVault 0.7.0 import.
- Shared annotation PGN suffixes use ChessDB's published NAG helper, with
  canonical annotation-query conformance coverage.
- Official LMDB 1.0.3 with pre-generated native bindings and direct Cargo
  workspace packaging; no default libclang requirement.
- Transactional editing, reference search, annotation and variation
  queries, opening statistics, and snapshot-bound pagination.
- Prepared opening explorer sessions with generation-based invalidation.
- Six library archives and separately qualified native CLI distributions.
- Native CLI constructs canonical queries directly. PGN move indicators
  are validated against the branch-local board.
- Removed obsolete shared query adapters. Research controls require
  explicit opt-in and are not a compatibility API.
- Repository transferred to ForcePly.

The API and on-disk format remain experimental. Python and npm publication
are deferred.
