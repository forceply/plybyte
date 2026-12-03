# P1 transactional storage decision — research gate, 2026-12-03

**Recommendation: retain durable SQLite as the default writable candidate.**
Do not migrate BBDB or choose a single physical format for both profiles.
Keep LMDB as the leading native read-heavy alternative; keep redb as a
correctness/portability alternative. DuckDB is a columnar/analytical candidate,
not the default editor store with this workload. This is an evidence-based
no-go on replacing SQLite now, not a claim that SQLite is universally fastest.

## Scope and provenance

All mandatory engines have working isolated physical adapters, PBX2 compact
little-endian moves2 storage and shared game types, native transactions, a
reference semantic lifecycle adapter and a read-only guard. GigaChess 0.3.0
is the only chess computation implementation. No new WAL or transaction
manager. PBX2 is deliberately experimental and is not a stable format.
Original mainline-only CBVault public PGN projection and generated annotation
edits are distinct from the normalized 2CBH projection used by P0/P2/P3.
Full annotation import, semantic adapter allocation/resource bounds, stable
physical format and private production BBDB comparison are not certified.
SQLite NORMAL is a historical configuration control, not the actual private
BBDB schema and not eligible for durable scores.

CI run [47191172434](https://github.com/itshak/plybyte/actions/runs/47191172434)
at 726f0d1 passed all three size tiers. Run
[47202259283](https://github.com/itshak/plybyte/actions/runs/47202259283)
at 6dd1d03 passed 25k, 100k and 1M with the native DuckDB appender,
secondary indexes and offline maintenance. Workspace correctness
[47202259316](https://github.com/itshak/plybyte/actions/runs/47202259316)
passed its configured matrix. Raw logs are retained in results/ci-*.
The latest experimental code and new platform controls have separate CI status.

## Million-game physical screen, 6dd1d03

One hosted run, mainline-only, 500 fresh games per transaction, unindexed.

| Engine | Batch p50 ms | Insert p50 us | Read+decode p50 us | Compound scan p50 ms | Closed MB |
|---|---:|---:|---:|---:|---:|
| SQLite FULL | 1.753 | 49.82 | 21.36 | 1292.36 | 693.74 |
| SQLite optimized FULL | 1.663 | 45.29 | 23.41 | 1329.49 | 670.42 |
| redb | 1.947 | 81.85 | 18.92 | 2194.57 | 1078.47 |
| LMDB | 1.966 | 89.38 | 18.11 | 1040.41 | 810.57 |
| DuckDB appender | 2.268 | 1986.60 | 459.33 | 3514.96 | 687.35 |

Do not mix the earlier row-oriented DuckDB import timings or different runner
results into one paired score. Appender improves the bulk path materially but
does not cure point/edit latency. All result fingerprints and counts match
within each run. Five query observations are exploratory medians, not reliable
p95/p99 estimates; 100+ samples are needed for p99. Write samples and raw
distributions are retained. Process write bytes are OS accounting, not device
write amplification; VmHWM is cumulative in the physical suite, not an
isolated per-engine peak. Steady RSS and CPU ticks are sampled in newer runs.

## Five paired durable editor runs

Two five-pair alternating local runs used the identical 25k compressed fixture,
fresh process and database per arm, exact full result fingerprints checked across
all runs. See paired-write.py and results/paired-sqlite-{lmdb,redb}-25k.
Each pair compared the same shared secondary-key layout. All weights were
chosen as an exploratory editor profile before executing, not by owner approval.
Weights: insert .10, header .15, mainline .10, annotation .10, delete .05,
batch import .10, point retrieval .10, compound query .10, exact player .10,
dedup .10. Aggregate geometric mean of paired p50 speedups.

| Candidate | Median weighted speedup | Mainline p95 regression | Annotation p95 regression | Delete p95 regression |
|---|---:|---:|---:|---:|
| LMDB | 1.051x | 3.057x | 2.685x | 2.706x |
| redb | 1.003x | 2.605x | 3.321x | 2.252x |

Neither meets 1.25x. Pair-to-pair variation is retained; no hard regression
threshold or workload distribution was owner-approved. Single-client
interleaved traces are separate from native two-reader/one-writer hot-set
controls. The latter passed locally for SQLite, redb and LMDB, but two tiny
records and simultaneous launch do not establish sustained large-corpus
concurrent latency. New native SQLite typed-column control passed local
lifecycle, index, recovery and publication, and matches corpus fingerprints.
It improves broad ordered queries and exact player retrieval after forced
selective union, but has higher import/index footprint and slower edits in
the tested single runs. See sqlite-native-v{2,3}-25k.jsonl; not a paired
replacement benchmark. Keep both optimized SQLite controls.

## Reliability, maintenance and read-only

The completed 6dd1d03 CI passed shared lifecycle, pre-commit and
post-acknowledgement process termination, native reader generation isolation,
isolated ENOSPC, metadata index parity and interrupted publication for
SQLite/redb/LMDB/DuckDB. New indexed game/posting crash recovery tests passed
locally on SQLite/redb/LMDB; DuckDB and native cross-platform execution require
the new workflow result. No physical power-loss claim. Offline same-engine
snapshot and restore require exclusive ownership. SQLite VACUUM and LMDB
compact copy reclaimed space after deleting 25%; redb compact did not reduce
the particular 25k fixture file; DuckDB CHECKPOINT is not full compaction.
Redb 2.6 has an API mutation guard, not native read-only file open.
Windows publication is explicitly unqualified. Directory fsync and atomic
publication have Unix controls, but crash between rename and dir fsync,
concurrent publication and on-device power loss remain qualification items.

Indexed 25k hosted run, 6dd1d03:

| Engine | Offline seal ms | Reopen ms | Restore+verify ms | Reclaim pre/post MB | Native RO |
|---|---:|---:|---:|---:|---|
| SQLite optimized | 123.4 | 0.431 | 24.6 | 23.75 / 17.17 | yes |
| redb | 473.6 | 0.675 | 348.6 | 67.91 / 67.91 | no |
| LMDB | 258.4 | 0.098 | 29.1 | 47.48 / 32.90 | yes |
| DuckDB | 280.9 | 17.764 | 81.5 | 29.90 / 29.90 | yes |

## Cross-agent architectural comparison

Use P0 integrated evidence at 9606881, P2 paired-smoke and P3 typed position
results rather than combining unrelated projections/timings. P0 verified
25k normalized 2CBH, five pairs per case and full/timed oracle hashes.
Native retrieval of 128 headers: LMDB 3.672x and redb 2.792x SQLite.
Packed immutable retrieval: header 1.573x, full game batch 3.655x SQLite.
With packed storage fixed, metadata-aware position index 14.187x on a
selective filtered query; sparse position path 0.540x on the rare case.
Combined packed + adaptive metadata vs SQLite + same position index
1.326x on that filtered query only. These are specific read operations,
not complete editor scores or proof that packed beats all engines.

A (same backend): simplest update/backup lifecycle; native SQLite or LMDB
read-only sealed snapshots possible. No separate projection rebuild.
B (writable + immutable projection): promising for shipped reference sets,
with duplicate storage and publication/rebuild cost. P2 owns immutable
publication and codec comparison, not P1. C (shared transactional core plus
specialized metadata/position indexes): recommended direction to P0,
with B optional for read-mostly deployments. Keep exact generation binding.
No production format decision or migration; P0 owns integrated qualification.
Do not compare P1 CBH PGN corpus file bytes directly to P2 normalized 2CBH
packed file bytes as if source and projection were identical.

## Remaining production gates

- Actual private BBDB baseline through its native editor/ingest API on the
  same logical corpus, including indexed workloads and write durability.
  No public publication of private source/fixtures. No migration.
- Shared canonical/fully annotated corpus, source normalization, direct
  typed storage and safe bounded decoding of corrupted records.
- Latest engine-specific macOS/Windows/ARM CI; DuckDB native cross-platform
  and true device-level power-loss, ENOSPC with indexes, platform publication.
- Sustained large-corpus concurrent mixed read/write, paired cold/warm query
  latency (30+ observations, 100+ for p99), per-engine RSS, CPU and device
  write amplification. Owner-approved workload weighting and critical latency.
- P3 generation-consistent position index updates in writable transactions;
  native query pages/count/position aggregation and P2 sealing/updates on
  same canonical corpus. P0 owns composed benchmark and decision.

The mandatory candidate screen is complete; the evidence supports a **no-go
on changing writable engine now**. These remaining qualification gates are
not hidden or marked passed. No further optional engines were added because
none of the mandatory challengers meets the demonstrated editor gate and the
remaining high-value work concerns integration, not more generic KV engines.
