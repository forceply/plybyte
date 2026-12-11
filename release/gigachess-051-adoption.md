# Coordinated 0.5.1 adoption (development only)

GigaChess source 76dab009047e4e852b204f230fa4eb25ac49e82c
ChessDB source a913f906c3a618217d4cbc083f96389dc08804e0
CBVault source 93d2d80f20944b1ec37df0a64d99acaeb4696658

The active workspace and canonical consumer request the next GigaChess
and ChessDB versions. Temporary exact-source development overrides are
not publishable dependencies. Existing locks are deliberately retained
until the hosted preflight resolves them. Historical research harnesses
are unchanged. Registry-only release locks, CBVault release version
alignment, native correctness and performance qualification remain
mandatory before adoption.

## Published foundation

The workspace and canonical consumer now use published GigaChess
0.5.1 and ChessDB 0.3.0 registry dependencies. Only the unpublished
CBVault native driver remains pinned to its development revision
e9467f874dfed2c77823ac442e67a7732892b285. Remove that remaining
override after CBVault's separately qualified 0.6 release.
