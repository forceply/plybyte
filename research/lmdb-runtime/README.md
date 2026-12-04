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

## Handoff to P0

Continue native developer preview with the existing official 1.0.3
checksum-free production configuration. Do not adopt the patches or the
driver yet. If checksummed operation is exposed later, require the explicit
checksum callback and verified backups. The three experimental reliability fixes merit
separate cross-platform qualification and an internal patch series. No
permanent fork, publication or upstream communication has been made.
See the OpenSpec tasks for pending crash/map/disk/reader exhaustion, true empty
environment, cross-platform portability, ABI, fuzzing, and chess workloads.
