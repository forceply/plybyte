# PlyByte

Native transactional chess database engine for Rust, maintained by ForcePly.

**Status: unreleased.** The planned first public release is 0.3.0.
Development and qualification are ongoing; the default branch is a landing
page. No crates.io package or stable database format is available yet.

The development engine uses LMDB, compact GigaChess Board96/moves2 and
ChessDB query contracts. Planned public functionality includes transactional
editing, indexed reference searches, opening continuation statistics,
annotated PGN import/export, canonical logical interchange and optional
native ChessBase import via CBVault.

Publication requires exact correctness, resource and performance acceptance,
registry-only dependency qualification and supported platform checks.
No installation command or benchmark guarantee is advertised before release.

## ForcePly ecosystem

[ForcePly](https://github.com/forceply) develops interoperable chess infrastructure:
[GigaChess Rust](https://github.com/itshak/gigachess-rs) and
[TypeScript](https://github.com/itshak/gigachess) provide chess rules and compact board representations;
[ChessDB](https://github.com/forceply/chessdb) defines shared database contracts;
[CBVault](https://github.com/itshak/cbvault), [PlyByte](https://github.com/forceply/plybyte)
and [ScidVault](https://github.com/forceply/scidvault) provide native database implementations
at their respective published or development stages.
[PlyBridge](https://github.com/itshak/plybridge) is a conversion application in development.
Each project has independent release and qualification criteria.
