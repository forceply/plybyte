## Why

The native engine, publication rehearsal and comparative recovery exist, and the three-profile architecture is approved. Before the first public 0.3.0 release, PlyByte must establish a clean, unambiguous public format and API without unpublished experimental baggage, aligned with the current ForcePly foundation (`ChessDB 0.5.0`, `GigaChess 0.6.0`, optional `CBVault 0.9.1`).

## What Changes

- Finalize the clean-slate public 0.3.0 format identity (`PBYTE030`, `FORMAT_REVISION = 1`, `INDEX_VERSION = 1`, `.pbyte` extension everywhere) and remove backward compatibility with unpublished experimental schemas (`P0LAB05`–`P0LAB09`), legacy option aliases (`Personal`/`Reference`/`Adaptive`/`ExtendedAdaptive`), and obsolete Cargo feature aliases.
- Expose three canonical public storage profiles over one authoritative `.pbyte` LMDB 1.0.3 database environment: `StorageProfile::Compact`, `StorageProfile::Balanced` (default — V7 routed cold fingerprints, learned exact hot rows, packed metadata indexes, and prepared opening acceleration), and `StorageProfile::Extended` (`Balanced` plus transactionally maintained compact-span complete-occurrence acceleration at `density32`, `span 16,384`, with exact fallback on uncovered positions). Keep legacy `Full` strictly as an isolated non-default `research` comparison control.
- Namespace PlyByte's bundled LMDB 1.0.3 native symbols with the `pg_` prefix (`links = "pg_mdb"`, `pg_mdb_namespace.h`, `#[link_name = "pg_mdb_*"]`) so PlyByte coexists safely alongside independent LMDB implementations in the same binary, while keeping upstream LMDB 1.0.3 C sources byte-identical and preserving the `(1, 0, 3)` runtime version guard.
- Lock down the public Rust API of `plybyte-native` and `plybyte` so `unified_api`, `runtime_guard`, `sequence_support`, `database`, `UnifiedLab`, `SummaryMode`, `IndexOptions`, and internal PBX2 helpers are private or strictly isolated behind `#[cfg(feature = "research")]` (`#[doc(hidden)]`).
- Pin published registry dependencies (`gigachess = 0.6.0`, `chessdb` / `chessdb-exec` / `chessdb-conformance = 0.5.0`, optional `cbvault = 0.9.1`; `scidvault = 0.3.0` in comparators) with zero Git or patch overrides in the workspace lockfile. Replace the own PGN implementation with registry-pinned PgnVault 0.3.2 core and driver after that version is published, preserving all logical game content and bounded input. No fallback or duplicated lexer/writer. Raise the workspace MSRV to 1.89 for the shared native PGN driver.
- Re-qualify the exact clean-slate 0.3.0 candidate across six platforms, external unpacked archive consumers, 100K/1M transactional durability, targeted paired 1M profile matrix, current published driver and official SCID comparisons, and registry-only non-publishing release rehearsal.

## Capabilities

### New Capabilities
- plybyte-portfolio-release: clean-slate `.pbyte` format identity, `Compact`/`Balanced`/`Extended` storage profiles, registry-only ecosystem integration, native Rust/CLI release qualification, and bounded claims.

### Modified Capabilities
- None; changes to logical ChessDB/GigaChess contracts require separate explicit review.

## Impact

Initial pre-1.0 native Rust library (six crates) and six native CLI binaries; 0.3.x patch-compatible format/API baseline without a permanent physical-format freeze before 1.0, no backward compatibility with unpublished experimental files, no Python/npm publication, no BlindBase migration, and no merge, tag, or publication without separate owner authorization.
