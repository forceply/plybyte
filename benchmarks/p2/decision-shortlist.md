# P2 research decision shortlist (not production selection)

Evidence through P2 b47f08c, P1 726f0d1, P3 40e6d2a, P0 canonical
native-mainline-v1. All comparisons are scoped to their recorded fixture
and runner. No production format has been adopted.

## Strongest evidence

- 1M games/66,636,922 plies, 2CBH normalized source, canonical digest
  dfd9776b7bd00daa69af68601f31ca3259a058b30437411ed678eaca4a47031a.
  Native P1 PBX2 SQLite vs LMDB: 3.79 vs 0.89 us random game; 516.30 vs
  129.33 us batch100; 481.09 vs 279.48 ms unindexed combined metadata;
  932.26 vs 700.98 ms stream; 356,397,056 vs 374,644,736 bytes.
  Read-only LMDB is the leading retrieval hypothesis, with 5.1% extra bytes
  before indexes. Redb is ~3x SQLite size and cannot natively open read-only
  in v2.6. DuckDB is smaller but extremely slow at this BLOB retrieval
  workload; this is not En Croissant/AIX's actual layout.
- 100k exact metadata sidecars: Vortex 821,468 bytes vs indexed SQLite
  22,020,096 and raw Arrow 9,406,978. Vortex medium exact total / first
  page 1.00 ms vs SQLite 3.45 ms; text 1.07 vs 13.80 ms; broad sorted
  first page 1.96 vs 0.78 ms; highly selective player/site 1.02 vs 0.32
  ms. All eight queries passed, including native Vortex pushdown and
  residual text. Python/Arrow screen only, not Rust backend integration.
  Vortex remains a compact immutable metadata candidate, not the sole
  query architecture. Native P1 secondary keys provide a separate
  path to evaluate with same logical queries and exact rechecking.
- Physical move dictionary: 678 duplicate payloads in 100k games;
  4,586 raw bytes saved but 789,990 bytes net overhead. Drop this
  particular whole-mainline dictionary layout from finalists. P1
  duplicate game detection is a different feature; do not delete games
  simply because they share a move sequence.
- P3 Adaptive vs Hybrid on identical packed storage, 25k actual games:
  Hybrid common-position first page 0.155 vs 0.129 ms; sampled position
  0.0095 vs 0.0049 ms. Filtered opening 1.02 vs 63.75 ms, cached
  aggregate 0.15 us vs 63.65 ms. Payload estimate (keys, postings,
  metadata and cached aggregates) ~37.65 MB vs ~81.91 MB. These are
  in-memory estimates, not persisted footprint. Index point-query
  regressions fail the proposed tail/latency tolerance; optimize or
  choose different modes per measured workload. Cached results are
  deliberately precomputed and their construction/storage is separate.
- Annotated special PGN roundtrips, shared oracle, native integration
  and Unix publication/reader-lease/ENOSPC tests passed in CI.
  Windows read-only verification is a separate portable fixture
  qualification, not Windows crash-safe publication.

- 3.41M canonical 2CBH games / 227,472,245 plies. SHA-256
  7d7a8187fa9a98e8403adae7c966cd8bc6b1467a34a221b4001a1e1136b2ae8b.
  Raw Arrow 2,003,124,370 bytes, Vortex 836,842,316, hybrid-zstd
  647,843,194, packed 1,737,411,488. All physical layouts passed
  full byte digest and exact filter IDs. Logical random-game Python
  median 48.88/205.49/494.11 us respectively; do not compare these
  directly with native Rust timings. Seal including canonical hashing
  82.11s, full verify 49.19s. Old revision failed text metadata; retain
  partial report, re-run only metadata with fixed residual selection.

## Next gate / limitations

