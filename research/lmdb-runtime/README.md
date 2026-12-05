# P6: LMDB runtime and driver research

Independent research only; base 7c2629fd0aeaf02dc3d22226b1a1ba09b838d1c2.
The production workspace and vendored source remain unchanged. Official LMDB
1.0.3 commit d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402, source hashes and
OpenLDAP Public License 2.8 are retained in benchmarks/lmdb-qualification.
Heed3 MIT and native sys Apache-2.0 manifest/license provenance is in
vendor/PROVENANCE.md. Do not submit AI-generated contributions upstream.

## Reproduce

```sh
python3 research/lmdb-runtime/qualify.py --check-only --output /tmp/p6-check.json
python3 research/lmdb-runtime/qualify.py --output /tmp/p6-native.json
cargo build --release --locked --manifest-path research/lmdb-runtime/driver/Cargo.toml
# Use a new disposable path; remove only these test files afterward.
research/lmdb-runtime/driver/target/release/plybyte-lmdb-driver-experiment /tmp/p6-new-records 25000
```

CMake/MSVC supported by the harness; Linux can fall back to cc. Rust build
requires libclang and matching built-in headers. The driver benchmark uses
nine rotating paired runs, 100k deterministic random lookups each, complete
ordered scans, identical 96-byte synthetic values, durable sorted append and
a rollback check. Use 25000, 100000 and 1000000 for the three sizes. It is not
a chess corpus or cold-cache benchmark. No database layout change.

## Current evidence (Linux x86-64, 2026-12-04)

- Original release and current authoritative mdb.master3 (80d20016) reproduce
  the checksum compact-copy marker loss and MDB_BAD_CHECKSUM on reopen.
- Patch 0001 preserves page-zero marker; verify original-to-patched and
  patched-to-original with correct callback, records, duplicate values,
  overflow, repeated compaction and durable edits.
- Patch 0002 fixes an independently reproduced ordinary remapped copy failure
  on 1024-byte database pages with Linux 4096-byte OS pages. Original copy
  returns EINVAL; patched copy verifies. Windows allocation granularity and
  Apple larger OS pages are explicit hypotheses pending CI.
- Patch 0003 addresses a separate failure in compact copying: malloc-backed
  overflow buffers are not guaranteed to meet direct-I/O alignment. Linux ARM
  CI failed in all earlier arms. The defect also reproduces on aiserver ext4,
  unlike its tmpfs. This candidate uses buffered output for remapped/checksum/
  encrypted environments, retaining Windows write-through and normal copy
  behavior for standard environments. It is a reliability fallback, not a
  performance optimization; encryption and FD-copy API still need separate
  testing. Buffered POSIX output is not proof of power-loss durability; an
  explicit file sync and safe publication protocol must be qualified. No fix is claimed for overflow buffer lifetime/leak concerns.
- Expanded tmpfs suite (first two patches): 757 checks, zero unexpected outcomes, including official /
  patched processes sharing a lockfile and verifying old reader snapshots.
  Ext4 suite (all three patches): 733 checks, zero unexpected outcomes, with
  four expected direct-output failures in the older controls and all 36
  copy operations by the fully patched arm succeeding. The smaller count
  reflects dependent steps skipped after the expected control failures.
- Incorrect same-size callbacks and deliberate page corruption fail on
  access. Open without callback succeeds; this is not verification. Preserve
  explicit application integrity policy; do not reinterpret upstream behavior.
- P0 existing bindings evidence: Heed dev 0.9.70 opens sequential official
  0.9.37 data, but simultaneous access fails MDB_VERSION_MISMATCH both ways.
  Existing Heed3-official control succeeds in the tested mixed-access case.
  P0's vendored official 1.0.3 sys uses generated headers and local path
  selection, avoiding hidden workspace patches; keep it until a maintained
  official release distribution is qualified.
- Synthetic microbenchmarks (median ns, lookup / scan per record):

| Rows | Heed typed | Heed bytes | Specialized |
|---:|---:|---:|---:|
| 25000 | 276.80 / 21.10 | 254.95 / 17.71 | 251.54 / 14.80 |
| 100000 | 360.44 / 23.63 | 344.77 / 21.62 | 342.18 / 19.48 |
| 1000000 | 608.73 / 26.53 | 590.19 / 24.47 | 582.91 / 21.35 |

Raw evidence is under evidence/. Driver results include nine samples per arm;
benchmark host was shared and RAM-backed fixture is warm-oriented. No
end-to-end chess performance or broad driver safety claim. At 1M rows direct
lookup improves only 1.25% latency versus byte-oriented Heed; the scan improves
12.75% latency. Prioritize borrowed byte/cursor scanning before a general
driver replacement. Do not recommend an engine-level performance fork on
these results.

## Continuation (2026-12-05)

