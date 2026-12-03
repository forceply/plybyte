# Storage architecture consolidation — decision checkpoint

Owner preference: one production storage technology, unless a second earns its
maintenance cost with measured benefits. This is an experimental decision
checkpoint, not a format freeze or migration authorization.

## What is actually being compared

- A: LMDB native transactions and read-only environments, binary PBX2 games,
  compact chess metadata, exact transactional posting keys; sealed reference
  uses P3 compact postings and aggregates in the same native environment.
- B: SQLite native transactions with both P1's indexed binary KV layout and
  typed SQL metadata layout; equivalent exact transactional posting keys;
  sealed reference uses the same P3 compact payload inside SQLite.
- C/D: owner message stopped at the heading for C. For now, use split packed
  games + LMDB P3 index as a measured control, not a definitive interpretation
  of either missing alternative. A unified primary engine with rebuildable
  derived projections is a possible further control, not an approved design.

Native LMDB/SQLite own all commits; no second pager, recovery log or transaction
manager. A writable flat index and sealed compact index are currently distinct
experimental encodings. The primary engine can be the same even if derived
index encodings differ, but a permanent duplicate feature implementation
should not be accepted without evidence. Index publication is not yet a
production seal protocol.

## Reassessment of P1

P1 final decision and source: ad1c0325d41ad5bd5e8d43e67dee9876bfba197b.
The 1.25 weighted improvement threshold and the original operation mix were
not owner-approved acceptance criteria. P1 local five-pair raw medians show
durable edits cost LMDB roughly 0.47–1.20 ms more than SQLite for the tested
operations; a compound indexed query saves 31.84 ms. Concurrent 100k results
show LMDB read p95 6.634 vs 77.662 us and durable commit p95 2.508 vs 3.186 ms
at 90/10; at 50/50 read p95 11.812 vs 137.144 us, commit p95 4.353 vs 5.528 ms.
These are separate experiments, not a claim about end-to-end app latency.
P1 sensitivity script and JSON use raw arithmetic means in paired processes.
The four read/write mixes and conditional operation probabilities are
hypotheses, not telemetry. Typed-column SQLite was not included in those
historical P1 estimates.

## Evidence: sealed 25k reference (e02f22b)

Run 47215296418, reference (smoke). Raw evidence archived under
evidence/e02f22b-reference-smoke. All 10 pairs, 100 process records and 3000
timed samples match the independently built full and timed result digests.
Mainline native corpus, warm cache, single thread, 5 paired processes,
30 observations per process; medians of run medians below.

| Operation | SQLite (us) | LMDB (us) | Packed + LMDB (us) |
|---|---:|---:|---:|
| Common first page + count | 110.026 | 28.044 | 94.523 |
| Deep page | 110.811 | 28.023 | 94.961 |
| Opening aggregate | 10.900 | 3.294 | 2.543 |
| Filtered opening aggregate | 1165.571 | 1456.312 | 1477.738 |
| Rare first page | 10.460 | 4.662 | 7.860 |

LMDB values paired against SQLite; separate split pairs have slightly
different LMDB timings (see raw evidence). Native combined scratch footprints
including games and postings: SQLite 70,529,381 bytes, LMDB 106,262,881 bytes,
split packed/LMDB 91,272,797 bytes. This is not compact-copy versus vacuum
distribution size. Build time is only recorded in the first process of each
reused scratch pair, so never take median including zero reuse records as
a build estimate. Source revisions: P1 ad1c032; P2 b47f08c; P3 874b960;
harness e02f22b. No architecture winner can be declared by this result alone.
Previously completed 1M comparison: run 47205824808, 4/4 comparable; LMDB
header retrieval 3.493x versus SQLite, indexed SQLite metadata 4.805x versus
packed scan; packed body retrieval 0.847x versus SQLite. Different index and
workload controls; do not merge into one weighted ranking.

## Mixed-workload experiment