Run native P1 6dd1d03 read-only APIs directly (no copied adapters) with
and without its actual transactional secondary keys. Record 30 process-
cold open+first-header samples (filesystem warm, no OS cache eviction).
Compare SQLite and LMDB holding the exact same P3 Hybrid index fixed;
independently verify full and timed query digests. These are new
experiments and do not yet have evidence at the time of writing.
No geometric mean or final 1.5x claim until equivalent indexed baseline,
position/filtered aggregates, startup, p95, combined total footprint and
peak build/scratch are verified. The 3.41M real corpus physical screen passed; scale metadata is pending correction. A 10M distinct real corpus is unavailable. No native annotations
or proprietary BlindBase/ChessBase data in public CI. Competitor source
review is not a direct matched benchmark. Windows publication remains
unsupported and must fail before creating/modifying the destination.

Recommended experimental finalist: LMDB game payloads + independently
selected position/metadata index, retain indexed SQLite baseline. Keep
Vortex metadata prototype as compact cold/reference option pending native
Rust integration and end-to-end measured gains. Packed reader is still
useful as a correctness and portable exchange control. Do not choose a
production format or migrate BlindBase without owner and P0 approval.

## Fixed-index composition and native indexed follow-up

Run 47205831947 fixed-index-storage passed all full/timed oracle digests
on canonical smoke, five paired runs with 30 samples per case. Both arms
used the same P3 Hybrid (40e6d2a), P1 6dd1d03 PBX2 native read-only storage.
SQLite/LMDB common position page+count 167.86/45.42 us (3.70x paired
median speedup), sampled position 10.78/5.80 us (1.87x), filtered
aggregate 1.114/1.112 ms (~1x), cached aggregate 0.167/0.165 us (~1x).
p95 common 195.65/70.82 us and sampled 11.25/6.56 us. Index payload
estimates identical; storage bytes 8,921,088/9,433,088. These comparisons
isolate storage, not index selection. Aggregate speedup is not attributable
to LMDB. The index remains memory-resident here.

Native indexed smoke in the same workflow: SQLite+idx/LMDB+idx exact
player 25.26/6.73 us, complex filter 4.78/1.48 ms, process-cold open +
first header + handle close 240.62/67.12 us. These engine startup samples
exclude process launch and OS cache clearing; process wall time is also
retained. Indexed SQLite/LMDB bytes 15,699,968/33,087,488 (2.11x), so
the current all-secondary-key LMDB configuration fails the 1.25x
footprint gate. Unindexed LMDB remains a finalist; avoid duplicating
P3 metadata without measuring a narrower index or standalone columnar
sidecar. Do not combine individual best results into an unmeasured
end-to-end weighted gate. Native indexed rich and scale metadata still
running at capture.

Windows portable reader workflow 47205832146 passed: the Unix-published
fixture has identical canonical digest under all three read strategies,
and unsupported mutating APIs reject before creating/modifying a root.
No Windows durable publication claim. The native annotation-aware path
now consumes P0 11c6ec1's shared CBVault PGN-expressible projection;
all-ply/count and full stored logical digests are checked independently
of mainline-only results. Real smoke/rich native qualification pending.
A new repeated 10M capacity test replays a verified canonical 100k
source 100 times with fresh IDs, bounded streaming and full digests;
the local 256x4 debug smoke passed. This is not 10M distinct games.
Direct CBVault retrieval screen compares the same owned player/event/site
names, Board96 and moves2 using upstream GameBuf vs packed logical game;
not a full application or indexed query benchmark. Pending CI evidence.

## Native rich and annotation follow-up

P2 run 47205831947 rich passed all native comparisons: indexed SQLite
62,099,456 bytes and LMDB 110,342,144 bytes (1.78x); random game
3.59/0.89 us, complex metadata 8.61/3.27 ms, exact player 1.28/0.37 ms.
Full timed digest identical. Unindexed LMDB remains 37,130,240 bytes.
The next comparison consumes P1 5b5448a directly: typed-SQL sqlite-native,
real native batched reads, ANALYZE, and actual native compact copies/VACUUM
on fresh disposable datasets. It checks all native SQL filtered IDs
against an independent full scan before timing ID-ordered pages; year
ordering still requires common semantic re-ranking. The compact LMDB
copy excludes its original source file from final footprint but records
both files' scratch footprint. This is new, pending qualification.

