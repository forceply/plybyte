# Practical native 0.2.x checkpoint

The 0.1.0 source and archives remain the accepted baseline. Official
LMDB 1.0.3 and Heed3 unchanged; the 1.0.4 experiment is separate.

## Ordered headers (06a5090, run 47581863174)
Both corpora preserve exact result ordering, duplicates and logical
values. Public owned-header gains are modest (1–4% at larger sizes);
256 sorting is roughly 3% slower. Adopt a conservative 1024 threshold
within a bounded 1024-header streaming window, still requiring
qualification. The raw P6 gain is not an end-to-end speedup claim.
Raw paired samples: benchmarks/lmdb-qualification/evidence/header-batches-47581863174.

## Borrowed variation and capability API
ReadSnapshot::visit_variations visits alternative move-word slices
in preorder. The transient path is a sequence of move/alternative
index pairs matching the existing Hit variation identity. Words are
transaction-bound; annotations remain owned. The native API checks
cancellation and structural decode bounds. No public raw pointers or
unsafe borrowed data across language/GUI boundaries.

NativeDatabase::capabilities reports actual snapshot, format revision,
read/write mode, enabled indexes, opening-cache coverage, runtime and
local configured admission/map limits. Advanced search support does
not require persistent summaries. Limits are per handle, not global
available capacity; no online map resize or borrowed annotation promise.

These additions are intended for P7's application evaluation; no
private application source or data in public CI. Synchronous per-commit
progress can be dispatched on application workers. Language transport
parity and asynchronous progress remain outstanding. No publication.

## Language transport parity
The same native implementation now backs JSON operations capabilities,
headers (bounded ordered IDs, duplicates retained), and lines (mainline
plus optional branch paths/words). Foreign language results are owned
copies, not mapped views. The line projection caps total move words at
one million and branches at ten thousand. Native capability reporting
and transport capability reporting deliberately differ: the JSON API
does not expose transaction-bound views or per-batch progress callbacks.
The installed Python/Node tests compare nested branch paths against
the complete owned record and verify limits, readonly mode and order.

## Durable mutation receipts (P7 issue #7)

Rust applications may call `commit_idempotent(expected, MutationKey([u8; 16]),
mutations, cancel)` and recover the result using
`ReadSnapshot::mutation_receipt(key)`. Generate a unique random key and
persist it before submission. The receipt and mutation share the native
transaction. Retrying the identical original snapshot and ordered mutation
batch with the same key returns the original allocated IDs and snapshot
without a generation increment; changed payload or expected snapshot
returns Conflict. The receipt snapshot is historical, not necessarily the
current database generation. Admission/cancellation can still prevent a
retry; read-only recovery does not require writer admission.

Receipts are optional versioned records within the existing metadata table,
not a new named database or a change to chess records. They are retained
indefinitely in this experimental implementation, including native compact
copies; logical PGN/JSONL export does not copy them. Application keys are
scoped to the database lineage, not to separately writable forks. Use the
same original request representation for retry; serialization/hash stability
across future experimental versions is not yet guaranteed. No receipt
pruning or foreign-language transport is claimed. Cross-version and
process-kill qualification remain outstanding. Do not change P7's accepted
dependency pin before coordination and qualification.

The independent process-termination regression now launches the Rust
integration-test executable as a separate writer, waits for a marker
that contains no receipt data, terminates the writer after the native
commit and before normal handle close, then checks receipt recovery,
record integrity and duplicate-free retry from fresh handles. This
tests process death after commit, not machine power loss or process
death inside the transaction. CI qualification is still required.

Publication rehearsal at 8e3c8ee (47586877584) passed all 13 jobs:
six platform package builds and external installs, assembly, and six
final npm tarball installations. The release remains owner-gated;
repeat package qualification on the final selected source revision.

Additional native durability regressions use a deliberately bounded 2 MiB
map to force an actual MDB_MAP_FULL error after valid insertions, verify
unchanged generation/records and absent receipt after rollback and reopen,
then prove that the next small commit reuses the unallocated ID. A pinned
reader regression verifies that records and receipts become visible
together only in a fresh snapshot, not in the retained reader. The
isolated runtime workflow now executes the durable tests under official
1.0.3 before substitution and under 1.0.4 afterward. This is map
exhaustion, not filesystem exhaustion; both runtime results are pending.

The isolated two-runtime CI additionally builds the public multiprocess
helper under each pristine LMDB version, then runs retained readers,
concurrent query readers and a writer of the other version in both
directions on each of the six platforms. The trace checks stable old
snapshots, stale-generation rejection, cancellation, cached versus
fallback opening statistics, final verification and compaction. The
fixture is deliberately tiny; this is a mixed-runtime coordination
regression, not a representative performance measurement.

## Qualification gate at 967f667
Correctness 47588949676 (8/8), preview consumers 47588949668 (6/6),
sustained Linux workflow 47588949741 (2/2) passed. Language projections
at 8e3c8ee passed 47586877595 (19/19). Isolated runtime run 47588949683
passed Linux/macOS producers but failed on both Windows architectures
during mixed-version concurrent access. Retain 1.0.3 and prohibit
mixed native versions on a live database. Same-version Windows
multiprocess safety is not established by this result. A separate
control matrix tests both same-version pairs and both mixed directions,
retaining every result without masking failures. Sequential physical
interchange is a different qualification. See retained failure evidence.

