# P6 adoption and integration decision — 2026-12-05

Scope: PlyByte's production 4 KiB, checksum-free, normal mapped official
LMDB 1.0.3, native sources d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402.
Do not change P0's production dependency graph from this research branch.

## Decision matrix

| Candidate | Evidence / risk | Decision |
| --- | --- | --- |
| A. Unmodified official LMDB + current Heed3 | Six-platform C/Rust ABI, prior installed-consumer and P0 native API qualification, normal mapping; upstream 1.0.4 exists but has different commit API | Adopt/retain current production baseline. Qualify 1.0.4 in a separate change before upgrading. |
| B. Official LMDB + minimum reliability patches | Seven-patch series: 4,880 native checks and 3,456 physical exchanges; Windows 1 KiB checked mapping repaired. Eighth correction: checksum verifier overflow, reproduced on 1.0.3/1.0.4/current master3; eight-patch CI 4,856 native and 3,456 interchange checks passed | Maintain as reviewable research patch queue. Do not enable remap/checksums or switch production library by default. If a concrete feature requires them, qualify exact patch subset, deployment/publication and checksum policy. |
| C. Official LMDB + targeted Heed3 improvements | Byte-oriented Heed is already close to raw FFI; no new format/engine required. Three-arm application-level results now complete through 1M games | Preferred direction for proven application bottlenecks. Do not adopt speculative changes until paired end-to-end results warrant them. |
| D. Official LMDB + specialized Rust driver | 25k/100k/1M/3.41M actual table scans, no consistent random access advantage, small scan benefit; bounded safety wrapper only | Reject wholesale production replacement. Keep experiment and selective direct byte/cursor fast paths if proven and independently reviewed. |
| E. Patched LMDB + strongest driver | Native patch queue and raw-driver experiments have separate evidence; combining them expands maintenance and safety surface | Do not adopt a custom combined distribution now. |

At 3,410,497 games, direct scan gains are 1.100x headers, 1.083x moves,
1.055x summaries. Point lookup ratios are 0.992/0.992/0.997x; full
table SHA-256 and unchanged public API results were verified. This is
physical access only, not a claim of full query acceleration. Existing
P0 semantic planner, summaries and indexing optimizations should take
priority. The new application-level experiment compares the unchanged
baseline, a conservative inlining arm and a direct byte-table FFI arm
retaining the same Heed owner and index/range/cursor machinery. It is not
a full replacement driver. Equal compiler configuration, source corpus,
native layout, batch size, durability and exact semantic hashes are
required. All three actual end-to-end tiers are reported below.

## Completed 25k end-to-end qualification

CI run 47564410054 smoke tier (commit c81c4dedd1945e85d659e8c34d4a099ef73eea25)
passed all three arms, with exact record/result signatures, 25,000
verified records, identical database and compacted sizes, and preserved
reader snapshots. Evidence: `evidence/workflows-47564410054-smoke/`.
Baseline / inlining-only / direct-byte median milliseconds:

| Operation | Baseline | Inlining | Direct-byte |
| --- | ---: | ---: | ---: |
| Random 1024 games | 4.675 | 4.547 | 4.560 |
| Sequential record scan | 59.717 | 57.613 | 57.389 |
| Exact position | 0.165349 | 0.160686 | 0.157239 |
| Opening aggregate | 0.009060 | 0.009082 | 0.008367 |
| Advanced fragment | 39.702 | 39.111 | 38.991 |
| Durable header mutation | 0.144725 | 0.147017 | 0.149191 |

Single-stage import 2327.5/2308.7/2311.3 ms; exact index build
6770.9/6758.8/6625.7 ms. Single-sample compaction and concurrency
results are preserved, not treated as stable speedups. Baseline fragment
stage timings: replay 23.606 ms, header 7.311 ms, summary filter 3.564
ms, summary get 2.214 ms, body 1.883 ms, result 0.241 ms. These are
semantic-stage wall times rather than exclusive native CPU attribution.
The small gains do not justify a driver replacement. Rich and standard end-to-end CI results have now passed in the same run.


### 100,000 games (same CI run)

Database bytes 1,083,158,528; complete record and semantic result signatures identical. Baseline / optimized / direct median milliseconds (staged operations and concurrency/compaction are single samples).

