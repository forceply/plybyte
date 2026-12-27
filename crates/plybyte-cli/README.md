# plybyte-cli

Native command-line executable (`plybyte`) distributed as prebuilt platform archives (Linux, macOS, Windows on x64 and ARM64) or built from source with `cargo build --locked --release -p plybyte-cli`. Run `plybyte --help`. Direct ChessBase (`CBH`/`2CBH`) import via `cbvault 0.9.1` is enabled by default.

Pre-1.0 0.3.0 API and physical database format: no physical-format stability promise before 1.0. Keep canonical JSONL backups (`plybyte export db.pb backup.jsonl`).

## Storage profiles and native queries

Create databases with `plybyte create DB [adaptive|compact|extended] [--material-bounds]` (default `adaptive`), switch profiles with `plybyte profile DB [adaptive|compact|extended]`, or convert into a verified copy with `plybyte prepare-profile-copy DB DEST [adaptive|compact|extended]`.

`plybyte search DB --player Alpha --date 2020-2026 --elo 2400-2800 --limit 25 --count`
constructs a ChessDB 0.5.0 expression directly. Text filters are folded contains
matches; player matches either side, Elo requires both ratings, and filters
combine with AND. Sort is `id`, `year` (descending), or `strongest` (descending).
Count is opt-in. The result contains `ids`, `next` (a portable cursor byte
array or null), and `exact_total` (null unless requested). Save the `next`
array alone to a JSON file and pass `--cursor FILE` with the same selection
and sort. Cursors are bound to the database snapshot and query.

`plybyte fragment DB Pe4 1 40 25` searches all variations with inclusive
FEN move numbers. `plybyte opening DB [FEN]` returns first-mainline
continuation statistics, including distinct result and per-side rating
counters. Rust developers use ChessDB for richer typed queries. The former
JSON query language is removed; there is no compatibility decoder.
