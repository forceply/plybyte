# P6 adoption and integration decision — 2026-12-05

Scope: PlyByte's production 4 KiB, checksum-free, normal mapped official
LMDB 1.0.3, native sources d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402.
Do not change P0's production dependency graph from this research branch.

## Decision matrix

| Candidate | Evidence / risk | Decision |
| --- | --- | --- |
| A. Unmodified official LMDB + current Heed3 | Six-platform C/Rust ABI, prior installed-consumer and P0 native API qualification, normal mapping; upstream 1.0.4 exists but has different commit API | Adopt/retain current production baseline. Qualify 1.0.4 in a separate change before upgrading. |
| B. Official LMDB + minimum reliability patches | Seven isolated corrections, 4,880 native checks and 3,456 physical exchanges, Windows 1 KiB checked mapping repaired; changes primarily affect non-production remap/checksum paths | Maintain as reviewable research patch queue. Do not enable remap/checksums or switch production library by default. If a concrete feature requires them, qualify exact patch subset, deployment/publication and checksum policy. |
| C. Official LMDB + targeted Heed3 improvements | Byte-oriented Heed is already close to raw FFI; no new format/engine required. New application-level inlining arm registered | Preferred direction for proven application bottlenecks. Do not adopt speculative changes until paired end-to-end results warrant them. |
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
required. The first actual end-to-end tier is reported below.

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
The small gains do not justify a driver replacement. Rich and standard
end-to-end CI results are pending at time of this report.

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
keys; no ordering or durability relaxation is allowed. The real-corpus
screen runs against the physical tables, preserving source hashes and
verifying values. DUPFIXED/MULTIPLE, compiler LTO and PGO have not been
qualified as beneficial; do not change layout or build policy without
profile evidence.

## Safety / qualification boundary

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
model-based randomized testing, not independent external safety certification
or coverage-guided fuzzing. Do not use the research API in untrusted file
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
  corrected builds pass. Keep seven patches available for a future
  checksum/backup feature proposal with explicit adoption review.
- Continue to synchronize file-based compact copies at application level.
- Prefer established Heed3 with targeted optimizations and full workload
  regression gates; do not fork LMDB for a single-digit scan improvement.
- Review [DEFECTS.md](DEFECTS.md), exact raw reports in evidence/, and
  the OpenSpec remaining gates before any adoption or release.