| Operation | Baseline | Inlining | Direct-byte |
| --- | ---: | ---: | ---: |
| random-game-1024 | 11.378943 | 10.812350 | 11.307794 |
| sequential-record-scan | 836.288915 | 834.789379 | 833.038177 |
| exact-position | 0.177137 | 0.171248 | 0.170807 |
| opening-aggregate | 0.008512 | 0.008543 | 0.008163 |
| advanced-fragment | 268.630769 | 261.925371 | 267.500587 |
| durable-header-mutation | 0.465456 | 1.069099 | 0.469597 |
| four-readers-one-writer | 5.238924 | 6.130816 | 5.927610 |
| compact | 5486.072498 | 5112.186631 | 5343.904148 |
| bulk-import | 35887.937 | 40412.777 | 29765.566 |
| advanced-build | 10915.528 | 10891.065 | 10769.770 |
| metadata-build | 3504.617 | 3655.977 | 3552.399 |
| exact-build | 105977.580 | 105396.714 | 101759.880 |

Baseline semantic-stage milliseconds: body 14.336, header 58.059, planning 0.001, prefix 0.000, replay 156.997, result 0.869, summary_filter 19.756, summary_get 17.925.

### 1,000,000 games (same CI run)

Database bytes 4,633,939,968; complete record and semantic result signatures identical. Baseline / optimized / direct median milliseconds (staged operations and concurrency/compaction are single samples).

| Operation | Baseline | Inlining | Direct-byte |
| --- | ---: | ---: | ---: |
| random-game-1024 | 8.054286 | 8.049927 | 8.521577 |
| sequential-record-scan | 3018.070673 | 2974.208266 | 2996.973391 |
| exact-position | 0.182194 | 0.177467 | 0.174793 |
| opening-aggregate | 0.008673 | 0.008283 | 0.008293 |
| advanced-fragment | 1663.216537 | 1661.300715 | 1673.191432 |
| durable-header-mutation | 0.414840 | 0.313767 | 0.348986 |
| four-readers-one-writer | 4.635678 | 4.817952 | 3.623223 |
| compact | 22411.405270 | 22289.046240 | 16981.095697 |
| bulk-import | 118040.734 | 139762.802 | 140743.535 |
| advanced-build | 42775.999 | 44773.337 | 43376.134 |
| metadata-build | 17161.800 | 20471.212 | 20153.451 |
| exact-build | 820482.849 | 821025.081 | 831070.402 |

Baseline semantic-stage milliseconds: body 84.742, header 355.312, planning 0.001, prefix 0.000, replay 838.351, result 7.814, summary_filter 176.209, summary_get 159.267.

The million-game direct arm is 0.945x baseline random retrieval and
0.994x advanced fragment performance, 1.007x record scan, 1.042x exact
lookup, and 1.046x opening aggregate. Inlining alone is approximately
1.0005x random retrieval, 1.015x record scan, 1.001x advanced search.
The single 32-write mutation sample set, compaction and index/import
stages are affected by I/O/run order and must not establish general
speedup claims. In particular direct and optimized 1M imports were
slower than baseline. No compelling end-to-end replacement-driver
case. Replay and header processing dominate measured fragment stages;
these stage wall times are not exclusive C/Rust/allocator CPU counters.

## Access-pattern screening

The synthetic RAM-backed 100k-record screen (raw evidence
`evidence/linux-batch-synthetic.jsonl`) verifies exact results in original
request order, includes sorting and scatter overhead, and uses identical
128-record synchronous write batches. At 10,000 keys, median ns/lookup:
Heed random 323.55, Heed sorted 269.21, raw sorted get 278.08, raw sorted
cursor 194.61. At 128 keys, sorting instead adds overhead. Median ns/row
for writes: Heed put 348.61, Heed append 230.47, raw put 348.86, raw append
229.36, raw reserve append 232.14. These figures are synthetic screening
results, not production import or device-sync timing. They justify testing
ordered batches and cursor locality, not changing the native engine or
replacing the transaction owner. Append requires proven monotonic unique
keys; no ordering or durability relaxation is allowed. Real-corpus screen 47564883774 passed on 25k/100k/1M/3.41M;
raw samples, report hashes and runner environment are retained. At 1M
and batch size 10,000, Heed random/sorted/raw cursor ns per lookup were
986.5/822.6/843.3 (headers), 1100.0/880.1/904.2 (moves),
1081.2/867.4/893.2 (summary). At 3.41M the corresponding values were
1642.8/1342.6/1404.2, 1601.7/1320.1/1359.5,
1618.1/1330.2/1369.3. Sorted Heed provides ~17–25% throughput gain
on these large batches, including sorting/scatter costs, and beats raw
sorted cursor at both largest corpus sizes. At 128 keys sorting often
costs time. Recommend a bounded, order-preserving Heed batch API
experiment in P0/P3, with batch-size threshold and snapshot semantics,
not raw cursor replacement. Three paired repetitions of 25k actual
table-row writes per arm at 128 records per synchronous transaction
show median commit share ~89–95% and no consistent raw-reserve win.
Heed APPEND can save work and footprint when strict unique increasing
keys are proven, but the 1M-derived write sample varies by table:
header 1.05x, moves 1.005x, summaries 0.985x versus Heed put. Do not
alter arbitrary mutation ordering or weaken sync. Consider it only
for monotonic fresh-table construction. All values verified. DUPFIXED/MULTIPLE, compiler LTO and PGO have not been
qualified as beneficial; do not change layout or build policy without
profile evidence.