## Consolidation and adoption evidence
P3 search source 84e6964 merged in d1c4b18; correctness 47590562736 passed
8/8. Adaptive opening selection b901a5d independently passed correctness
47589860702, merged in 6418f40. Native ownership guard e5116c2 is a
containment candidate, not a runtime correction. The same-version
Windows controls (47590251345) failed all eight platform/pair combinations.
Keep 1.0.3; do not claim Windows live multiprocess support. The public
Windows guard cannot coordinate older or raw LMDB binaries; applications
must route all access through the qualified single owner.

The staged-index experiment aa89baa passed correctness 47589583173 and
paired benchmark 47589583252 on both corpora. The 25k summary/exact/metadata/
reference speedups were 1.008/1.002/1.011/1.004; the 100k rich speedups were
1.048/1.004/0.992/1.040. Summary compacted size fell from 15,286,272 to
15,065,088 bytes and from 168,398,848 to 167,616,512 bytes respectively.
Exact-only footprint was unchanged. This is one paired sample per stage,
not a stable distribution. The exact-index speedup is negligible, and the
combined benefit is small. Retain the experiment without adopting it into
the consolidated candidate; no stronger claim from these measurements.

## Qualified consolidated practical improvements
Correctness 47592717282 passed 8/8 at 475896f; native consumers
47592462989 passed all six at 58cc8cd; the subsequent native source is
identical (benchmark lint correction only). Installed language bindings
47592462992 passed, including durable receipts and adaptive selection.
Sequential legacy compatibility and filesystem exhaustion passed
47592843895; no power-loss or arbitrary-version fingerprint claim.

Adaptive cache 47592462990: 25k median full rebuild -> reuse (ms),
retain 734.807 -> 0.832, drop 734.115 -> 0.881, add 733.497 -> 679.287,
replace 702.127 -> 678.136. 100k: retain 8144.397 -> 1.557,
drop 8139.391 -> 1.797, add 8143.086 -> 7649.976,
replace 7866.752 -> 7620.800. Three paired samples per case; every
selected position and scope/occurrence aggregate hash matched.
These are reconfiguration times, not ordinary query latency speedups.

Official 1.0.4 remains rejected for adoption pending a genuinely safe
runtime qualification; no additional native defect investigation or
upstream patches are within this assignment. Sequential interchange
previously qualified, but Windows same-version controls invalidate a
live independent-process guarantee for either version. Single owner
per Windows public database path is the conservative 0.2 boundary.

Frequency-selected opening depth and encoded byte budget remain
separate at 14c6e10; no adoption without source-specific correctness
and measured real-trace results. npm lossless helper is additive, not a
stable language ABI; owner-gated package rehearsal required.

## Selective secondary metadata: completed experiment, not adopted

Research daa867f; paired 47595111260 (2/2), correctness 47595111225 (8/8).
Full vs player-name/duplicate-only secondary physical bytes:
25k 12,652,544 -> 4,222,976; rich 100k 52,281,344 -> 17,137,664.
Complete compacted database 25k 23,109,632 -> 14,680,064;
100k 202,272,768 -> 167,129,088. Complete ordered membership,
first-page and logical-record hashes matched every control.
100k player query median 16.843 -> 18.038 ms, Elo 9.593 -> 84.101 ms,
ECO 26.262 -> 86.917 ms, mixed OR 22.410 -> 94.262 ms.
The broad event/site fixtures match all records, so they do not establish
selective-event/site acceleration costs. The year-range query has no
matches in the rich corpus; full-index early rejection is valuable.
Retain full secondary coverage and Compact fallback, rather than adopt
a narrower incompatible schema. No million-game size extrapolation
claimed as measurement. Evidence retained under selective-metadata-47595111260.

## Final distribution and consumer checkpoint

At a289b03, correctness 47594286538 (8/8), six external native consumers
47594286570 (6/6) and publication rehearsal 47594286514 (14/14) passed.
The installed npm package handles actual stored entity IDs through the
full u64 range, cross-language receipt APIs remain native. The exact
artifact source remains a289b03; documentation commits do not change it.
No registry write or release creation. Further publication requires
owner approval and the approved release configuration.

Shared native reconciliation is separate at 3b7d0c6, after resolving six
merge conflicts against a289b03. Compatibility passed on both tracks
in 47595405792; paired timing and revised full correctness remain open.
Keep the original breaking CBVault and PlyByte drafts unmerged.

## Frequency-selected opening acceleration: qualified research

