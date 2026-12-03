# P3 research notes and integration handoff

Public architectural references only; original implementation uses GigaChess and P0's public schema. No private source or dataset was copied.

- Lichess Opening Explorer: https://github.com/lichess-org/lila-openingexplorer/blob/main/README.md (AGPL-3.0). Public architecture describes separate hot aggregates and cold candidate replay, generation rollovers and offline sorted-table builds. Useful hypotheses, not code or directly comparable latency.
- En Croissant: https://github.com/franciscoBSalgueiro/en-croissant (GPL-3.0) and https://encroissant.org/docs/reference/database-format. Documented exact/partial search, SQLite and legal-move ordinal encoding. PlyByte retains moves2, not the ordinal encoding. ECSI/AIX current implementation and file-level benchmarks not yet independently verified.
- Scid: https://sourceforge.net/p/scid/wiki/HowToSearchBoard/ and https://scidvspc.sourceforge.net/doc/Searches.htm. Board search documents weaker castling/EP equivalence than P0; material/variation modes useful as workload ideas, not identical correctness baselines.
- OCGDB: https://github.com/nguyenpham/ocgdb. SQL and bitboard query ideas; exact semantic parity and licensing need separate qualification.
- CBVault public position feed and replay interfaces: https://github.com/itshak/cbvault. Candidate integration should stream games/position observations from a pinned revision and verify every candidate with contract-equivalent replay; no proprietary data in CI.
- Roaring: https://github.com/RoaringBitmap/roaring-rs, 0.10.12 MIT OR Apache-2.0. The experiment uses RoaringTreemap to preserve u64 game IDs.
- Tantivy: https://github.com/quickwit-oss/tantivy. Candidate for inverted metadata and candidate IDs; avoid full text tokenization of position identities, compare exact term postings/segment overhead, verify board state.
- redb and LMDB via heed: https://github.com/cberner/redb and https://github.com/meilisearch/heed. P1 owns underlying database adapter qualification; P3 should compare binary posting values under the same transactional and immutable snapshot semantics, not duplicate whole game storage.
- BBP: private incumbent comparison is intentionally internal and not yet benchmarked on matched public fixtures. No private implementation is included here.

Integration: P3 owns separate experimental crate, adds one workspace member and lockfile dependencies, does not modify core, facade, P0 CI or other agents' trees. P0 should merge/reconcile workspace and lockfile independently. P1/P2 may use SnapshotSource over a committed snapshot, supply complete game iteration at build, and never treat a mismatch as an empty result. No facade capability is advertised.