## Safety / qualification boundary

Eighth defect (0008) is a fixed-size 256-byte checksum verifier stack
buffer overrun on valid larger checksum output. Independent ASan
repro confirmed in official 1.0.3, 1.0.4 and pinned mdb.master3.
Keep common-size stack buffer, allocate exact temporary size for
larger configured checksums, report ENOMEM, free after verification.
Thirty targeted checks (including expected official failures) and
837 full Linux operations with instrumented patched consumer passed.
Eight-patch six-platform ABI/interchange CI 47574092315/47574092286 passed (4,856 native and 3,456 interchange checks, 35 ABI values per host). The seven-patch evidence retains its exact
historical scope. Size narrowing and invalid page geometry are
separate unqualified input constraints; do not advertise arbitrary
checksum sizes or encryption support.


Independent C and Rust ABI values: 35 per platform, six platforms. Native
seven-patch CI 47563265369 (4,880 operations) and physical exchange
47563265331 (3,456). The latter covers 4/16 KiB checksums on/off with
official/patched producers; 1 KiB Windows checked remap is patched-only
for actual access, not a claim of original compatibility. Native matrix
tests repeated copy, durable edits and old snapshots; the physical
exchange matrix checks data-file transfers and reopened edits across
all 36 platform pairs. Actual ext4 ENOSPC recovery passed four arms
(private 32 MiB image). Process kill before/after synced commit does
not prove physical power-loss survival. Parent directory sync and
atomic publication still belong to the application publication protocol.
Encryption, malformed/untrusted arbitrary native files, external
mapping changes and all allocation failures are not qualified.

Rust local safety review: the native Env is !Send/!Sync by construction;
shared read-only owner has narrowly scoped Send/Sync, initializes DBI
before sharing, NOTLS and bounded admission. Snapshot and cursor lifetimes
tie mapped bytes to the owning transaction; cursor results are tied to
mutable cursor access. Unique environment, compatible external process,
normal mapping and no file replacement are unsafe constructor obligations,
not runtime guarantees. Validate ordinary DBI flags; never expose mutable
reserved storage; fill fully before return. Poison failed write batches,
drop aborts, commit consumes native transaction, map growth requires
exclusive idle owner, no shrinking. Forgotten transactions intentionally
quarantine/leak the native owner rather than close underneath a live
handle; unsafe constructor uniqueness remains in force. 1,024 seeded
transaction sequences against BTreeMap, exact ordered and point values,
rollbacks, append error, map-full/resize/reopen, four simultaneous readers
and four compile-fail cases pass locally. This is author self-review and
model-based randomized testing, not independent external safety certification. The subsequent local coverage-guided libFuzzer run passed 5,000 inputs (233 covered counters, 568 features); this local Rust-instrumented run did not use ASan. Further review identified a native resize
failure hazard: old view can be unmapped before new map fails. Wrapper
now quarantines the owner on native resize failure. A Linux child with
256 MiB virtual address ceiling forced real ENOMEM, rejected subsequent
read/write/resize, closed and reopened exact committed bytes. Windows
may retain a stale mapping address; research wrapper conservatively
leaks the native owner on failed resize there, requiring process restart
rather than risking an invalid unmap. Windows failure path is not
runtime-qualified. Five integration tests and four compile-fail tests
passed locally. Do not use the research API in untrusted file
parsing, production shared writable concurrency, or remapped borrowing.

## Patch and dependency maintenance

1. Record authoritative peeled release commit and complete source hashes.
   Preserve OpenLDAP license and native notices; Heed MIT and sys
   Apache-2.0 provenance are already recorded in vendor/PROVENANCE.md.
2. Keep independent patches under research/lmdb-runtime/patches, exact
   ordered SHA-256 in qualification reports. Re-run qualify.py
   --check-only; never automatically resolve failed hunks or rewrite
   upstream originals. Review removed/changed preimages and upstream fixes.
3. For a new version, build pristine official and candidate arms against
   matching generated headers, qualify native C/Rust ABI, six-platform
   checks, physical exchange, mixed-process locks and actual workload
   equivalence. Update the version guard only in a separate P0 change.
4. Default to static, pinned official source. External linkage was
   proven on Linux with exact header/native build and explicit static or
   shared selection. Do not fall back to arbitrary system LMDB. Coexistence
   requires explicit local symbol isolation; no cross-generation handles,
   same-file concurrent access, or arbitrary symbol interposition.