14c6e10 correctness 47593654331 (8/8); paired 47593654454 (2/2).
Exact aggregates matched across unaccelerated, fixed 101-key and
frequency-selected 1024-key arms, all 25 trace positions, four
scope/occurrence modes and three samples per mode. Cached coverage
36% -> 92%. Sum of per-query median times (100 queries):
25k 33.174 s uncached / 22.216 s fixed / 2.816 s frequent;
rich 100k 325.543 s / 217.909 s / 27.745 s.
Relative to uncached, frequent selection improved the trace 11.78x
and 11.73x. Construction time fixed -> frequent: 0.554 -> 0.838 s,
6.265 -> 7.934 s. Actual encoded frequent payload 430,680 and
833,137 bytes, below configured 2 MiB. Physical meta table
102,400 -> 774,144 bytes (25k), 249,856 -> 1,581,056 (100k).
The cache budget covers encoded key/value payload only; page
overhead, temporary build allocations and physical file growth
are separate. Peak process RSS 59,700 and 315,028 KiB across
the complete arms. This fixed trace is not a user telemetry study.
Frequency selection is deterministic bounded heavy-hitter ranking,
not exact corpus top-K. Full-game aggregation, variation semantics
and exact uncached/filtered fallback remain authoritative.

Retain the separately qualified frequency experiment for coordinated
application evaluation rather than change the already qualified
release bundle or default index preset. Future integration must
requalify six installed platforms, bindings and compatibility with
older writers; no automatic policy or selection based on private
user data. This completes the requested strategy investigation,
not adoption of an unreviewed additional persistent policy.

## Shared native convergence: reconciled qualification

3b7d0c6 correctness 47595553235 (8/8) and paired native convergence
47595553619 (5/5). Earlier 0bd4d22 paired 47595405792 (5/5) is
independent confirmation. Both compatibility tracks, same-file
25k native queries at one/four workers, independent CBVault occurrence
oracle and shared metadata fixtures passed. For 40 native paired
rows each (full and counted-page results), median candidate/base
latency ratio 1.0071 at one worker and 0.9909 at four. Individual
worst observed ratios 1.232 (rare counted page, one worker) and
1.641 (analysis-only counted page, four workers), not a global
no-regression result. The previous run showed 1.0361/0.9913.
Preserve the new native shared API branch and existing PRs as
experiments. No stable common API or broad convergence at 0.2;
defer full arbitrary Boolean metadata/missing operators, common
sorting/cursors and capability/error unification to the coordinated
0.3 maturity stage. Do not merge breaking changes. The exact
ordinary release candidate remains a289b03, independently verified
21-file release bundle recorded in practical-native-02-candidate.json.

## Owner-accepted practical native milestone

Owner accepted df0364b and a289b03. Final runtime/receipt qualification
47596336509 passed 7/7; associated correctness 47596336484 passed 8/8.
All six receipt-enabled revision pairs tested both sequential retry
directions and verified persisted outcomes. Complete evidence under
final-runtime-47596336509. LMDB 1.0.4 offers no compelling paired
benefit; both Linux filesystem-exhaustion tests passed, and Windows
multiprocess limitations remain. Retain 1.0.3. See runtime-decision,
comparison, P7 handoff and release/final-owner-approval.md for the
consolidated milestone record. No native changes after accepted
a289b03. P0 practical implementation/qualification is complete;
downstream P7 application acceptance and public release authorization
are separate. Shared convergence remains experimental and frequency
selection remains unadopted.

## Focused shared-native convergence regression closure

Experimental source 137c59aaf1c69fe0e6e5593af213a2e6a724ce61:
correctness 47597752992 passed 8/8; convergence 47597753043 passed
5/5. Eight prior slow/control cases, two result sizes, one/four
workers, 21 alternated samples per configuration, independent
membership/occurrence identities and equal replay counters. All
32 configuration medians are within 10% of baseline or faster.
The 10% criterion is a descriptive engineering screening threshold,
not a statistical guarantee or permanent API acceptance contract.

| Worker count | Median candidate/base | Worst candidate/base |
|---:|---:|---:|
| 1 | 0.9939 | 1.0751 (metadata-result, counted page) |
| 4 | 0.9720 | 1.0465 (metadata-selective, full IDs) |

Empty analysis-only counted page (no typed fact rows, exact negative
eligibility proof): one worker 99.6 -> 11.5 us; four workers
290.9 -> 12.7 us. All original independent occurrence identities
match; cancellation and positive typed-analysis fixtures qualified.
Earlier 1.641x outlier is not reproduced. Nonempty previously slow
cases show at most 7.5% median slowdown in this focused screen.
CBVault independent same-corpus screen (10 rows, 21 samples each):
shared after median ratio 1.0059, worst 1.0140; shared active-lane
median 0.9240, worst 0.9470. This evidence covers the exact pinned
experimental CBVault revisions, not current main or arbitrary datasets.

This closes the measured meaningful regressions targeted in the
owner's practical-native follow-up. Keep shared native convergence
separate for 0.3 review; do not claim universal no-regression,
production adoption or stable common query ABI. Preserve the earlier
full 40-row-per-worker matrix, and repeat the broader corpus/feature
coverage at the planned adoption gate, including rich annotated
and nonempty typed analysis workloads. No additional work on
storage-engine selection. Frequency-selected opening acceleration
remains experimentally qualified but unadopted. P0's accepted
practical source and qualified 21-file distribution remain a289b03.
Evidence: convergence-focused-47597753043.
