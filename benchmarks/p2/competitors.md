# Competitor qualification (2026-12-03)

En Croissant v0.16.1 (published 2026-11-10) uses DuckDB and the aixchess
extension for its current database path, while legacy SQLite is detected
separately. Its older database-format documentation describes SQLite and
legal-move ordinal encoding, so it is not evidence of the current physical
format. The v0.16.1 setup script fetches the Aix fork extension from releases
(the tag is configurable; default latest). The Aix fork is GPL-3.0 and adds
variation and custom-start support. No GPL source is incorporated here.
Use pinned external executables, independently imported identical PGN,
exact board/occurrence semantics, index build time and complete footprint;
do not treat generic DuckDB BLOB queries as an Aix competitor result.
Official issue #1111 reports an extension CPU-compatibility problem on older
Windows CPUs; this is a report, not proof that every target fails.

Sources:
- https://github.com/franciscoBSalgueiro/en-croissant/releases/tag/v0.16.1
- https://github.com/franciscoBSalgueiro/en-croissant/blob/v0.16.1/src-tauri/src/db/mod.rs
- https://github.com/franciscoBSalgueiro/en-croissant/blob/v0.16.1/scripts/prepare-aix-extension.mjs
- https://github.com/franciscoBSalgueiro/aix
- https://github.com/franciscoBSalgueiro/en-croissant/issues/1111
- https://encroissant.org/docs/reference/database-format

Scid, OCGDB, CBVault direct reference, and the incumbent private BBRB remain
separate comparison targets. No external application latency claim is made.

## Direct comparisons and current external tools

CBVault 0.3.0 direct random mainline retrieval is now measured and
verified on canonical smoke (run 47207100599); see decision-shortlist.md.

OCGDB 2.0.0, release Version2.0 published 2026-11-26, remains MIT and
SQLite-based. Its Moves2 format is not GigaChess moves2. Names are
case/outer-space normalized, and the binary option drops NAGs; PQL
position search covers the main line. The new external-process
benchmark uses the pinned Linux x64 release with API-published SHA256
427cc99351b358644d8cd1bfae77a5f26bb6913a8eb26503fbb0d5fa37d12bc6.
Both arms import the same explicitly selected standard-start, finished,
no-null-move PGN subset, export PGN, and independently verify ordered
Board96/moves2/result digest through P0's parser. Counts and plies are
mandatory, not a best-effort comparison. Metadata collation and
annotations are explicitly outside scope. Five alternating fresh
process pairs, same runner, one worker, wall time and closed bytes.
No code linked into PlyByte. Pending CI.

- https://github.com/nguyenpham/ocgdb/releases/tag/Version2.0
- https://github.com/nguyenpham/ocgdb/blob/main/docs/user-guide.md
- https://duckdb.org/community_extensions/extensions/aixchess
- https://github.com/thomas-daniels/aix
- https://scidvspc.sourceforge.net/doc/progref.html
- https://packages.ubuntu.com/noble/scid

Upstream Aix community extension supports binary PGN conversion via
pgn-to-aix and SQL position/move functions. This is distinct from
En Croissant's fork and generic DuckDB storage tests; no direct
competitive timing yet. Scid Tcl commands expose import, game loading
and position/PGN access; Ubuntu noble packages Scid 4.7.4 (not claimed
latest). Direct matched position comparisons require explicit treatment
of castling rights, en-passant, repeated hits, variation scope, and
ordering; do not rank unmatched semantics.

OCGDB common-scope exchange is now verified (run 47210603649).
OCGDB 5.00 MB, packed 12.57 MB; median import 1.667/1.617s,
export 1.567/0.816s respectively. All selected mainline/result digests
matched. See evidence/ocgdb-exchange. Metadata and annotations excluded.