The revised six-platform run [47541179381](https://github.com/itshak/plybyte/actions/runs/47541179381)
completed green: 4,778 recorded checks, zero unexpected failures, and
a green focused sanitizer and driver job. Windows records explicitly
unsupported 1 KiB checksummed configurations rather than claiming they
are portable. This run did not interchange files between platforms.

Previous cross-platform run [47354047487](https://github.com/itshak/plybyte/actions/runs/47354047487):
Linux x64/ARM64, macOS x64/ARM64 and driver passed. Windows x64/ARM64 failed
for 1 KiB checksummed page reads: fixed 16-page remap chunks violate the
64 KiB Windows offset granularity (error 1132). This is an actual upstream
read-path limitation, not repaired by the copy-specific patches. The
harness retains a negative probe and explicitly records unsupported
configurations instead of claiming those cases are portable. 4/16 KiB
are the relevant supported targets; old Windows ordinary-copy error 487
was misclassified due to diagnostic capitalization. P0's existing Clippy
fix (2388b05) is cherry-picked to the isolated branch; no production branch
edits.

Patch 0004 separately tracks the ownership of allocated compact-copy
overflow buffers versus borrowed mmap tails, freeing owned buffers when
the writer returns a buffer even on copy errors. ASan/LSan on the first
three patches measured 1,449,984 leaked bytes in 81 allocations from
mdb_env_cwalk. After 0004, 7 focused sanitizer checks pass, including the
expected control leak, successful copy/reopen and error-output tests.
Full encryption, memory-allocation fault injection and sanitizer
qualification remain open. The fourth patch changes internal transient
copy state only, not persistent file or lock layouts.

Expanded Linux tmpfs lifecycle suite: 837 checks, zero unexpected
outcomes. Both official/patched directions with checksums on/off:
reader exhaustion and slot reuse, forced process termination before
and after a synced commit, map-full rollback followed by map resize,
true empty database copies, /dev/full output ENOSPC and closed-pipe
EPIPE. This is not a machine power-loss simulation or a full filesystem
ENOSPC during a transaction. See evidence/linux-lifecycle-ownership.json
and evidence/linux-asan-ownership.json. No local system packages installed.

## Actual chess-table driver qualification

P6 now exposes a small isolated Rust driver library plus separate synthetic
and physical chess-table benchmark binaries. The normal-mapping restriction
remains; environment opening is unsafe and requires exclusive ownership and
verified format. Reserved writes initialize every value without exposing
native memory; deletion, dropped writes and panic-unwound writes are tested.
The chess_scan harness compares the actual production Heed Bytes path with
the direct cursor/get path on the same read-only 4 KiB native database.
Every table key/value is SHA-256 checked outside timing; nine alternating
paired runs perform identical complete physical scans and 100k deterministic
random retrieval attempts, retaining counts, byte totals, hit counts and
timings. The benchmark reads headers, canonical moves and fragment-summary
tables. The registered 25k, 100k and 1M public chess corpora are built via the
existing native CLI and verified manifest; the database hash and public API
results must be unchanged by the read-only comparison. Local self-test passed
on a synthetic three-table fixture. Actual corpus measurements completed in run 47541807099; raw samples
and environment metadata are retained in evidence/chess-driver-47541807099.
All three corpora passed full-table hashes and unchanged public API results.
Sequential scan speedups (headers/moves/summary) were 1.165/1.148/1.130x
at 25k, 1.182/1.154/1.140x at 100k, and 1.113/1.066/1.060x at 1M.
Random lookup was 0.972–0.998x of Heed across all nine cases. Therefore
retain Heed for general-purpose access; no alternate-driver adoption. Full exact/advanced query, mutation and opening performance
with an alternate driver remain open.

## Physical interchange

The six-platform CI now includes an independent producer/consumer matrix.
Each producer creates 12 verified native files across 4/16 KiB pages,
checksums on/off, original/patched writers, and patched compact copies
of official files. The consumer verifies file size/hash and byte-exact
records in both arms, checks that read-only operations preserve the file,
then performs two durable edits (official, patched) with both arms
reopening after each. Only data files and test executables are transferred;
each consumer creates its own lock files. Upstream and patch hashes and
licenses accompany every producer. The local harness self-test completed
576 access/edit checks with one Linux producer under six labels; this
validates the harness, not six-platform interoperability. Initial run 47542000477 had six successful producers and two successful
ARM64 consumers (1,152 operations). Four other consumers stopped before
testing due to a CI artifact glob that included earlier consumer reports.
The corrected artifact prefix rerun [47556084217](https://github.com/itshak/plybyte/actions/runs/47556084217)
passed all six producers and all six consumers. The 3,456 exact operation
records are retained compressed, with SHA-256 and counts, under
evidence/interchange-47556084217. This qualifies the four-patch series,
not subsequent changes.

## Backup synchronization and Rust safety continuation

Patch 0005 adds the existing platform-specific data synchronization
primitive to path-owned backup output, after successful copying and
before close. This addresses the deferred-I/O risk of patch 0003's
buffered copy. Linux link-wrapped fsync/fdatasync tests verify successful
sync and propagation of injected EIO with checksums on/off and compact/
ordinary modes, without imposing a sync on the caller-owned descriptor
API (which supports pipes). All 32 tests pass, as does the local 837
operation matrix with all five patches. This is NOT power-loss survival,
atomic publication, parent-directory durability, or actual transaction
filesystem exhaustion evidence.

The driver adds a separate shared read-only environment with a DBI
committed before sharing, NOTLS native transactions, 1–16 application
reader admission limit, reader slot reuse, and thread-bound snapshots.
The exclusive environment rejects subsequent transactions after a
deliberately forgotten transaction; both wrappers leak the native owner
rather than closing it under a forgotten transaction. The unsafe
constructor still requires unique environment ownership (including
aliases), compatible external processes, no external resize or file
replacement, checksum-free normal mapping and official format. Tests
cover four simultaneous readers, admission failure, slot reuse, panic
unwinding, child-process forgotten-write recovery, and four compile-fail
lifetime/thread constraints. Local release tests passed; independent
safety review and public CI are still required. This is a research wrapper,
not a recommended production dependency.

## Five-patch qualification and external linkage

The full five-patch series passed native run 47556549080 (4,778 checks)
and physical interchange run 47556549283 (3,456 checks). The driver,
backup synchronization and correctness jobs passed. Complete raw native
and interchange evidence is retained as compressed JSON with SHA-256
manifests. Repeated actual corpus run 47556549039 also passed; 1M table
scan speedups were 1.086/1.048/1.085x, with random lookup ratios
1.001/0.997/1.004x. The 3.41M public scale tier is now registered in CI.

The Linux transaction fault experiment injects ENOSPC into the first,
second or third dirty-page write during commit, with checksums on/off,
for official and patched engines. All 12 cases return ENOSPC, reopen
with the old exact committed payload and entry count, then successfully
commit and reopen a durable retry. This is controlled I/O injection,
not real filesystem exhaustion or machine power loss.

The isolated external-link experiment compiles pinned official and
patched libraries as static archives and shared ELF libraries, and
compares 35 C/Rust ABI layout/constant/version values and 88 exported
mdb_* symbols. All four Cargo link arms passed the ABI comparison and
three-table physical self-test; ldd confirms actual dynamic versus
static selection. The build script modification is applied exclusively
to a disposable copy of the existing vendor tree. It is not a proposed
production configuration interface: an externally supplied binary must
have verified source, exact header/ABI, compile options, linkage and
runtime identity. No arbitrary system liblmdb fallback is acceptable.

Linux coexistence experiment: separate official 0.9.37 and 1.0.3 shared
libraries, explicit RTLD_LOCAL handles, -Bsymbolic internal binding,
separate disposable database files, both load orders, 128 durable
writes and 128 verified reads. This does not qualify arbitrary
global symbol mixing, simultaneous access to one file by different
generations, other platforms, or cross-library handle transfer.
Existing P0 installed-consumer and local registry rehearsals remain
the packaging baseline. No publishing or upstream submission.

## Full patched-arm sanitizer matrix and reader admission ownership

The extended CI run 47560946159 passed the six native hosts, driver,
focused sanitizers, backup sync, injected transaction I/O faults,
external static/shared linkage and isolated coexistence. General
correctness run 47560946146 also passed. CI reports are retained in
evidence/extended-47560946159.

A new full-matrix Linux ASan/LSan mode uncovered a 131,072-byte allocation
leak in the top-level read transaction begin failure path when the
reader table is full and remap/checksum support is active. The sixth
candidate patch releases the top-level read transaction's own remap
cache on failed begin, without releasing a nested transaction's
borrowed parent cache or the preallocated write transaction.
The independent official-versus-patched reader-limit control passes
12 checks, including the expected original leak. The full 837-operation
matrix with the six-patch consumer instrumented passes all checks
(339 patched-consumer operations). Original/marker controls remain
uninstrumented in that matrix; the targeted sanitizer regressions
retain their original negative controls. No blanket sanitizer
cleanliness claim for uninstrumented controls.

A new cross-platform ABI job compares the 35 C/patched-C/generated-Rust
layout, alignment, constant, and version values independently on each
native platform. A separate Ubuntu CI job uses a dedicated 32 MiB
loop-mounted ext4 image to test actual filesystem capacity exhaustion
during an uncommitted transaction, reopening the old exact snapshot and
recovering after freeing the filler file. The harness rejects ordinary
directories and unbounded or non-ext4 filesystems. Local native
create/verify/retry smoke and mount-guard checks passed; actual
capacity exhaustion must be verified by the CI job. It is intentionally
not run against the development host filesystem.

The six-patch native and interchange matrices must be rerun. The
already-qualified five-patch evidence remains valid for that exact
series. No patch adoption or public package release is authorized.

## Finalization: sixth-patch evidence and upstream 1.0.4

All six-patch jobs passed (47561801530, 47561801547, 47561801569):
4,778 native checks, 3,456 interchange operations, 35 ABI values on
each native platform, and four real ext4 capacity-exhaustion/recovery
cases (128 KiB free before failed transaction). Raw evidence is
retained. The 3,410,497-game physical table benchmark completed
(47560946207) with full table hashes and public results unchanged.
Raw scan speedups 1.100/1.083/1.055x, lookup 0.992/0.992/0.997x.
The seven-patch Linux sanitizer matrix passes. Windows 1 KiB remap
qualification passed on both architectures; 4,880 native and 3,456
physical interchange operations passed (47563265369, 47563265331). See [DEFECTS.md](DEFECTS.md) for
individual correction/repro/severity and exact source status, including
newly discovered official 1.0.4 (December 4 release). No automatic
version upgrade; qualify separately with P0.

## Application-level comparison and driver review

The three-arm workflow harness copies sources into disposable CI storage,
retains the official 1.0.3 native engine and uses identical semantic
implementation and release settings. Baseline Heed3, inlining-only Heed,
and direct byte-table get/put specialization (retaining Heed owner and
index/range/cursor machinery) run through import, staged index build,
complete record scanning, random retrieval, exact/fragment/opening,
durable header updates, four old-reader snapshots across a writer and
compaction. Native fragment diagnostics are separately profiled; all
semantic hashes must agree. Local two-game baseline/direct smoke passed.
The 25k three-arm smoke tier passed (47564410054), with identical
semantic signatures and modest timing differences; rich and standard
tiers are pending. The driver now also checks ordinary
DBI flags, poisons failed batches and supports exclusive map growth;
1,024 seeded model transactions and all eight release/lifetime tests pass.
See [ADOPTION.md](ADOPTION.md) for the A–E decision and handoff.

## Batch locality and insertion screening

The isolated `batch_screen` probe compares five ordered/random lookup
arms (128/1024/10000 keys per batch), five ordinary/append/reserve write
arms, includes sorting and output scatter costs, and verifies values
and order outside timing. The 100k synthetic self-test passed 93 report
rows (see `evidence/linux-batch-synthetic.jsonl`). 10k sorted cursor
lookup was 1.66x random Heed, sorted Heed was 1.20x, and Heed append was
1.51x ordinary Heed insertion. Raw append and reserve did not improve on
Heed append. Small sorting batches regressed. The public physical chess
workflow now runs this additional screen on the actual imported tables;
no real-table or end-to-end speedup is asserted before collecting CI.

## Handoff to P0

Continue native developer preview with the existing official 1.0.3
checksum-free production configuration. Do not adopt the patches or the
driver yet. If checksummed operation is exposed later, require the explicit
checksum callback and verified backups. The five earlier experimental reliability fixes passed their current
compatibility matrices; the sixth passed the focused and full patched-arm
Linux sanitizer checks. All remain research candidates. No
permanent fork, publication or upstream communication has been made.
See the OpenSpec tasks for remaining actual power-loss and publication tests,
external linkage across platforms, fuzzing, full chess workflows, optimization
screens and independent safety review.


### Final paired evidence and eighth candidate

All 25k/100k/1M application workflow arms passed (47564410054), and
the physical batch screen passed through 3.41M games (47564883774).
See ADOPTION.md for tables, stage attribution, ordered batching results
and definitive A–E recommendation. Eighth independent checksum verifier
correction passes 30 focused ASan cases and 837 full patched-arm Linux
checks; exact 1.0.4/master3 negative controls reproduced. See DEFECTS.md.
Driver resize-failure quarantine passed the Linux real mmap ENOMEM child
test; Windows failure behavior is conservatively quarantined and not
runtime-qualified. Full eight-patch CI is required before calling that
series cross-platform qualified.


### Eight-patch acceptance and extended safety gates

Native CI 47574092315 (4,856 checks), physical exchange 47574092286
(3,456), repeated real chess 47574092284 and correctness 47574092280
passed; all qualification reports are retained. New research-only
coverage-guided transaction fuzzer passed 5,000 local inputs. A
30-case Linux publication process-crash test and four native-module
verified external linkage arms passed locally. Extended CI registers
C/Rust ASan fuzzing and six-platform external static/shared linkage.
See ADOPTION.md for exact boundaries; hardware power loss and independent
external review remain unqualified. No production dependency changes.