5. No permanent fork, package publication or upstream submission without
   owner approval. OpenLDAP forbids AI-generated contributions; do not
   submit them, including generated descriptions/tests. Heed issue #371
   remains open; its repo-specific contribution policy was not located.
   Seek maintainer clarification only with owner permission.

## P0 integration proposal

- Keep current native preview implementation and 4 KiB page default.
- Track official 1.0.4 separately (new mdb_txn_commit2 flags/semantics).
- Do not enable checksums or the experimental remap mode merely because
  corrected builds pass. Keep eight patches available for a future
  checksum/backup feature proposal with explicit adoption review.
- Continue to synchronize file-based compact copies at application level.
- Prefer established Heed3 with targeted optimizations and full workload
  regression gates; do not fork LMDB for a single-digit scan improvement.
- Review [DEFECTS.md](DEFECTS.md), exact raw reports in evidence/, and
  the OpenSpec remaining gates before any adoption or release.


## Decision closure and remaining optional qualification

For the currently intended checksum-free 4 KiB preview, the adoption
decision is complete: retain A and pursue targeted C only after a
specific workload improvement is established. B, D and E are not
recommended for production adoption. Do not maintain an independent
native performance distribution. An internal, versioned reliability
queue is justified for a future remap/checksum feature; it is not a
release candidate yet. No full hardware power-loss test, external
independent unsafe audit, completed six-platform
external-library distribution, arbitrary checksum-size validation or
exclusive native CPU/allocator attribution has been completed. These
remain explicit gates for adoption of the rejected/deferred optional
configurations, not claimed as passed. DUPFIXED/MULTIPLE and LTO/PGO
are deferred rather than modifying native internals without a measured
bottleneck. Existing source packaging and native ABI qualification
remain applicable to production. P0 should use this proposal, not
merge this research branch wholesale.

## Extended qualification after eight-patch acceptance

Eight-patch CI 47574092315/47574092286 and correctness 47574092280
passed. Retained raw evidence includes 4,856 native operations, 3,456
interchange operations, 210 cross-platform ABI values, 813 Linux CI
sanitized matrix operations, and the focused fault reports. Repeat
physical chess CI 47574092284 passed all four registered corpus sizes.
The earlier 4,880 count is specific to the seven-patch run, not a fixed
test count across different runner host page configurations.

The new isolated linkage_cross.py proves actual loaded-module identity
rather than only version numbers: four Linux arms pass official/patched,
static/shared ABI comparison and 57-row physical self-tests each. The
CMake external build and native image checks are registered for Linux,
macOS and Windows x86-64/ARM64. The final external-linkage workflow passed on both Linux and both macOS architectures; both Windows harness jobs failed. Complete external-library packaging remains deferred. No arbitrary
system-library fallback is supported or proposed.

A local libFuzzer run on the bounded Rust transaction model completed
5,000 executions without crash or mismatch, instrumenting Rust code
with LLVM coverage. The locked research-only fuzz crate has an
independent BTreeMap oracle, exact cursor/point verification, append
rejection, reserve writes, rollback and reopen. A pinned nightly CI
campaign adds native C and Rust ASan; the completed bounded campaign passed. Detailed additional evidence is retained internally.
This does not qualify arbitrary corrupted native files.

The Linux publication fixture passed 30 cases across official/patched
checksum-free copies and patched checksummed copies read by official
LMDB. Exclusive private staging, verification, file fsync, no-replace
hard-link publication, directory fsync and staging removal are tested
with eight process-kill boundaries, collision and normal completion.
The original source remains byte-identical. This validates process
visibility and no-overwrite behavior, not simulated or real power loss.
The POSIX same-filesystem hard-link example is a research protocol,
not an automatic production API change or Windows durability guarantee.


## Owner-accepted closeout (2026-12-06)

The owner accepts official LMDB, Heed3, 4 KiB portable database pages
and the native physical format. Retain the current checksum-free
normal mapping. No specialized replacement driver, permanent native
performance fork or custom physical database format will be adopted.
Maintain the reliability queue separately, internally pending owner
review and an appropriate upstream coordination process.

See openspec/changes/qualify-lmdb-runtime/HANDOFF.md for source-level
P0/P3 integration recommendations and version-maintenance gates.
The completed native and physical-interchange evidence supports the
exact tested candidate, not general experimental distribution approval.
The final extended workflow is not wholly green: Windows optional
external-linkage qualification remains incomplete. The bounded
sanitizer/model and publication jobs passed. Independent review,
hardware power-loss and optional deployment gates are deferred.
New detailed closeout evidence remains private on the development
host. This is the end of the research workstream, not authorization
to start another investigation or integrate the patch queue.
