## Decisions
Use the existing internal import alias for the public chessdb crate so no
adapter semantic rewrite is required. Pin GigaChess 0.4.0 exactly. Keep the
independent legacy benchmark reference isolated. The CBVault candidate Git
pin is temporary and must be replaced by registry =0.5.0 before publishing
PlyByte. Native packages use the qualified LMDB 1.0.3 / Heed3 stage.

A new shared predicate must extend ChessDB's typed expression and cursor
semantics without breaking existing consumers. No duplicate search model,
unqualified classifiers or storage format expansion. Keep the published
0.1 query and evidence behavior stable.
