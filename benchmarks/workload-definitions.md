# Workload definitions v1

All adapters use identical canonical records and source-local IDs. The input tier, projection (mainline-only or full annotated), snapshot, predicate, occurrence policy, sort, page size, seed, resource limits and result digest are part of the workload identity. Do not compare unequal projections. The native smoke reference has 25,000 games and 1,648,722 mainline plies; native source IDs are not interchangeable across formats. For imported databases use the same canonical ID mapping. Publish the mapping and record counts.

## Deterministic parameters

Use seed 20261203; generate and retain the actual query vector once, shared by all adapters. Random game selection uses sorted valid IDs and sampling without replacement where feasible. For latency use at least 30 distinct observations (100 for p99); for throughput five alternating paired release executions. First measure process-cold open and warm repeat separately. Exact result vectors are compared outside measured intervals. For partial or unsupported functionality, record unsupported rather than silently substitute a weaker query.

| Workload IDs | Canonical parameters and result |
|---|---|
| open-close | Fresh process, warm repeated open/close; snapshot identity and capabilities; report first usable query separately. |
| header-random, game-random | 100+ fixed game IDs; compare all selected header/game fields; no whole-database preload without reporting cost. |
| batch-100, stream-replay | Fixed batches of 100, full sequential stream; count, ordered IDs, moves2, setup and annotation digest. |
| import-pgn, export-pgn, annotations-rich | Same canonical source and selected annotation tier; compare normalized complete game trees and metadata. Import and index-build time separate. |
| metadata-complex | Both ratings >=2500 AND year 2015–2025 AND ECO prefix B AND Black wins; then either-color player exact/prefix/substring plus event substring. Include unknown dates/ratings, empty result and Unicode fixtures. |
| metadata-sort-first-page, metadata-deep-page, metadata-count | Page sizes 50 and 200; sorted by white Elo descending, year descending, ID tie-break; cursor walk through all pages; separately time first verified page, page 100 and exact total. |
| position-exact-rare, position-exact-common, position-repeated | Select fixed boards from frequency strata by oracle; standard start, midgame, endgame, setup, Chess960, absent board. Compare actual game/variation/ply/next-word tuples; test first vs all occurrences. |
| position-partial, position-filtered | Piece/color masks, optional turn; exact position plus three or more metadata predicates. Compare full matches and stable paged IDs. |
| opening-aggregate | Same position filters and occurrence policy; compare counts by next word, terminal bucket, result buckets and rating sum/denominator. |
| cancel | Cancel before query and at deterministic progress barriers; typed cancellation, no false completion or leaked state. Report observation to acknowledgment. |
| insert-durable, update-header, update-annotations, delete | Same single-game edit sequence; durable acknowledgment timing, snapshot generations, exact content and index updates. |
| batch-10000 | Identical 10,000 record batch with equivalent transaction size, durability and index policy. |
| mixed-90-10, mixed-50-50 | Deterministic operation trace, 1/2/4/8 readers plus one writer, durable commits; report throughput, latency tails, writer contention, reader view consistency. |
| reader-snapshot, fault-recovery | Retain old reader across commit/delete, reopen after process kill or disk-full injection; pre-ack complete old/new state only, post-ack new state required. |
| seal, verify, index-build, index-update, compact | Fixed input generation; include scratch and total footprint, write amplification, atomic publication, verification and old-reader behavior. |

Separate index-free storage runs from indexed comparisons. Hold query semantics constant. Unsupported advanced predicates and full annotation interchange need explicit follow-up contracts. Candidate selection gates are described in docs/selection-gates.md.

## Runner protocol

Each executable emits a JSON object with samples_ns (integer latency samples) and result (normalized exact result, or independently verified digest with declared procedure). Optional fields items_per_second and resources contain measured throughput and resource values; do not fabricate unavailable metrics. For unsupported functionality emit status=unsupported and reason. The runner retains records even on a mismatch/failure and writes a separate ratio/variability summary. Provide actual executable revisions using --baseline-revision and --candidate-revision if they differ from the harness checkout. Arguments are passed with repeated --baseline-arg and --candidate-arg. Use the same operation trace, CPU worker limit and cache protocol. The runner cannot enforce release compilation or OS-cache state; those are documented by the build and environment evidence.
