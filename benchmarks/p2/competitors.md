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