P2 run 47207031985: 25k annotated native CBH/2CBH each passed; 1,710,550
all plies, 6,972 comments, 10,930 NAGs. Both complete canonical SHA-256
dead200810acc0a6051eebcbc67c89a5b0dd94bebd75ec8bf11d834172f91755,
normalized tree SHA-256
53031d2ee00c69289d7f86a64469499342247f7cbc59087c68509f0919a7e7e9.
Only PGN-expressible annotations; no claim about raw native data.

P0 independently completed persistent-index qualification
(run 47205034523, canonical rich). LMDB persisted Hybrid vs the
registered in-memory control: 2.07x common-position page and 1.98x
deep-page median paired speedups. Redb persistent common page 0.88x.
These are P0's fixed-storage index-axis measurements, not P2's
storage-axis results or an overall architecture speedup. P0 owns
persistent combined selection; avoid duplicate builds or conflating
the two studies.

## Completed scale, native annotations, capacity and CBVault comparison

Run 47205830646 corrected scale metadata passed every query with exact
count and page digest. Same 3,410,497 canonical games: SQLite indexed
metadata 789,291,008 bytes, Arrow 333,737,714, Vortex 33,577,188 (4.25%
of SQLite). SQLite/Vortex medians in ms: all first 39.02/138.86,
medium 148.31/88.87, complex 135.01/6.66, player-site 2.19/9.70,
combined prefix/substring 1489.91/33.08. This is a Python sidecar
screen, not a native backend. No blanket Vortex superiority.
New bounded top-k implementations retain O(offset+limit+chunk)
projected numeric rows, avoid materializing the whole oracle result,
and strengthen SQLite prefix range indexing and count(*) for an
unfiltered count. Same exact unknown-last and ID tie-break order.
These are unqualified until the new tests and CI pass.

Run 47207089443 native annotation rich: both CBH and 2CBH 100k
records, 6,717,385 mainline / 17,353,987 all plies, 675,476 comments,
1,673,910 NAGs; full canonical digest
0e0f4a6bb591414f9cb42375b08ee384d96ee313f6812f068d9128a0b9578625
and tree digest
ec53864f1c8fc6421a6a02cd4c8593fad8eed048a2a1a2243eac9fb0d1e9b4db
identical across both. Packed physical ~1.25 GB because the JSON
annotation sidecar is not compact; no claim of optimal rich storage.

Run 47207094868 repeated-10M capacity passed: 100,000 source games
replayed 100 times, fresh monotonic IDs; 10,000,000 records,
671,738,500 plies, full SHA-256
092b269f58fda1ef03383a64852562ebd2d6c3d437e7b2d5e7c58ea66113235b.
5,054,197,029 bytes; max RSS 5,740 KiB for stress process;
seal 270.88s, verify 180.91s, stream digest 100.05s; median random
6.49 us, p95 7.30 us; broad exact sorted page 12.31s (unindexed).
This is capacity and bounded streaming verification, not ten
million distinct historical games or a realistic compression ranking.

Run 47207100599 direct CBVault 0.3.0 random read on same 25k
native corpus: 3.2975 us median vs packed 2.6155 us (1.26x),
p95 7.181 vs 3.251 us (2.21x), full source and timed result digests
passed. Both return owned names, Board96 and moves2; no annotation,
metadata-index or indexed position-search benchmark.

The full native SQL/compaction CI failed to compile due to TOML
dependency placement, not engine results. Fixed, new CI pending.
P2 recommends LMDB unindexed game storage with separately optimized
position and metadata projections for continued integration, not
production adoption. Vortex is promising for cold metadata, but
native Rust integration and all-query footprint/latency qualification
remain necessary. P0 controls full combined selection.

