# Explicit combined ChessDB consumer qualification

Separate research branch from annotation-only f64593aad5c75d2a251ceec1b73811f067f3aecd.
Owner/coordinator instructions in PlyByte #14 and ChessDB #4.
Shared candidate b6749bcbf8291dd4617dd798cbd180a6740569d1
tree dcfe84561e3a6682dd9eccf540a309d423652451
parents 0c993c1b63f74113b42f4362b8f23f91163e34bc
and ef232632366015ea5b7051640f2d91eb446d2b6e.
Verified upstream identity locally, no diff in accepted
annotation/conformance source or upstream Cargo manifests/lock
relative to annotation-only. Shared workspace qualification
49411800412 PASS; disposable combined consumer run
49411800499 failed before testing due to preexisting evidence
directory, not a demonstrated source defect.

Change only the explicit dependency pins in root and standalone
canonical consumer manifests/locks, and enable the same dedicated
qualification on this branch. GigaChess 0.5.1 remains unchanged.
No new driver adapter, format, query semantics or storage change.
Annotation-only branch retained as the A control. Preserve
contributor attribution and golden fixture. Run actual driver
locked PGN, canonical native, research tests and full platform
matrix. Compare outcomes separately; no speed claim from tests.
Further paired execution qualification and independent disposition
required before production integration. All publication HOLD
until new GigaChess becomes available; no merge or release.
