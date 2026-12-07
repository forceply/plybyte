# Shared logical record ownership

PlyByte core re-exports ChessDB's exact canonical record types and validation, with unchanged serialization layout. The native ChessBase reader belongs to CBVault; PlyByte consumes the resulting record and coverage for durable imports. The existing lossy mainline research stream remains separate. This development candidate requires the coordinated ChessDB and CBVault candidates before publication.

## Coordination

Recovery for [establish-universal-database-api](https://github.com/itshak/chessdb/tree/2ec6cbd3d61c6aab81bbffdf281bf7ccb6a8a69f/openspec/changes/establish-universal-database-api). Both the workspace and independent consumer lockfiles resolve one ChessDB and one GigaChess identity, with CBVault pinned to cdef25ce49d5ce8933308b21174c45c586fa06f2. Dependency resolution and formatting passed; this is not yet performance or format-compatibility qualification.
