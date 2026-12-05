# P6 native reliability inventory — 2026-12-05

Baseline: official LMDB 1.0.3, d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402.
Each numbered file in patches/ is independently reviewable against that
pristine source. Ordered application and SHA-256 checks are in qualify.py.
No format, lock layout or public C signature changes. All patches are
research only; PlyByte production remains 4 KiB, checksums/remap disabled.

## Authoritative upstream review

On December 5, git ls-remote on https://git.openldap.org/openldap/openldap.git
found the December 4 LMDB 1.0.4 release at
a2a8fb6c51ecbabae051ed2bf0c0230cc3bf9e5a. CHANGES identifies ITS#10655,
new mdb_txn_commit2(). The actual mdb.c diff concerns commit/prepare flags
and commit failure handling only. mdb.master remains 806bcc043f49f391e1177c46fdd4bbaa253ece47
(0.9.70, no checksum API); mdb.master3 remains 80d20016b3d1f6fb5ab6e8263b57a5cc86b0bbcb
(0.9.90 development snapshot, not release 1.0.3). Fresh authoritative
source hashes, exact diff, individual pristine patch applicability and
runtime checks are in evidence/upstream-refresh-20261205.json.
Every patch preimage still matches both 1.0.4 and mdb.master3. The
checksum-compaction defect reproduced on both. For remaining defects,
this is source-level evidence of unchanged relevant code, not a full
native repro or qualification of either newer source. Older releases
1.0.0–1.0.2 have not been individually runtime-qualified; do not infer
their precise affected range. 0.9.37 lacks the checksum/remap feature
set; generic copy durability claims need separate review.

## 0001 — Compact checksum marker loss

- Confirmed versions: 1.0.3, 1.0.4 and pinned mdb.master3.
- Root: mdb_env_copyfd1 creates compacted metadata but omits checksum
  length marker at end of page zero. Successful copy is unreadable
  with the configured checksum callback (MDB_BAD_CHECKSUM).
- Minimal independent original C reproducer:
  benchmarks/lmdb-qualification/checksum_repro.c; original and proposed
  evidence under benchmarks/lmdb-qualification/evidence/standalone-checksum.
  Alternatively checksum_matrix create then copy (compact=1) then verify
  at page=4096, checksum=1, count=64, gen=0.
- Correction: preserve checksum length exactly as native fresh metadata
  initialization does. Regression: qualify.py original/marker/patched
  matrix, interchange.py repeated compaction and durable edits.
- Compatibility: repairs standard native metadata; no private marker.
  Original library reads corrected files with correct callback.
- Severity: high availability/data-recovery impact for checksummed
  backups; not reached by current checksum-free production.

## 0002 — Ordinary remapped-copy offset

- Confirmed 1.0.3; same code in 1.0.4 and pinned mdb.master3.
- Root: copyfd0 starts mapping after two database pages, which need
  not be aligned to the host mapping granularity.
- Repro: checksum_matrix create/ordinary copy at page=1024 on Linux
  (actual OS page 4096); 4 KiB database pages on Windows also need
  64 KiB-aligned views. Native failure EINVAL/Windows 487.
- Correction: align actual offset down, map requested length plus
  prefix, write only logical bytes and unmap actual view. Read real
  Windows allocation granularity or POSIX page size.
- Regression: qualify.py and cross-platform physical copies.
- Severity: high for diagnostic/remapped backup; current normal mapping
  not affected. No file or lock change.

## 0003 — Direct I/O with unaligned compact overflow buffers

- Confirmed 1.0.3 on ext4 and Linux ARM64 CI; relevant code unchanged
  in 1.0.4 and mdb.master3.
- Root: remapped compact traversal produces malloc-backed overflow
  storage, incompatible with output opened for unbuffered/direct I/O.
- Repro: checksum_matrix create/copy compact, page=4096, checksum=1,
  count=256 on direct-I/O-supporting filesystem; ext4 evidence
  linux-ext4.json and initial run 47354047487.
- Correction: buffered copy output when remapping/checksum/encryption
  requires it; Windows write-through retained. Normal output retains
  native optimization. Patch 0005 separately strengthens sync.
- Regression: qualify.py, native interchange and sanitizer cases.
- Severity: high for compact diagnostic backups, not production
  normal mapping. Encryption path is not fully qualified.

## 0004 — Compact overflow ownership leak

- Confirmed on 1.0.3 with preceding copy fixes; underlying allocation
  and writer cleanup still match 1.0.4 and mdb.master3.
- Root: malloc-backed overflow memory handed from traversal to writer
  is not freed on checksum-only output; borrowed mmap tails must
  never be freed. Initial LSan: 1,449,984 bytes in 81 allocations.
- Repro/regression: sanitize.py (before-ownership versus complete
  series), evidence/linux-asan-ownership.json.
- Correction: track ownership per handed-off buffer, free owned
  memory on success/error, clear state, preserve borrowed pointers.
- Severity: high resource exhaustion risk on long checked backups,
  not current normal mapped copies. Encryption and exhaustive malloc
  fault injection remain unqualified.

## 0005 — Path backup synchronization (durability hardening)

- 1.0.3 path copy lacks explicit output file sync; same in 1.0.4
  and mdb.master3. Native docs do not promise power-loss durability
  of a returned backup; treat this as strengthening, not proof of
  an upstream contract violation.
