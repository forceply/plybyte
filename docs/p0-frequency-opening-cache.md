# Frequency-selected bounded opening acceleration (experiment)

Base: consolidated 475896f. Discovery traverses all records' borrowed
mainline move prefixes from ply 0 through a configured inclusive limit
0..64. Within each record repeated prefix keys count once. A deterministic
Space-Saving ranking retains at most four times the requested 1..4096
positions. Ranking is a heuristic; it does not promise exact top-K
frequency. It uses the existing canonical GigaChess position key,
preserving transpositions and variant identity. No annotation decoding,
full-position index, or separate chess engine is required for discovery.

The selected keys are then built with full-game all-variation exact
aggregate semantics. The configured maximum 1..64 MiB applies to the
encoded cache key/value payload, not allocated file pages, B-tree overhead
or temporary build memory. A separate generation-bound metadata record
accounts for the limit and used bytes without altering existing seals
or record formats. New mutations evict a growing key if retaining it
would exceed the budget; exact replay/posting fallback remains available.
Reconfiguration, compaction, index maintenance and generation changes
preserve transactional integrity. Explicit manual configuration replaces
the policy. An older writer that does not update the budget generation
causes the new reader to fall back; older binaries do not enforce the
policy and must not be concurrently used on the same database.

The public Rust candidate exposes OpeningCachePolicy and OpeningCacheBuild.
There is no automatic default selection or stable on-disk format promise.
The new paired public corpus workflow compares unaccelerated replay,
the 101-position registered control and up to 1024 frequency-selected
positions (12 plies, 2 MiB). Four legal opening traces (25 positions),
all scope/occurrence combinations, three timing samples per query,
exact aggregate hashes, coverage, build time, table bytes and process
memory are recorded. This is a fixed representative exploration trace,
not a claim about all users' openings. Qualify before integrating.