## Qualified OCGDB and compacted-native follow-up

Run 47210603649, five alternating paired subprocess runs, verified
OCGDB Version2.0 vs packed on 24,769 selected standard-start games
(1,648,616 plies), both identical ordered mainline/result SHA-256
70785ed87fc42b985368c7e3a0242efc972f93f90ab4c5450b7abd98c7377ba4.
OCGDB/packed import 1.667/1.617s; export 1.567/0.816s; closed
footprint 5,001,216/12,565,191 bytes. No full metadata or annotation
equivalence claim. OCGDB's compact layout is a serious space control.
Do not conflate common PGN exchange with indexed search.

Run 47210603106 passed all bounded top-k and Unicode prefix tests
and 25k/100k native sidecar queries. Bounded top-k reduces retained
rank state, but is not uniformly faster: at 100k Vortex medium
0.805 vs 1.018ms full-sort, while deep medium 2.388 vs 1.004ms.
Keep both paths as an explicit resource/performance tradeoff.
The fairer indexed SQLite prefix range is materially faster at
100k: combined text 0.173ms vs Vortex 1.048ms. Historical scale
text comparisons used a non-sargable SQLite prefix and must not
be generalized to this improved baseline. Re-run scale only
if the new comparison is necessary for final selection.

Run 47210603004 native smoke compaction succeeded with P1 5b5448a.
Indexed LMDB 33,087,488 -> 22,020,096 bytes (33.45% reduction);
typed-SQL SQLite 18,178,048 -> 17,268,736; unindexed LMDB
9,433,088 -> 9,379,840. Compacted indexed LMDB/SQLite ratio
1.2751x, still above proposed 1.25x. SQLite's native SQL interface
returns all candidate IDs, not a fully bounded SQL page; common
year-order path rehydrates all matches. Keep the optimized KV+idx
baseline too; do not call this strongest possible SQL plan.
Actual compacted random game median 0.96us (indexed LMDB)
vs 2.27us (sqlite-native); batch100 109.98 vs 176.60us.
Compare indexed, unindexed, and compacted results separately.

New optional compressed-annotations experiment: v3 sealed manifest
requires the feature, existing v1/v2 reads/writes remain unchanged.
Per-record Zstd level 3 or raw fallback, explicit decoded length and
64MiB record limit, whole segment hashes retained, lease and generation
publication preserved. Does not change metadata or moves. New
lifecycle/corruption checks plus a paired rich-annotation read screen
are pending hosted qualification; no speed/size claim yet.

## Annotation compression and compacted rich storage: qualified

Run 47211694538 passed the opt-in v3 compressed-annotation layout
on 100,000 native annotated records. Canonical SHA-256
0e0f4a6bb591414f9cb42375b08ee384d96ee313f6812f068d9128a0b9578625.
Total bytes 1,249,739,209 -> 132,427,188 (89.4% reduction, 9.44x
smaller), reseal 11.09s and verify 8.34s. Five paired medians:
JSON/Zstd random 31.621/39.6985 us, p95 80.511/87.069 us,
full scan 3.901/4.657s. Max RSS 7,396 KiB. Explicitly optional:
median latency increases ~26%; p95 increases ~8.1%. No claim of
raw proprietary annotation fidelity or compressed mainline moves.
Full immutable, shared semantics, Windows v2 reader and native
integration workflows passed on bc105db. Windows writer remains
unsupported; v3 is not the default and requires its feature.

