# LMDB upstream and native dependency qualification

## Official upstream
Authoritative tags in https://gitlab.com/openldap/openldap/-/tags:
0.9.37 ff3f48f7ba57ed482567ed23b0019c5eabada293 and 1.0.3
d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402 (release date 2026-10-21,
announcement 2026-10-22). GitHub LMDB mirror lagged these releases during
inspection. Pin actual file SHA-256 and compile mdb.c, midl.c, plus module.c
for 1.0.3. Do not use a development branch as a release proxy.
Release sources:
- https://lists.openldap.org/hyperkitty/list/openldap-announce@openldap.org/message/MSP2EKP6PXJ7RQVGQQYLDT5VM3DX32FH/
- https://lists.openldap.org/hyperkitty/list/openldap-announce@openldap.org/message/SQXNESGPEN5SS3JAPGTQA66QGISPHYYO/
- https://gitlab.com/openldap/openldap/-/blob/d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402/libraries/liblmdb/upgrading.doc
- Original architectural discussion https://www.openldap.org/pub/hyc/20111010LDAPCon-MDB.html

## Mechanisms inspected in the official C code
MDB_page / MDB_page_header, MDB_node, MDB_db and MDB_meta describe B+ tree
branch/leaf/subpage/overflow records. MDB_DUPSORT supports nested duplicate
trees/subpages; DUPFIXED supports equal-width duplicates, cursor GET_MULTIPLE
and insertion MDB_MULTIPLE. Values outside the usable leaf space use overflow
pages. Shorter keys and small values improve page occupancy; huge hot posting
lists can incur overflow copying on edits, even when only one occurrence changes.
Native page counts and depth are reported per named DB by mdb_stat. Logical
byte order is our choice, native page headers and lock structures are not.

mdb_page_touch / mdb_page_alloc implement copy-on-write and reclaim old pages.
mdb_find_oldest checks active reader transaction IDs; a pinned old snapshot
prevents reuse of pages retired after it. mdb_reader_check detects dead readers.
Keep read transactions bounded, return owned bytes to language boundaries,
use cursor continuations rather than holding a snapshot while a UI waits.
One writer is enough for an authoritative service if writes are queued and
batch imports don't monopolize interactive edits. Avoid separately opened
environment handles in the same process, honor DBI-open transaction lifetime
and do not move an ordinary TLS transaction between threads.

mdb_env_sync and mdb_env_write_meta synchronize dirty data and then publish
a new meta page (alternating by txn ID); previous snapshot remains available.
The 0.9 implementation uses OS-specific synchronization (F_FULLFSYNC on
macOS). Mac/BSD use POSIX semaphores, Linux normally pthread process-shared
mutexes, Windows its native mutexes. This is why lock files must never be
distributed; data interchange is distinct from live lock interoperability.
Flags NOSYNC/NOMETASYNC/WRITEMAP/MAPASYNC/NOLOCK are not used for default
qualification. NORDAHEAD is an optional measured read policy, not a durability
optimization. No physical power-cut claim from process termination.

mdb_env_read_header validates magic/version; source constants:
official 0.9.37 MDB_DATA_VERSION=1, MDB_LOCK_VERSION=1, MDB_MAXKEYSIZE=511;
official 1.0.3 data=3, lock=2, dynamic key limit. The official 1.0
mdb_env_set_pagesize requires power-of-two, >=256 and <=MAX_PAGESIZE before
open. MAX_PAGESIZE depends on compile-time PAGEBASE; test actual acceptance
and size. Local 64-bit Linux accepted 4/16/64 KiB; 4 KiB max key 1978,
16 KiB max key 8122, 64 KiB max key 32698. Key/duplicate limit is not
arbitrary value capacity. Use endian-stable byte keys. 32-bit/big-endian
are not qualified; OS page size is only one compatibility dimension.

1.0 changes physical page headers, including transaction ID. Official
upgrading.doc and lmdb.h confirm configurable page size, dynamic max key,
nested read transactions under a writer, two-phase commit, page checksums/
encryption callback APIs, incremental backup dump/load. New capabilities
are not automatically enabled, not all crypto supplied by base library,
and not evidence of cross-platform interchange. 0.9/1.0 cannot directly
interchange. Official migration mdb_dump (old) + mdb_load (new); PlyByte
logical export/rebuild also possible. Both versions maintained in October;
no asserted long-term maintenance guarantee. 1.0.3 and 0.9.37 include
DUPSORT page-adjustment/alignment fixes; use current releases, not 1.0.0.

## Rust native package evidence
Cargo.lock before qualification used heed 0.22.1 / lmdb-master-sys 0.2.6.
Crates.io latest checked: heed and heed3 0.23.1, both sys 0.2.6.
bindings-provenance.json records package hashes, packaging git SHA, C hashes
and native submodule Git SHAs. lmdb-master-sys source is development version
0.9.70 (data=1, lock=2), lmdb-master3-sys source 0.9.90 (data=3, lock=2).
heed issue https://github.com/meilisearch/heed/issues/371 accurately identifies
different lock version on official 0.9. Do not infer that equal data-version
integer means compatibility. heed3 0.23.0 tar archive had no library source;
0.23.1 has source, still depends on sys 0.2.6. Both wrappers are MIT; sys
crates declare Apache-2.0, but bundled LMDB C sources are OpenLDAP Public
License (inspect exact LICENSE hash), which requires preserving notices and
including license text when redistributing. Permissive usage is plausible
for MIT PlyByte and commercial applications; this is engineering license
assessment, not legal certification. Full transitives, wheel/npm notice
bundles, symbols, cross-platform native builds and known advisories remain
gates. Pristine pinned upstream C source snapshots (with original LICENSE) are retained for reproducibility and to avoid GitLab HTTP 429. No C code modifications or permanent fork.

Use separate official C probes and typed/raw Rust probes for exact source
comparisons. For maintained binding integration, first test upstream
configuration/patchable sys package with official release (rather than
maintaining custom FFI). ABI/API additions, source build settings and lock
compatibility must be proved; do not simply swap .c files and assume safety.

## Distribution/lifecycle proposal (not frozen)
NOSUBDIR uses a single authoritative file with transient -lock companion.
Read-only access on a writable directory may create/change lock only. A
read-only filesystem behaves differently from an unwritable directory.
Use generation-unique filename and manifest, build/fsync/verify before
publication, keep old file while mapped; retire after last reader and
safe platform checks. No in-place truncate/replace. On Windows open handles
can block deletion; separately qualify replace and reclamation.
Canonical logical transport remains backup/interchange control if physical
interchange fails. A small versioned external manifest includes source ID,
schema, engine generation, page size, hashes and content count. No final
extension selected; ".pbtest" only for disposable lab files.

## Next optimization focus
LMDB native sorted loading, fixed duplicates or compressed posting lists
are independent of choice of game layout. A key improvement is to avoid
rewriting unchanged moves/annotations for metadata edits. Compact sealed
list + mutable adaptive blocks is a hypothesis, not an approved dual
schema. Use P3 exact/partial/pattern semantics and cached numeric projections
above LMDB, P2 compressed annotations and immutable metadata results as
controls. Persist only rebuildable derived structures with explicit
generation markers. No second pager, WAL or authoritative storage.