New actual 400-operation traces on 25k and 100k native canonical corpora:
professional 95/5, personal 80/20, editing 50/50, reference 99/1; each profile
has a deterministic conditional read distribution over opening, position,
metadata, dedup, batch retrieval and point retrieval. Writes include edits,
inserts, deletions and batch updates. Reference updates import 100 games in
one transaction. Each process runs all four profiles sequentially, plus a
sealed read-only phase, and verifies results/state against the independent
oracle. Five fresh processes per engine, rotated order. Pre-commit work and
durable acknowledgement are measured separately. Compaction/backup and
read-only reopen are separate timed operations. No pacing or GUI timings;
service-time sum excludes oracle work. Reference compact postings are a
separate controlled benchmark, not the flat mutable trace's layout.
Concurrent P1 two-reader/one-writer trace added with flat transactional
position maintenance, restoring original state afterwards. Recovery verifies
metadata and position membership after real process termination before commit
and after acknowledgement; both e02f22b trace jobs passed that step.
Additional ENOSPC and incompatible/sealed writable-open guards need fresh CI.

## Decision gates

1. Finish both mixed and reference tiers; evaluate absolute total service
   time, per-operation p50/p95/p99 with sufficient samples, durable commit
   latency, repeated costly operations and profile sensitivity. Preserve
   typed-SQL baseline. Assess GUI-visible responsiveness separately.
2. Compare compacted complete native distribution sizes, build and peak RAM
   at 1M and 3.41M; record cold open, warm, cold reads and concurrent query
   snapshots. Investigate LMDB B-tree key overhead, compact copy, physically
   separated move and annotation records, optional bounded annotation
   compression, and SQLite equivalent layout. PBX2 header is independently
   decodable, but mainline and sparse annotations still share a body.
3. Integrate full variation/partial/pattern chess semantics and transactional
   incremental compact posting maintenance, bounded pagination and native
   query snapshots. Current mutable trace is exact mainline only, and current
   sealed index requires rebuild. Do not mistake reference index results for
   measured dynamic aggregate latency. No physical power-cut claim.
4. Verify native read-only seal, atomic publication/recovery, ENOSPC, format
   version rejection, cross-platform durability and incumbent application
   baseline without disclosing private code/data. Process death is not
   storage-controller or power-failure certification.
5. Choose one engine if absolute performance, space, reliability and feature
   coverage justify it. Any secondary layout must have a demonstrated need,
   be rebuildable, not a second authoritative store. Proposed practical
   latency/size thresholds need owner approval; no fixed 1.25x rule.

Recommendation at checkpoint: LMDB is a serious unified finalist with a strong
read-heavy case and promising concurrent durable writes. SQLite remains a
strong single-engine alternative with better isolated edits, filtered
aggregate and footprint in the current controls. Keep both as experimental
comparators until the new measured traces and storage gates are complete.
No production migration or competing backend commitment.

## Completed first mixed trace: 25k, revision 3fc9369

Run 47214547993 smoke succeeded. Archived raw results:
evidence/3fc9369-trace-smoke. Fifteen process records, 24,000 operations,
identical initial, trace and final state digests. This initial trace uses
the same conditional read mix across profiles; the e02f22b profile-specific
read mix and read-only phase remain distinct, pending evidence.

| 400 operations, median service ms | LMDB | SQLite indexed KV | SQLite typed |
|---|---:|---:|---:|
| Professional 95/5 | 2463.09 | 3757.41 | 3676.21 |
| Personal 80/20 | 2185.17 | 3486.97 | 3442.01 |
| Editing 50/50 | 1795.54 | 2693.78 | 2820.37 |
| Reference 99/1 | 3292.94 | 4972.37 | 4978.96 |

Median paired LMDB speedups relative to indexed KV: 1.511, 1.572,
1.502, 1.510; relative to typed SQL: 1.494, 1.590, 1.587, 1.505.
All 40 paired profile ratios exceed one. These measure service-time sums,
not interactive latency or a production GUI. Serial write-operation p95:
professional 1.757/1.532/1.604 ms; personal 5.311/13.157/22.577 ms;
editing 6.544/17.280/30.495 ms (LMDB/KV/typed). Reference has only 20
batch writes per configuration, so report median not p95.
Compacted mutable scratch: LMDB 202596352 bytes, KV 123904000 bytes,
typed 126701568 bytes. LMDB compact copy 232.0 ms; SQLite maintenance
871.6/883.7 ms; compare these as differing maintenance operations, not
identical publication semantics. This strengthens LMDB as the leading
single-engine candidate, but footprint, larger profiles, compact
transactional index and complete semantics remain decision gates.
