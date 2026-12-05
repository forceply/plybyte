# P6 research closeout — P0/P3 handoff

Owner decision accepted 2026-12-06. This research workstream is concluded
for the current developer preview. No production dependency change,
additional defect discovery, external disclosure, release or fork is
authorized. Do not merge the research branch wholesale.

## Production decision

Retain the pinned official LMDB 1.0.3 source at
d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402, Heed3, checksum-free normal
mapping and portable 4 KiB database pages. Preserve the official
physical format and canonical PlyByte logical representation. Maintain
the independently reviewable reliability queue internally, pending
owner review and an appropriate upstream coordination process.
Do not adopt a specialized replacement driver, a permanent performance
fork or a custom physical format.

The decision is supported by paired application measurements at
c81c4dedd1945e85d659e8c34d4a099ef73eea25, workflow 47564410054:
25k, 100k and 1M games, equal record/result signatures, database sizes
and durable operation settings. At 1M, baseline/inline/direct-byte
random retrieval was 8.054/8.050/8.522 ms per 1,024 records; sequential
record scan 3.018/2.974/2.997 s; advanced fragment 1.663/1.661/1.673 s.
Exact lookup and opening aggregate gains were only a few percent.
Import and index construction were single-stage samples, not stable
speedup claims. The direct arm retained Heed transaction ownership.
The independent 3.41M physical-access screen does not establish
end-to-end driver superiority.

## Actionable P0/P3 integration queue

Source references below are to the research checkout at
831a9c5e3b3f62ad99ae6047743d8044c3bfd94f unless a measurement commit
is specified. Reconcile symbols with current P0/P3 before editing.
These are integration recommendations, not production changes.

| Priority / owner | Source and evidence | Recommended next action |
| --- | --- | --- |
| P0/P3 — ordered retrieval | research/lmdb-runtime/driver/src/bin/batch_screen.rs: process, lookup, run; evidence/chess-driver-47564883774/{standard,scale}/batch.jsonl | Prototype ordered bulk retrieval using existing Heed read snapshot, not raw FFI. Batch 10,000: ~1.20–1.25x at 1M and ~1.21–1.22x at 3.41M across headers, moves, summaries. Total includes sorting/scattering; exact values verified. |
| P0 — threshold and ordering | batch_screen.rs: process sorts (key, original_index) and scatters to original output position; run uses 128, 1,024, 10,000 requests | Preserve duplicates, missing results, order and snapshot consistency. Start with unsorted small requests; benchmark adaptive crossover using real caller workloads. No qualified universal threshold exists; 128 often regresses, 1,024 is mixed. Bound scratch memory, cancellation latency and batch sizes. |
| P0 — append | batch_screen.rs: write, verify_write, run; same actual-table evidence | Use existing Heed PutFlags::APPEND only for fresh ordinary tables with proven monotonic unique keys. Do not apply to arbitrary edits or postings with different ordering contracts. Identical 128-record durable batches and full readback. At 1M-derived sample, Heed append versus put: headers ~1.05x, moves ~1.005x, summaries ~0.985x. Commit dominates ~89–95%; no general reserve-write win. |
| P3 — header projection | crates/plybyte-native/src/compact_record.rs: header_identity; unified_api.rs: fragment_execute, decode_header; native_header_identity_projection test | Reuse fixed ID/ply projection where eligibility proves full facts are unnecessary. Measure on actual query mix; never bypass record-kind, metadata, terminal or variation semantics. 1M profiled fragment used zero projections and ~355 ms header stage: opportunity, not an established improvement. |
| P3 — replay avoidance | unified_api.rs: fragment_execute, borrowed_moves, fragment_prefix, SummaryMode; crates/plybyte-index-lab/src/advanced.rs: visit_mainline_bytes, prefers_direct_replay; tests/advanced_prefix.rs | Reuse existing summary pruning, terminal evidence, prefix proofs and canonical moves2 borrowed replay. Baseline profile ~838 ms replay, ~176 ms summary filter, ~159 ms summary fetch. Test selectivity, windows, null moves, Chess960, persistence and variations against semantic oracle. No further speedup claimed from this handoff. |
| P0/P3 — index construction | unified_api.rs: set_indexes, rebuild_indexes, change_indexes; mutable::apply; workflow_compare.py and workflow_probe.rs | Profile staged exact construction and posting generation. At 1M baseline exact stage 820.5 s versus advanced 42.8 s and metadata 17.2 s. Existing private-generation/bounded batch mechanisms must preserve cancellation, digest, atomic publication and durable recovery. Ordered fresh-table builds or bounded sorted posting runs are hypotheses, not measured application gains. |
| P0 — selective Heed | research/lmdb-runtime/workflow_compare.py: configure; vendor/heed3/src/databases/database.rs | Prefer public safe byte-oriented Heed operations. Inline-only arm did not materially improve 1M random/fragment performance; do not carry speculative inlining or direct FFI into production without independent paired benefit and safety review. |

The physical batch screen hashes full values in separate correctness
passes; timed marker reads are not full record decoding. Require
end-to-end validation before claiming gains for user workflows.
Preserve GigaChess, moves2, semantic contracts and durability.

## Version maintenance

Official LMDB 1.0.4, released 2026-12-04, was reviewed at peeled
a2a8fb6c51ecbabae051ed2bf0c0230cc3bf9e5a. It introduces
mdb_txn_commit2 and associated commit handling changes. Source review
is not production qualification. P0 may open a separate ordinary
dependency-upgrade change: verify official tag/source hashes and
license notices; regenerate matching Rust bindings; review transaction
commit/error behavior; run six-platform ABI, official-to-official
file/lock interoperability and native lifecycle tests; rerun API,
import, query, index, durable mutation, compaction and recovery
acceptance on the existing public corpus. Keep 4 KiB and existing
durability; compare against pinned 1.0.3. Do not automatically rebase
or adopt the internal patch queue as part of that upgrade.

## Acceptance status and deferred gates

The already retained eight-patch native and physical interchange
matrices passed on all six supported hosts (4,856 and 3,456 operations;
35 C/Rust ABI comparisons per host). These are suite-level passes for
the exact 1.0.3 candidate and tested configurations, not blanket
release acceptance of every experimental feature. The earlier
Windows small-page native qualification is independent of the optional
external-linkage experiment. No new configuration is approved.

The final extended workflow completed with four successful Linux/macOS
platforms (both architectures, four linkage arms each) and two failed
Windows linkage-harness jobs. The Windows path-identity check requires
future qualification if external linking is ever requested. The
attempted follow-up harness adjustment was not qualified and has
been preserved privately, not included in the accepted branch.
The bounded fuzz and process-publication jobs passed; neither is an
external independent audit or a real power-loss test. New detailed
reports, the offline consistency audit and the incomplete local
experiment are retained in a permission-restricted owner-controlled
archive on the development host. Previously committed research remains
unchanged. Do not treat the public research history as confidential.

Independent safety review, actual power-loss qualification, complete
external-library distribution (including Windows), exclusive CPU and
allocation profiling, and broader experimental feature qualification
are deferred or not applicable to the accepted preview. The owner has
accepted the production decision, not the experimental distribution.
Do not mark these gates as passed or archive an OpenSpec change as
fully qualified when acceptance criteria remain open. No research
branch merge, external report, upstream contribution, package release
or new fork. Any future coordination requires owner authorization and
compliance with the relevant upstream contribution policy.
