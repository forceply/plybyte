# PlyByte native storage qualification — ADRs (architecture provisionally approved; physical format not frozen)

Date: 2026-12-04. Scope: public experimental branch, no format freeze, stable release, upstream submission or BlindBase migration. Evidence: `benchmarks/lmdb-qualification/evidence/` and the referenced CI runs.

## ADR-001: Single official native engine and 4 KiB format

**Proposed:** official LMDB 1.0.3, pristine upstream release d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402, source hashes in upstream.json, explicit 4096-byte pages, 64-bit little-endian targets, one environment with named databases, ordinary durable transactions. All secondary indexes updated in the same native write transaction. No custom WAL/pager. Writable and sealed are operating profiles of one schema, not separate storage engines. Retain SQLite, packed, redb, DuckDB and P3 controls in research.
**Evidence:** 108 synthetic producer/consumer/return cases per direction across six platforms and three configurations; official 100k integrated 12/12 paired tests (47229161520 rich). Common position first page + total 48.43 us vs unified SQLite 141.68 us. Native lifecycle/fault suite 47227401499. The rich unified experiment uses a sealed P3 index and monolithic PBX2, not the final transactional schema.
**Alternatives:** unified SQLite is smaller in the current integrated experiment and established; split packed+index is smaller too, but introduces coordination between stores. Official 0.9.37 has an incompatible data format and locking mismatch with the bundled 0.9.70. Final selection still requires full million-game and adaptive mutation/query parity, representative portability, packaging, growth and storage validation. No format IDs allocated.

## ADR-002: Official native dependency distributed through normal Cargo resolution

**Proposed:** upstream official-release support in lmdb-master3-sys/heed3, pin audited versions and exact release hashes; verify native version, page size, data/lock format and source provenance in every binary. Standalone heed3 0.23.1 and integrated heed3 0.22.1 have distinct successful lab evidence. Never rely on the workspace patch being inherited by downstream users. Cargo only reads patches at the root: https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html .
**Evidence:** external consumer via private sparse registry, real packaged crates and registry-only dependencies, no paths/patch/Git/system library; CI 47232409078. This proves a hypothetical upstream sys release path, not an existing crates.io release. Source generation and ABI remain explicit.
**Alternatives:** upstream configurable supported native linking, or a separately maintained narrow sys crate with upstream wrapper support. Do not fork high-level heed permanently; do not publish experimental sys or PlyByte crates without approval. See UPSTREAM-REVIEW-DRAFT.md.

## ADR-003: Split records and one adaptive exact-position index

**Proposed:** use normalized entity dictionaries, compact game headers, binary moves2, sparse annotations and full variation tree, shared IDs. Explicit endian/length bounds; index generation bound to content generation. Compare lossless front-coded rare blocks with P3 singleton fingerprint + exact replay verification and bounded hot segments. No probabilistic false positives or false negatives; variations/next moves/filter semantics must match independent oracle.
**Evidence:** 100k split-list compacted 377.410 MB; 340.414 MB position postings (90.2%), 16.507 headers, 17.007 moves, 3.469 annotations. 5,698,267 / 5,825,667 distinct positions are singleton. Integrated official sealed hybrid 248.807 MB vs SQLite 190.386 MB and split packed+LMDB 198.442 MB (uncompacted, mainline workload). Initial adaptive dup8 473.85 MB not an acceptable final answer. Front-coded bounded blocks (64 rare keys, 8 occurrence threshold, 1024 hot segment) pass local boundary edits, promotions and rollback; hosted footprint still pending. Preserve hot cached aggregates and metadata projection where measured beneficial. Full representative fixture includes annotations, variations, entities, metadata and aggregates but dictionary-backed headers and complete production query planner still need integration.
**Gate:** same codec and mutation trace on writable/sealed, full oracle equality for all query classes, no unrelated posting writes on header/annotation-only edits, bounded write amplification, explicit physical byte counts before/after compaction.

## ADR-004: Integrity policy, fail closed

**Proposed:** retain official 1.0.3 as candidate; native checksums OFF for initial qualification baseline, not an approved permanent default. Optional future CRC32C (Castagnoli, 4 little-endian bytes, test vector 123456789 => e3069283). Manifest declares integrity mode; reject absent/mismatched mode before exposing data. Hash sealed file at publication/transfer and validate semantic format. Keep recoverable backups, not just hashes. No page modification hacks.
**Evidence:** pristine 1.0.3 compact-copy returns success but loses page-0 checksum size marker and fails reopen (MDB_BAD_CHECKSUM). Ordinary backup works on small Linux fixture, but representative native backup fails macOS ARM64 (EINVAL) and Windows x64 (487 invalid address). Missing callback can silently open checksummed small fixture. Preserve regressions; do not call closed-environment byte copy a live backup. Until upstream repair + performance + portability pass, block checksummed compact publication; verified exclusive copy or logical rebuild are candidate fallbacks only.
**Gate:** verify read/write/backup/compact/corruption cases across all platforms, complete metadata and position query timings, utility interoperability, enforced mode mismatch rejection. Submit draft upstream report only after approval.