Run 47210603004 rich compacted native comparisons passed all logical
and timed digests. SQLite-native/LMDB+idx compacted footprint
67,567,616 / 89,169,920 bytes (1.32x); LMDB+idx prior 110,342,144.
Unindexed compact LMDB 37,076,992 bytes. Median random game
2.36/0.96 us, native batch100 221.46/113.35 us, complex exact
ID-first page 45.55/3201.83 us, player ID-first page 389.74/198.25 us,
engine open+first header+close 417.35/84.31 us. Process wall is
separate. Typed SQL wins the highly selective complex case by ~70x;
native game retrieval and startup favor LMDB. Same runner and
corpus; each native arm compared against identical packed control.
No overall weighted gate inferred.

New split-store experiment uses unindexed LMDB actual game records
and P1's native typed SQL store as a header-only projection. It
deliberately reuses the existing SQL adapter instead of duplicating
predicate semantics. The internal PBX2 projection has a zero-move
body and zero ply count; never expose it through the game API.
All real headers/games come from LMDB. Every projected header and
every native SQL filtered ID set is independently checked against
source, and timed page/game digests checked against packed. Both
stores are compacted and opened read-only; footprint includes both.
The sidecar retains redundant header payloads and duplicate index
entries required by the current generic SQL schema, so this is a
conservative upper bound on a purpose-built typed metadata sidecar,
not its final design. Generation publication across both stores is
not implemented; this experiment uses fresh isolated immutable
scratch. New CI pending.

P0 run 47205824808 million-game integrated results passed:
LMDB header retrieval 3.49x vs its SQLite control, indexed SQLite
complex metadata 2.28x vs unindexed SQLite, packed full-body
0.85x vs SQLite. Packed metadata 0.21x vs indexed SQLite. These
support separation of hot retrieval from metadata; they are not a
complete weighted architecture gate.

## Split metadata qualified; lean projection follow-up

Run 47213595967 passed smoke and rich split LMDB + SQLite metadata
with full and timed canonical digest parity. Rich same-runner
compacted typed SQLite vs split: random game 3.56/0.76 us (4.68x),
batch100 158.37/88.89 us, complex ID-first page 36.66/37.55 us,
player ID-first page 315.38/298.82 us, process-cold engine open
+ first header + close 471.84/717.86 us. Total bytes 67,567,616
vs 89,604,096; split sidecar 52,527,104 bytes, unindexed LMDB
37,076,992 bytes. Split is 1.326x typed SQLite, failing the proposed
1.25x storage gate. Both stores are required on open. These
are not paired full architecture gate timings and lack persisted
position indexes. Smoke and rich complete integration CI passed;
correctness and immutable CI also passed.

New lean split control removes redundant surrogate PBX2 payloads
and the duplicate-game index from the fresh metadata-only sidecar,
without altering P1's SQL predicates or game storage. Verify
every source surrogate header before stripping and independently
compute the exact typed-field digest from canonical headers.
After transaction, ANALYZE, VACUUM, and read-only reopen, check
identical typed field digest, SQLite integrity, and full exact
query results. The sidecar is query-only, not a game Store;
duplicate queries are not supported by this projection. Include
both physical stores, and separately retain scratch size and
maintenance cost. Initial scratch build still includes surrogates,
so peak space is not yet optimal. CI pending. P0's consolidation
branch separately owns co-located persistent indexes and
full mixed-profile comparisons.

## Lean split passes isolated storage footprint gate

Run 47215599801 passed both smoke and rich. Independent projection digest
rich 32c932fb843b52a074e77e820c2fda6b5d49052a6295f30642bab7a0651b2d8d.
Same-runner compacted typed SQLite vs lean split rich bytes
67,567,616 vs 63,483,904 (0.940x); sidecar alone 26,406,912.
Smoke 17,268,736 vs 16,285,696 (0.943x). Rich medians typed
SQLite/lean split: game 3.56/0.78 us, batch100 193.54/114.29 us,
combined ID-first 22.25/11.13 ms, complex 35.88/38.57 us,
player 367.62/333.32 us, all ID-first 7.58/9.03 ms,
not-unicode 65.65/53.70 ms, process-cold open-first-header
644.35/850.97 us. Lean compaction+verification 2.18s,
retained scratch 100,655,104 bytes, NOT measured peak.
The 1.25x footprint threshold is passed for game+metadata only,
not including P3 persistent index. Startup still regresses and
broad filtering is workload-dependent. Do not claim full 1.5x
weighted gate. P0 consolidation owns the combined index choice.

