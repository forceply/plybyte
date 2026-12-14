# Shared annotation adoption — research only

Coordinator authorization: forceply/plybyte issue 14, newest
2026-12-14 22:28 UTC instruction. Follow-on to CBVault contributor
Tulio Vianna, PR #22 (a1fa58f), and ChessDB shared annotation
extraction 9dc0225bc3e57dd3c5efc822fe34578b448c9842.
Preserve original contributor branch, authorship and attribution.
This branch adopts the exact independently accepted annotation-only
revision ef232632366015ea5b7051640f2d91eb446d2b6e
(tree c10f6bbc41760946559a79355aa43090993f51df), with published
GigaChess 0.5.1 unchanged. Shared family pinned consistently so
there are no duplicate ChessDB types. The exact diff from published
ChessDB 86bdaeb75f037595f6a580a410e8b636ea8bb2b3
under src and crates/chessdb-exec is solely 53 added lines
in src/annotation.rs; no execution source change. This is NOT
adoption of the separate accepted 0c993c1 execution candidate.
No production merge, publication, or API freeze.

Reuse the approved consumer patch and independently authored
native golden fixture from the annotation-only revision.
PGN symbolic suffix splitting remains exactly as before;
only the six-token mapping delegates to ChessDB. Test valid
suffixes, unsupported spellings and existing PGN behavior.
The shared conformance checker uses independent expected
IDs/error classification for native public query pages, including
Unicode, NAG, branch, Boolean, position and metadata controls,
pagination, count-only, cursor and cancellation. Re-run full
native canonical integration tests and PGN unit tests with
the pinned source. Any subsequent consolidated dependency
change must be separately explicit and qualified.