- Root: close can report success with buffered writes still pending.
  Especially relevant after 0003.
- Repro/regression: backup_sync.c / backup_sync.py wraps fsync and
  fdatasync; inject deferred EIO, verify path-based error propagation
  and no forced sync for caller-owned descriptors/pipes. 32 cases.
- Correction: native MDB_FDATASYNC on successful path copy, before
  close. Caller-owned copyfd contract untouched.
- Severity: high for publication where caller incorrectly assumes
  durability. Current PlyByte must continue application-level file
  and directory sync plus atomic publication even with this patch.
  Real power loss has not been qualified.

## 0006 — Failed reader admission remap-cache leak

- Confirmed on official 1.0.3 under LSan; same allocation and failure
  cleanup code in 1.0.4 and mdb.master3.
- Root: top-level read begin allocates remap list (128 KiB on tested
  x86-64), then frees txn only when admission fails.
- Repro: reader_leak.py; checksummed reader-limit saturates slots and
  requests one more. Official control leaks; patched does not.
- Correction: free top-level owned cache on failed begin, not nested
  borrowed cache or preallocated writer transaction.
- Regression: 12 focused cases, full patched-arm ASan/LSan matrix.
- Severity: moderate/high on overloaded remap environments; not
  exercised by normal production mapping. No API/layout change.

## 0007 — Small-page remap view alignment

- Confirmed original 1.0.3 on Windows x86-64 and ARM64 with 1 KiB
  checksummed pages: error 1132; source preimage unchanged on 1.0.4
  and mdb.master3. 4/16 KiB configurations qualify independently.
- Root: fixed 16 logical pages per cache chunk, 16 KiB offsets with
  1 KiB database pages, violating actual Windows allocation granularity.
  Simply increasing chunk size breaks the 16-bit checksum-use mask.
- Repro: checksum_matrix create/verify page=1024, checksum=1,
  count=256. Previous qualification explicitly excluded this
  configuration in controls.
- Correction: retain 16 logical pages, query actual granularity once
  per environment before any database-page override, align map offset
  down and length up by prefix; shift logical pointer, reverse offset
  when unmapping all cache views. Only opaque in-process env state
  grows; metadata, page structures, lock structures unchanged.
- Regression: qualify.py now requires patched read, ordinary/compact
  backup, durable edit, repeated compact and exact verify from all
  producers while preserving specific negative control error.
  Linux patched-arm ASan matrix and both Windows architectures passed.
  Native run 47563265369: 4,880 checks, including six positive
  small-page patched reads and twelve expected original-control
  alignment failures; full patched copy/edit/recompact regressions pass.
  Physical run 47563265331: 3,456 checks on 4/16 KiB files.
- Severity: moderate for small-page remapped interoperability;
  low for default 4 KiB checksum-free production. Do not change default.

## 0008 — Checksum verification scratch-buffer overflow

- Confirmed versions: 1.0.3, 1.0.4 and pinned mdb.master3 (fresh
  authoritative source hashes and ASan evidence in
  evidence/upstream-checksum-size-20261205.json). Older affected
  releases have not been individually verified.
- Root: mdb_page_chk_checksum declares char sumbuf[256] but passes
  the configured checksum size to the caller callback and memcmp.
  A valid 257-byte checksum on a 4 KiB page writes beyond the stack
  allocation. The native setter accepts it; create/commit succeeds.
- Minimal reproducer: checksum_size.c, create and read a 4 KiB
  checksummed 3,000-byte value at checksum size 257 under ASan.
  The original 256-byte boundary passes; 257-byte read reports
  stack-buffer-overflow in mdb_page_chk_checksum.
- Correction: 0008 keeps the common-size stack storage, uses exactly
  sized malloc scratch for larger configured checksums, returns ENOMEM
  on allocation failure and frees temporary storage on either match or
  mismatch. Does not change native metadata, callback ABI, layout or
  lockfile. Existing valid larger-checksum files become readable by
  the corrected verifier; original readers remain unsafe for them.
- Regression: checksum_size.py covers 4/256/257/512/1024 bytes and
  official/patched producers, 30 tests including original negative
  controls; Linux full patched-arm ASan matrix 837 checks passes.
  Eight-patch six-platform ABI/interchange qualification passed: 47574092315/47574092286, 4,856/3,456 checks. The large checksum targeted regression is Linux ASan; the ordinary cross-platform matrix uses 4-byte checksums.
- Severity: high memory-safety issue for explicitly configured large
  checksums, unreachable by current checksum-free production. This
  patch does not validate arbitrary invalid checksum geometry, integer
  narrowing at setter, or encryption; do not expose these as supported.
  No upstream submission has been made.

## Contribution boundaries

OpenLDAP: https://openldap.org/devel/contributing.html explicitly
requires no AI-generated content in a submission (ITS#10474).
No submission or maintainer contact is authorized.
Heed issue https://github.com/meilisearch/heed/issues/371 is still open
(API verified 2026-12-05); Heed has no repository-specific CONTRIBUTING.md
or community-profile contributing file at review time. Its inherited
PR template is under meilisearch/.github. Do not extrapolate the
Meilisearch main repository policy into permission to submit to Heed.
Request explicit maintainer clarification before any AI-assisted
contribution, and owner authorization before any contact or release.
