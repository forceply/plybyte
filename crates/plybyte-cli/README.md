# plybyte-cli

Native command-line executable (plybyte). Install with cargo install plybyte-cli; run plybyte --help. CBVault import support is enabled by default.

Experimental 0.3 API and physical database format: no pre-1.0 compatibility promise. See the [repository](https://github.com/forceply/plybyte) for usage and qualification evidence.

## Native queries

`plybyte search DB --player Alpha --date 2020-2026 --elo 2400-2800 --limit 25 --count`
constructs a ChessDB expression directly. Text filters are folded contains
matches; player matches either side, Elo requires both ratings, and filters
combine with AND. Sort is id, year (descending), or strongest (descending).
Count is opt-in. The result contains IDs, next (a portable cursor byte
array or null), and exact_total (null unless requested). Save the next
array alone to a JSON file and pass --cursor FILE with the same selection
and sort. Cursors are bound to the database snapshot and query.

`plybyte fragment DB Pe4 1 40 25` searches all variations with inclusive
FEN move numbers. `plybyte opening DB [FEN]` returns first-mainline
continuation statistics, including distinct result and per-side rating
counters. Rust developers use ChessDB for richer typed queries. The former
JSON query language is removed; there is no compatibility decoder.
