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

## Qualification checkpoint

49411667929 PASS at 1fd9d4f1f444b3ff954fe389ebd1de609e6bd559.
Raw hosted logs and dependency metadata retained under
research/shared-annotation-evidence/49411667929, checksummed.
Broader correctness 49411667875 exposed inherited research
Clippy diagnostics and the separate canonical-api-consumer
workspace missing the root patch (Cargo patches do not
propagate into standalone workspace roots). Fix the standalone
lock and patch explicitly at the same accepted annotation pin;
correct reported research lint patterns with no blanket lint
waiver (one narrow private experimental flag-arity allowance).
No claim of broad pass until the next hosted run.

Coordinator supplied combined immutable ChessDB b6749bcbf8291dd4617dd798cbd180a6740569d1.
Combined consumer run 49411800499 failed before actual testing:
mkdir evidence on a checkout already containing that directory.
Agent 2 owns that repair. Keep annotation-only qualification
separate until combined testing and explicit dependency switch.
Owner publication HOLD until new GigaChess is available.

Second dedicated annotation qualification 49412764730 PASS
at 8e4fb8e0e8754a23e8481e3b3d1b1174e1fc098e.
Broader 49412764751: canonical cross-backend consumer,
independent index and logical core, all four feature
boundaries passed. Six platform jobs failed strict Clippy
on the same three inherited hybrid_query_screen example
diagnostics (manual contains, manual inclusive range,
field reassign with default). Correct those exact patterns,
no lint waiver. Full platform tests not yet complete.
Combined source workspace 49411800412 PASS; its separate
disposable consumer workflow had failed before testing.
Prepare independent actual-driver combined pin qualification
without changing this annotation-only branch's source pin.