Direct lean bulk construction now avoids the redundant intermediate
surrogate game payload and duplicate index entirely; it bulk inserts
only normalized typed metadata and creates identical query indexes
after import. P1 native read-only SQL predicate code is unchanged.
Pinned schema compatibility and all retained-field digest validation,
integrity check, exact candidate sets and full timed result digests
are mandatory. Final projection is query-only; duplicate lookup
unsupported. The fresh-build experiment has no two-store atomic
publisher; this remains a design/production integration task.
CI is pending, so no construction improvement is claimed yet.

Refreshed 3.41M metadata screen (47215657454) was queued at inspection;
do not use its future results or generalize the older non-sargable
SQLite prefix result. Prior full scale results remain archived.

## Direct construction and refreshed scale metadata: qualified

Run 47217790755 passed smoke/rich direct lean metadata construction.
Both direct and stripped lean modes produce the same field digest,
full timed digest, and exact footprint (16,285,696 / 63,483,904 bytes).
Construction stage times (import + finish_import + compact/verify),
same-runner smoke 1.872/0.922s (2.03x), rich 11.920/4.091s (2.91x).
Rich direct/stripped import 2.057/9.043s, finish 0.528/0.131s,
compact/verify 1.505/2.746s. No demonstrated peak scratch improvement:
retained scratch remains 100,655,104 bytes in both rich arms.
The direct layout is the preferred construction path for this
alternative, but no cross-store atomic publication is implemented.

Refreshed scale run 47215657454 native-corpus-screen succeeded
on 3,410,497 games; overall workflow non-success because the unrelated
macOS packed job was cancelled. Linux x86/ARM packed jobs passed.
All exact metadata queries and bounded top-k passed. Same projection:
SQLite 789,291,008B, Arrow 333,737,714B, Vortex 33,577,188B.
Median ms SQLite / Vortex bounded top-k: all-first 13.807/78.506,
all-deep 13.895/138.646, medium 149.224/19.211, medium-deep
160.455/47.618, complex 135.227/6.609, player-site 2.177/9.342,
text 11.548/33.164, zero 0.073/0.333. Corrected indexed prefix
reverses the previous text-query advantage. Vortex native numeric
pushdown plus bounded ranking performs very well for large medium
and complex filters; SQLite better on selective and unfiltered pages.
Still Python API screen, not Rust end-to-end.

## Consolidation handoff: prefer one authoritative engine

P0 dd64b0d archived 25K mixed traces: unified LMDB indexed KV
vs typed SQLite ~1.494/1.590/1.587/1.505x median paired speedup
professional/personal/editing/reference; 24,000 ops and exact trace
and final state digests. Compacted mutable scratch footprint remains
larger (202,596,352 vs 126,701,568 bytes). P0 compact reference
matrix 10/10 comparable, LMDB vs unified SQLite common/deep
page 3.926/3.935x; filtered opening 0.801x, rare 2.208x.
These are different storage/index arrangements from P2 split,
and are not interchangeable speedup estimates.

P2 recommends P0 first qualify a unified LMDB candidate with
optimized typed SQLite as equally serious control. The verified
lean SQL metadata sidecar is a rebuildable alternative, not a
second authoritative database or a commitment to two engines.
Avoid implementing a new production two-store publisher until
the comparative evidence establishes that it is necessary.
Retain Vortex for compressed analytical projection research and
Zstd for richly annotated immutable layouts. See handoff-p0.md.

No further large local builds at the current disk threshold.
Remaining native Vortex Rust, Scid/AIX/BBRB, Windows publication,
and full combined architecture qualification are explicitly open.