## ADR-005: Generation publication

**Proposed:** generation-specific immutable data file, optional tiny external publication manifest with source ID, schema, engine/page/integrity mode, digest and content count. Verify and flush candidate; atomically replace manifest; keep old generation until leases drain and deletion is safe. Never overwrite or truncate mapped files. In ordinary writable use one authoritative NOSUBDIR file and transient lock. A sealed read-only file can be opened lockless only when immutability is guaranteed externally. Raw file copying requires exclusive closed environment.
**Evidence:** checksum-free synthetic six-platform publication CI 47232409111, including process-kill before and after pointer update, pinned old reader, verified restore. Windows file flush corrected. Not proof of hardware power-loss durability or final checksum compatibility.

## ADR-006: Admission and capacity

**Proposed:** bound reader count, queue, native transaction age, retained growth and max batch reservation; cooperative cancellation and restartable generation-bound cursors. Never hold a GUI/analysis session's transaction for its entire lifetime. Resize only with a coordinated barrier; handle MAP_RESIZED/MAP_FULL with bounded retry or explicit error. Monitor file growth, oldest reader age, queue depth and compactable pages.
**Evidence:** native pinned reader grows a small DB 68 KiB -> 3764 KiB across 200 edits; reuse after releasing. Runtime gate prototype has bounded FIFO, lease cancellation, write growth reservation, exclusive resize and deterministic tests. It is not wired to all native calls and only coordinates callers sharing that gate. Multi-process policy and actual upper-bound allocation validation remain required.

## Footprint comparison (100k, decimal MB)

| Candidate | Physical bytes | Scope |
|---|---:|---|
| Official LMDB split-list compacted | 377409536 | Mainline exact postings; no complete metadata index |
| Official unified LMDB + P3 | 248807424 | Mainline integrated, uncompact |
| Unified SQLite + P3 | 190386176 | Same integrated workload, uncompact |
| Packed + persistent LMDB P3 | 198441864 | Same integrated workload, scratch total |
| P2 packed | 57190163 | Game/metadata storage, not equivalent position indexing |
| CBH native fixture members | 90725119 | Complete native member set, annotated; not oracle-equivalent index measurement |
| 2CBH native fixture members | 180637855 | Complete native member set, annotated; not oracle-equivalent index measurement |

