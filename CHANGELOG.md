# Changelog

## 0.3.0 — planned native developer preview

- Planned published ChessDB 0.3 query, identity and evidence contracts.
- Planned GigaChess 0.4.2 and optional CBVault 0.6.0 import; final registry-only qualification required.
- Official LMDB 1.0.3 with pre-generated native bindings and direct Cargo
  workspace packaging; no default libclang requirement.
- Transactional editing, reference search, annotation and variation
  queries, opening statistics, and snapshot-bound pagination.
- Native CLI constructs canonical queries directly. PGN move indicators
  are validated against the branch-local board.
- Removed obsolete shared query adapters. Research controls require
  explicit opt-in and are not a compatibility API.
- Repository transferred to ForcePly.

The API and on-disk format remain experimental. Python and npm publication
are deferred.
