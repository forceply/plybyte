# Draft upstream review request — not submitted

## Official-release support for heed3

Request a maintained sys release pinned to upstream LMDB 1.0.3 (d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402), rather than development 0.9.90 source. Preserve C license and notices, reproducible generated bindings, explicit native version provenance, data and lock ABI checks, and expose supported page-size/integrity APIs. Consider unique links metadata after compatibility review. Normal Cargo consumers must not need a workspace patch or installed native library. Lab evidence: 47232409078 private sparse registry (not crates.io), 47227401499 typed/raw native checks. No publication or upstream submission authorized.

## LMDB 1.0.3 compact-copy checksum regression

Using pristine official release, create 4096-byte pages, register a deterministic four-byte CRC32C callback via mdb_env_set_checksum before open, write fixture, close/reopen with callback, call mdb_env_copy2 with MDB_CP_COMPACT, reopen output with same callback. Expected verified compact image; actual return success from copy then MDB_BAD_CHECKSUM on open. Page-0 checksum-size marker is 4 in original and ordinary Linux backup, 0 in compact output. Investigate mdb_env_copyfd1 constructing fresh metadata pages via mdb_env_init_meta0, unlike initial metadata write; mdb_env_copythr skips metadata pages. Evidence and reproducible probes: evidence/local-crc32c-copy-regression/report.json, native_probe.c, checksum_screen.py and representative.py. No upstream source edited. Also investigate ordinary backup with CRC32C on larger representative fixtures: macOS ARM64 returns EINVAL, Windows x64 487 invalid address (47233271014 producer jobs). These are separate regressions; do not generalize to all backup operations. Missing callback may open checksummed data, so application needs explicit mode checks.

Suggested test: checksum on/off and compact/noncompact, 4/16 KiB database page sizes with 4/16 KiB OS pages, read-only reopen with callback, write and corruption detection, both producer/consumer directions; assert marker and all logical rows. Do not patch bytes in published files. Upstream review and owner approval required before any public report or submission.

## Standalone verified reproduction (2026-12-04)

Run from benchmarks/lmdb-qualification in an empty temporary directory; original source is pinned by upstream.json.

```sh
cc -O2 -Iupstream/1.0.3 checksum_repro.c upstream/1.0.3/mdb.c upstream/1.0.3/midl.c upstream/1.0.3/module.c -lpthread -ldl -o /tmp/lmdb-repro
mkdir /tmp/lmdb-repro-fixture
/tmp/lmdb-repro /tmp/lmdb-repro-fixture/db /tmp/lmdb-repro-fixture/compact /tmp/lmdb-repro-fixture/backup
```

Original result compact_rc=0, compact_verify=-30778, compact_marker=0. An isolated scratch build applying evidence/standalone-checksum/proposed.patch produces compact_verify=0, compact_marker=4. This is a minimal proposal, not an adopted library patch. Both builds permit opening without the callback. Larger backup portability remains unresolved.