CBH/2CBH numbers sum published native manifest member bytes grouped by extension. Do not infer relative indexing efficiency from them. BlindBase BBRB+BBP requires same public corpus, exact index options and oracle digest; private benchmark only, no source or licensed Mega data in public evidence. En Croissant publicly advertises exact/partial position searches (https://github.com/franciscoBSalgueiro/en-croissant); no measured same-corpus result established. P3 standalone 1M streamed persistent index: 1.2735 GB (index only), 55.54M distinct keys, 54.30M singletons, 1.75 GB scratch. Not full database. Linear estimates: 100k integrated official 248.8 MB => ~24.9 GB / 10M, split-list 377.4 MB => ~37.7 GB / 10M; neither is a measured 10M result. Large-corpus distribution and compaction may be nonlinear.

## Packaging and licensing

The Python wheel and npm tarball probe installs into clean consumers and exchanges valid fixture headers in both directions. Unix native exports inspected where tools permit. Both Windows builds also completed interchange before a UTF-8 metadata reporting error; correction in 8fde30c. This is not full shared chess API coverage; native symbol collision against unrelated packages, Windows export-table audit, older Linux compatibility and wheel ABI/platform matrix remain gates. Cargo metadata reports 123 resolved packages in each archived Unix build, all with license declarations. MIT/Apache/BSD/ISC/Unicode/Unlicense choices appear; original LMDB C is OpenLDAP Public License 2.8, independent of sys crate's Apache declaration. Preserve original upstream LICENSE and copyright notices in source and binary distributions, audit all transitive licenses including build/runtime artifacts, archive actual wheel/npm notice contents and produce release SBOM. No legal certification or publication.

## Production roadmap / exit criteria

1. Finish current public CI: 1M official integrated, 100k adaptive layout comparisons, checksum screen, six-platform annotated representative interchange, package metadata correction. Retain failure traces. Investigate native backup bug without altering upstream source.
2. Freeze logical contracts only after exact oracle parity; implement split-record + normalized dictionary + final mutable P3/rare-hot index in one native transaction, with rollback, incremental index/aggregate maintenance and no unrelated writes. Measure full header/game/position/filter/opening/variation workloads plus durable edits. Run same-corpus CBVault, P2, P3 and private BlindBase controls.
3. Scale beyond 1M using pinned public CC0 corpus, streaming/external sort and explicit runner disk/memory/map/scratch budgets. Existing verified native scale corpus is 3,410,497 games; do not claim 5–10M without acquiring additional legally reusable unique records and verifying identities. First run focused finalist controls rather than rebuilding every engine for every sample. Record warm and cold I/O separately, actual page faults/RSS, bytes before/after compaction, build and update amplification.
4. Complete native release strategy with upstream review, real registry-only production dependency graph, cross-platform package install and full chess API interchange. Full licenses/notice/SBOM, runtime provenance, fail-closed integrity policy, representative generation publication and safe multi-process runtime admission. Add hardware power-loss testing if available.
5. Owner reviews all gates and ADRs. Only then approve format identifiers, production implementation and releases. No BlindBase migration as part of this qualification.

Outstanding items are qualification gates, not deferred by owner choice. Pending CI is not a passed test.

## Follow-up checkpoint

The standalone native checksum repro verifies the isolated proposed marker correction, with original and corrected outputs archived; no upstream source modified. Header-only Python/npm package matrix passed all six platforms (47234225778). New 128-bit SHA-256-derived singleton candidate mode still requires exact replay. Frequency bands are counted by full exact key and material phase, and index key/value bytes are recorded by namespace. Existing 1M P3 index measured 54,296,771 singleton positions / 55,542,529 unique positions (97.76%). This is not a unified official-native measurement. A bounded split-record native API now passes its local bundled-LMDB conformance test, using a single native transaction for game changes and a full P3 index rebuild; not the final incremental mutable implementation. The full-chess package and multi-parameter filtered query workflows require hosted qualification.

## Official million-game integrated result — accepted benchmark evidence

CI 47229161520 passed rich and standard; standard artifact archived in `benchmarks/lmdb-qualification/evidence/official-integrated-standard-47229161520/`. Revision 10fb8396448ea0905a0e716e2d8752570beb1fda, official runtime 1.0.3, verified canonical SHA-256 dfd9776b7bd00daa69af68601f31ca3259a058b30437411ed678eaca4a47031a, 1,000,000 games and 66,636,922 mainline plies. All six comparisons, five paired repetitions each, match semantic and timed digests. Warm single-thread first page + exact total: unified SQLite median-of-medians 127.540 us vs official LMDB 31.141 us (median paired speedup 4.074x); split packed 99.939 us vs official 32.622 us (3.050x). Filtered opening: SQLite 60.672 ms vs official 57.667 ms (1.050x); split packed 61.956 ms vs official 61.722 ms (1.008x); bundled native 0.9.70 vs official 1.0.3 paired ratios 0.995x common and 1.008x filtered. No new optimization performance claim.

| Implementation | Physical bytes | Game bytes before index (where available) |
|---|---:|---:|
| Split packed + P3 (total scratch) | 1781323664 | — |
| Unified SQLite + P3 | 1904877568 | 725581824 |
| Bundled LMDB 0.9.70 + P3 | 2202202112 | 948490240 |
| Official LMDB 1.0.3 + P3 | 2272034816 | 954146816 |

Official unified footprint is 19.3% above SQLite; 55,542,529 distinct positions, 54,296,771 singletons, 1,024,831,485 logical index KV bytes including 65,473,277 sidecar bytes. The physical before/after difference is 1,317,888,000 bytes, not a separately measured compacted index file. Maximum observed harness RSS 2,097,204 KiB, elapsed matrix 57m50.63s; these are whole-matrix measurements, not backend-specific cold I/O results. The 1M baseline gate now passes; final mutable index, 3.41M tier, cold I/O, competitor parity and optimized filtered timings remain open.

The first frequency matrix 47236282860 failed; corrected codec/report revision b5cb6cb has a new run 47237078345. Do not report unmeasured frequency bands or fingerprint winners. Representative portability 47234376299 and correctness at earlier revisions remain failed; job log retrieval intermittently returns HTTP 502. Full-chess bindings and professional-filter workflow introduced in ee224db; pending evidence.

## Owner decision and current implementation checkpoint — 2026-12-04

Owner provisionally approved ADR-001's architectural direction: official LMDB 1.0.x, explicit portable 4 KiB pages, one schema, split binary records, shared exact-position/query architecture, ordinary atomic native transactions and writable/sealed profiles. This is not approval of a physical format, stable package publication, upstream submissions or migration.

### Incremental mutable index
Revision 96d389a introduced experimental P0LAB02 with six named tables; 88c4654 introduced selectivity-based posting-block seeks and the real-corpus durable mutation benchmark. A mutation updates only changed split values, secondary/dedup keys, affected position groups and four cached aggregate modes. Record integrity digests are incrementally maintained (domain-separated record SHA-256 XOR, not authentication). Singleton lookup always reconstructs the actual chess position. Rare inline postings (up to eight distinct game groups) promote/demote into stable 128-ID-range blocks. Metadata and annotation-only edits avoid unrelated moves/posting writes; rating edits update affected caches. Bundled native tests passed rollback, exact replay, annotation/metadata deltas, transitions and old-reader snapshot consistency. Pagination and forced collision cases plus official-native durable edit benchmarks are pending run 47243234844, not performance evidence. The controls index mainline only and have no incrementally cached aggregate; report these differences. Candidate fingerprint width and block boundaries remain experimental; no format freeze. Dictionary-backed headers, common compact mutable/sealed codec and full independent post-edit semantic audit remain open.

### Sealed position index frequency and filtered performance
Run 47238959932 completed all seven jobs on official LMDB 1.0.3, 4096-byte pages. Raw artifacts in evidence/frequency-47238959932. Corpus identities, occurrence totals and frequency counts verified. Decimals below are GB/MB, not GiB/MiB.

| Corpus | Distinct positions | Singletons | Physical bytes (48-bit) | Logical bytes |
|---|---:|---:|---:|---:|
| 25000 | 1458017 | 1427586 | 30629888 | 25185678 |
| 100000 | 5825667 | 5698267 | 148566016 | 103499209 |
| 1000000 | 55542529 | 54296771 | 1337782272 | 1024831485 |
| 3410497 | 185458647 | 181182923 | 4353421312 | 3516033904 |

25k width screen physical bytes: 32=30650368; 48=30629888; 64=37040128; 128=46964736. 48 is provisional sealed-layout leader (32 is effectively same physical bytes; 128 uses a different hash algorithm; not an isolated width-only comparison). Need mutable-layout physical screen and cold positive/negative replay workload. At 3.41M: 230882742 occurrences, 97.6945% singleton positions, build 1002.656s including parsing/rehash, scratch peak 5970934794 bytes, process peak RSS 5125412 KiB, complete wall time 23:25.90; no claim of cold I/O isolation. Logical page slack/structural overhead 837387408 bytes. Exact frequency bands [181182923,3373997,686693,190174,22014,2846]. Sealed index only; input bodies retained via sampled games/JSONL offsets, not full unified game store.

Scale median start page with total 63.193us; cached aggregate 2.1235us. Draw-filter aggregation (121171 games) 344.503 -> 216.839ms (1.589x); numeric three-filter opening (1358 games) 271.313 -> 142.897ms (1.899x), page+total 127.589ms. 1M draw-filter 35270 matches 64.91 -> 39.54ms; numeric opening 340 matches 42.13 -> 19.31ms. Professional rich result 47238960046 has six successful paired comparisons; numeric 369.2x is an EMPTY result, not representative nonempty performance; mixed player/date/rating query has 64 matches, 47.044 -> 24.087ms. New selectivity planner still requires mutable-native measurements. Do not infer complete database size or edit performance from the sealed screen.

### Portability and bindings
Previous representative run 47238960012 is failed, Linux checksum-off leg did build/read/compact/read-only verification successfully, followed by failed CRC32C leg. Required baseline now tests only checksum-off, CRC32C remains opt-in diagnostic. Full chess installed wheel/npm run 47238960048 failed Windows fixture CP1252 decode; explicit UTF-8 correction and per-stage diagnostics prepared. New package run uses 256 real annotated games and semantic cases, checks exact oracle queries, paging, rollback, stale generations, pre-cancelled mutation, native readonly and compact copy, then cross-platform read/edit/restore/compact/return using the actual installed wheel/tarball and exact data files. These are new CI gates, not passed results. No arbitrary untrusted image parsing, physical-device durability, or complete OS-level resource qualification claimed.
