# Prepared-opening aggregate cache: focused local evidence

Unreleased candidate, derived from `bb12aa179e9da3ed071d9626e077bd80f837b813`.
This is a controlled local cache-versus-identical-no-cache experiment, not
a cross-library speed claim or a first-query speedup. All ordinary/prepared
full continuation statistics (scores, rating sums/counts), counts and
ranked rows matched exactly.

- Public Lichess 100,000-game source SHA-256:
  `ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a`.
- One native Balanced database, e4 target, 59,449 matching games.
- Rust 1.89.0 release, fat LTO, 1 codegen unit; same binary and database.
  Eight alternating pairs, 15 warmed observations per arm.
- Default handle versus exact retained-budget limit with no cache capacity.
- Raw [paired measurements](prepared-cache-local-100k.csv), SHA-256
  `ffd2375995e4d18ae3d12d4ac83e38bbf9317aa864f4b8a5370ddfd842c6d310`.

| Metric (median across pairs) | Uncached | Cached |
| --- | ---: | ---: |
| Membership preparation | 4.250 ms | 4.246 ms |
| First full count/statistics/rows call | 19.452 ms | 19.459 ms |
| Warm repeat median | 19.413 ms | 2.899 µs |
| Warm repeat p95 | 21.099 ms | 12.850 µs |
| Retained bytes after first call | 1,048,896 | 1,050,816 |

Median paired warm speedup: 6,701×. Additional logical retained capacity:
1,920 bytes. The initial statistics still require authoritative metadata
evaluation. The optimization only helps reuse of the **same** prepared
selection, target and snapshot. No automatic caching is introduced for
ordinary opening requests; mutation, different snapshot or cancellation
still fail closed. Errors and partial aggregates are never cached.
The optional cache is capped at 64 KiB and uses only unused preparation
budget; when no capacity is available, results are computed normally.

Reproduction: `research/current-driver-bench/src/bin/prepared_cache_probe.rs`
uses the facade over the same native implementation and the exact
no-cache budget comparison. Run in an isolated scratch directory with the
verified public PGN and new database path; see the protocol.

Benchmark implementation source SHA-256: ecb14b206c21471ab3ae581167771c19d5432d7ab91e7a2664e19d9c2c5fb009

Local probe SHA-256: a2d951f211f5828367fd46d2ee173e341523649e449967b5d60d930abcbfbba5
