Synthetic fixture, native Rust release, same immutable files; alternating five pairs.
128 random lookups per pair, five full scans and metadata queries per strategy.
Warm process and OS cache, no cache eviction, no SQLite comparison. The environment
records the parent revision before this change; implementation and evidence are
committed together. The optimized path validates sparse-ID candidates and falls
back to binary search. Both strategies yield identical sampled result digests.
