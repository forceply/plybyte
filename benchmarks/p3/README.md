# P3 initial screening (2026-12-03)

Experimental Rust crate: plybyte-index-lab, feature experiments. Source uses the P0 v1 snapshot contract and GigaChess 0.3.0 only. No production format. Corpus is independently generated legal 12-ply mainlines, xorshift seed 123456789, half forced 1.e4; synthetic metadata; no proprietary records. Each workload is checked against P0's independent oracle before 30 warm samples. Raw samples are in the JSON files; first two runs contained four modes, final 2.5k run contains all six.

Reproduce:
```sh
cargo test -p plybyte-index-lab --all-features --locked
cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 2500
cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 25000
```

Host CPU Intel Xeon E5-1620 v2, 8 logical CPUs, x86_64 Linux; shared host load varied substantially. Each query currently materializes all matching rows before paging; page times are not a true bounded first-page implementation. These are single-run warm in-memory screens, not P0's full paired protocol. No cache dropping, no persistent index I/O, no competitor timing. Whole-process RSS includes both fixture copies, oracle results and all candidate builds in sequence. Posting payload excludes full keys (104 semantic bytes before padding), map nodes, allocator/capacity, source data and headers; never interpret as total index size. Cache payload is a separate estimate (67 bytes per move bucket, excluding key/allocator overhead).

## 25k, four-mode first screen
|Mode|Build ms|Posting bytes|Common query p50 ms|Rare query p50 ms|Filtered query p50 ms|
|---|---:|---:|---:|---:|---:|
|GameIds|487.71|2599024|144.746|0.010|143.422|
|Ply|340.12|3899016|36.106|0.002|41.474|
|NextMove|485.31|4873770|15.290|0.001|11.909|
|Adaptive|327.68|4005209|15.972|0.001|13.458|

220181 distinct positions; common 25000 games, rare 1, filtered 3021. Process peak RSS 253092 KiB.

## 2.5k, six-mode second screen
|Mode|Build ms|Posting bytes|Cache bytes|Common query p50 ms|Common aggregate p50 ms|Filtered query p50 ms|
|---|---:|---:|---:|---:|---:|---:|
|GameIds|35.67|259864|0|13.3215|13.4350|16.1486|
|Ply|30.90|389868|0|2.8199|2.9873|2.6950|
|NextMove|31.46|487335|0|0.8917|1.1242|0.7297|
|Adaptive|30.10|423661|0|0.8772|1.0037|0.7791|
|AdaptiveCached|35.72|423661|264248|0.9295|0.0002|0.7646|
|Roaring|36.37|744442|0|14.8125|15.0855|1.6261|

24267 distinct positions; filtered 231 games. The cache is for exact unfiltered aggregates with four scope/occurrence combinations; filtered queries correctly fall back. Roaring currently uses a full metadata scan to construct a query-local bitmap; no persistent metadata index. Direct and adaptive modes read no game bodies in conformance fixtures. Game-ID and bitmap modes replay candidate games; ply references fetch game bodies but do not replay.

## Direction and unresolved questions
- Full keys guarantee equality, but their overhead is likely dominant on long-tail positions. Investigate compact reversible position keys and collision-verified sparse candidate indexes.
- Inline singleton, small sorted lists, compressed blocks, and hot aggregates are promising. Threshold 8 was a screening choice, not tuned. Roaring per-position overhead loses badly on rare positions. Try a frequency cutoff plus persistent bitmap intersection, not blanket bitmaps.
- Precompute all exact statistics for hot immutable positions when measured reuse justifies space. Filtered aggregations need efficient metadata bitmaps, date/rating buckets or direct occurrence aggregation without header clones.
- P1/P2 can use SnapshotSource over their committed Snapshot. Bind index/data to the same source and generation. No same-generation source mutation is permitted. Generation mismatch returns Conflict; caller must rebuild or use oracle-equivalent fallback.
- Writable design candidate: immutable base plus transactional delta posting segments/tombstones keyed by game ID and generation; atomically publish game data + metadata + index root via P1. Maintain old generations for readers. Rebuild/compact out of transaction, compare generation before publish, never expose new index with old data. Updates to ratings/results invalidate aggregate cache even without changed moves. P2 sealed publication must validate generation and exact counts.
- Index construction currently retains an in-memory full posting map, so no bounded-memory/large-corpus promise. Streaming external sort, blocks, skip offsets, bounded cancellation and persistent verification are future work.
- No GPL/AGPL implementation reused. See research references in docs/p3-position-index-research.md.

## Direct persistent posting lookup
Separate feature `persistent` uses the same full-key/packed occurrence values in redb 2.6.4 and LMDB via heed 0.22.1, aligned with P1 dependency versions. No whole-game backend duplicated. Each store is built in one write transaction with a snapshot manifest; each read checks the manifest in the same read transaction. The sample compares full occurrence values with oracle replay, including variation paths and terminal hits, and checks a missing key.

```sh
cargo test -p plybyte-index-lab --example kv_screen --all-features --locked
cargo run --release -p plybyte-index-lab --example kv_screen --features persistent --locked -- 2500 /path/to/owned/scratch
```

The actual run used 2500 copies of P0's original repeated-position/variation game with unique IDs. This highly repetitive fixture is only a lookup/serialization screen, not a realistic disk-size comparison.

|Engine|Build ms|Actual data file bytes|Warm read transaction + lookup + decode p50 ms|
|---|---:|---:|---:|
|redb|8.533|1589248|0.2110|
|LMDB|3.211|118784|0.2172|

Raw samples: kv-2500.json. Build time excludes GigaChess index construction (both use the same already-built index). File size excludes LMDB lock file and external storage. Neither mode was tested for power-loss recovery or true read-only reopen. Scratch data was cleaned by the experiment. These results do not select a physical posting engine.

## Streaming exact-page screen (25k synthetic games)

The direct occurrence modes now stream sorted game groups rather than materialize every matching row for exact position + ID order. Packed lists carry a seek checkpoint every 128 distinct games, plus exact mainline/all-variation game counts. Unfiltered exact totals use these counts; filtered exact totals scan membership and headers, without retaining all result rows. Other sorts/partial/candidate modes retain their correct full-materialization path. Cursor version is experimental and bound to source, generation and query. Deep page timing seeks to a real cursor halfway through verified results; constructing that cursor is not included.

|Mode|Common page + total p50 ms|Common page without total p50 ms|Deep page without total p50 ms|Filtered page + total p50 ms|Filtered page without total p50 ms|
|---|---:|---:|---:|---:|---:|
|NextMove|0.92701|0.00689|0.00612|10.31057|0.16590|
|Adaptive|0.01358|0.01337|0.01815|6.54978|0.09590|
|AdaptiveCached|0.00733|0.00698|0.00960|6.67837|0.10165|

Raw samples: streaming-25000.json. Packed posting estimate includes 24 bytes/checkpoint and 16 bytes/count pair. Adaptive total posting payload 4059577 bytes versus previous 4005209 (+54368 bytes, 1.36%). Earlier adaptive page + exact total p50 was 16.479 ms, but these are separate shared-host runs, not controlled paired speedups. Filtered aggregation now streams game groups directly rather than sorting/materializing rows (adaptive p50 6.630 ms in this run). No persistent checkpoints yet; the exported binary occurrence encoding itself is unchanged.

Reproduce: cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 25000 --direct-only

## Real shared corpus: 25,000 games, mainline projection

Source: existing CBVault benchmark-work realistic-25000.pgn.zst, SHA-256
6a29253d82a9e20da8ecbc92f7fb33a3b92cbf79192643e606f294be74840dff, matches the P0 corpus manifest. Lichess CC0 source, generated annotations not redistributed. The restricted reader follows P1's GigaChess mainline projection approach, not a general PGN importer. Verified exactly 25000 games and 1648722 mainline plies; annotations and variations deliberately omitted (full fixture also contains 61828 variation plies). Each index checked against the slow independent oracle. Initial attempt picked a game with zero plies for the rare workload; corrected to a terminal position from a game of at least 40 plies and require a rare result count 1..10. Corrected run found exactly one.

|Mode|Build ms|Posting payload bytes|Cache payload bytes|Common page + exact count p50 ms|Rare query p50 ms|Filtered page + count p50 ms|Unfiltered opening aggregate p50 ms|
|---|---:|---:|---:|---:|---:|---:|---:|
|NextMove|2987.27|25105830|0|2.24736|0.00314|55.58771|43.84530|
|Adaptive|2317.30|23591634|0|0.09990|0.00229|43.23045|43.73727|
|AdaptiveCached|2742.42|23591634|4541260|0.19683|0.00319|42.37261|0.00042|

1458017 distinct positions; common count 25000, rare 1, filtered 760. Raw samples: real-mainline-25000.json. Full common result materialization is much slower (190–265 ms, including cloning rich headers with tags); bounded page and cached aggregate numbers do not imply whole-result latency. Adaptive exact-count page without filter uses verified stored distinct counts; filtered counts still scan headers. Payload excludes full semantic keys (~152 MB if naively serialized as 104 bytes per distinct position), allocation overhead and source data. These numbers strengthen the case for compact collision-verified keys and independent metadata projection. Shared server load, single warm screen, not a paired production benchmark. No corpus data committed.

Reproduce with the verified manifest fixture:
```sh
zstd -dc /path/to/realistic-25000.pgn.zst | cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 25000 --direct-only --pgn
```

## Generation update and concurrency screen

25,000 copies of P0's sample game with repeated positions/variations; batch of 20 metadata replacements, 20 deletes, 20 inserts. In-memory indexes only, not a durable game commit. Exact query and aggregate verified against oracle; compaction preserves results.

|Metric|Median|
|---|---:|
|60 changes, new generation|0.352 ms|
|Overlay full common query|21.272 ms|
|Compaction|64.803 ms|
|Compacted full common query|22.542 ms|
|Cancellation signal to typed return|2.789 ms|
|Query start to cancellation return|11.822 ms|

Shared immutable Index, 1000 exact-count page queries per reader, verified each page: 1 worker 94093 queries/s, 2 workers 102686 queries/s, 4 workers 136523 queries/s. Includes equality checks and thread setup; one run per worker count, in-memory not durable/concurrent writers. Cancellation triggered deterministically inside 101st header read; deallocation of previously materialized candidates contributes to latency. Packed streaming path needs additional external-thread cancellation tests. Raw samples generation-25000.json.

Reproduce: cargo run --release -p plybyte-index-lab --example generation_screen --features experiments --locked -- 25000

## Compact exact keys, sparse verified candidates, and numeric metadata

Same verified 25k mainline projection as above, 1,458,017 distinct positions. The compact key stores 64 four-bit piece codes plus eight semantic state bytes, retaining exact equality. The previous 104-byte key remains available for the KV experiment. Sparse and SparseSorted drop the full key only for single-occurrence positions, retain the fingerprint and occurrence reference, and reconstruct the actual position using GigaChess before accepting a candidate. All repeated positions retain full compact keys. SparseSorted stores singleton references in a flat sorted array with a variation-path arena. A forced zero-bit fingerprint test exercises collisions including missing positions and variation-only hits.

|Mode|Estimated key bytes|Posting bytes|Metadata/bitmap bytes|Build ms|Process peak RSS KiB|Rare full query p50 ms|
|---|---:|---:|---:|---:|---:|---:|
|Adaptive|58320680|23591634|0|2842.36|1008456|0.00168|
|AdaptiveMeta|58320680|23591634|906170|3137.51|1012676|0.00309|
|Sparse|12637928|23591634|0|3219.54|1038032|0.02660|
|SparseSorted|12637928|23591634|0|2857.39|1048532|0.01539|

The old full-key payload would be 151633768 bytes. Sparse key estimates include eight fingerprint bytes per singleton but exclude map nodes/vector capacities and source storage. SparseSorted's actual flat singleton array and path arena capacity total 45682752 bytes; not an additional serialized payload. These modes have not reduced peak process RAM: build still creates a full temporary map, and RSS includes duplicated fixtures/oracle data. Separate process screens, shared-host load, not controlled paired runs. Sparse partial-position queries deliberately replay all source games as a correct fallback. Sparse export remains unsupported until exact-key reconstruction is integrated into the persistent writer.

AdaptiveMeta builds exact u64 Roaring membership sets for numeric metadata and hot positions (128+ occurrences threshold; separate mainline/all-variation sets). Numeric Boolean expressions support missing values and empty/reversed ranges according to P0 semantics. Mixed text/numeric expressions take the full correct fallback, especially under OR/NOT. Opening aggregation uses numeric projections instead of cloning rich headers. Exact-count filtered pages use bitmap intersection cardinality, then stream occurrence groups only for requested rows.

|Mode|Filtered page + exact count p50 ms|Filtered aggregate p50 ms|Unfiltered aggregate p50 ms|
|---|---:|---:|---:|
|Adaptive|55.7879|56.0983|65.1929|
|AdaptiveMeta|1.7280|3.7656|7.0571|

Raw samples compact-*.json and compact-rss.json. Follow-up exact full-result streaming removes the intermediate hit map and rejects metadata nonmatches before fetching headers:

|Mode|Filtered full query p50 ms|Filtered aggregate p50 ms|Filtered page + count p50 ms|
|---|---:|---:|---:|
|Adaptive|65.8675|49.1744|53.4315|
|AdaptiveMeta|18.8391|6.5728|3.5754|

Raw samples streamed-*.json. Variability across runs is material; do not interpret these as paired production speedups. Both projection and bitmaps are generation-bound in memory, not yet independently durable. Reproduce single-mode runs with:
```sh
zstd -dc /path/to/realistic-25000.pgn.zst | cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 25000 --pgn --mode=AdaptiveMeta
```

## Hybrid reachability and bounded scratch partition build

Same verified 25k mainline projection (1648722 plies). Hybrid combines sparse sorted singletons, compact full keys for repeated positions, numeric metadata bitmaps, cached aggregates for positions with >=128 occurrences, and conservative per-game reachability summaries. The latter retain OR/AND of occupied squares per piece and min/max material count over all observed positions (including variations), plus side-to-move availability. The new experimental Pattern API combines piece masks, side, material ranges and optional exact pawn bitboards. Candidates always undergo exact GigaChess replay; broad constraints may retain every game. Partial queries through P0's Position::Partial use this candidate path in Hybrid. Material/pawn API is separate pending P0 contract review.

|Mode|Key bytes|Posting bytes|Metadata bytes|Cache bytes|Reach bytes|Build ms|Process peak RSS KiB|
|---|---:|---:|---:|---:|---:|---:|---:|
|SparseSorted|12637928|23591634|0|0|0|2400.36|1053476|
|Hybrid|12637928|23591634|906170|511076|5625000|2729.90|1065368|
|Hybrid partitioned|12637928|23591634|906170|511076|5625000|2273.77|744300|

The partition builder streams key/occurrence observations into 64 scratch files, partitions by full-key fingerprint, then materializes one partition's exact-key map at a time. No collision-based coalescing: groups compare full keys. Same final representation and verified query semantics. Total temporary payload 97075876 bytes, largest partition 52281 observations, all scratch files removed after success. Configured limits 160 MiB total scratch payload and 250000 observations per partition. If skew or corpus size exceeds a limit, returns explicit Invalid rather than attempting unbounded allocation; not a fully scalable external merge builder. Final index and game ID/metadata/reach maps remain resident. RSS includes source records, oracle results, and all other process memory. Scratch payload excludes filesystem overhead, and 64 writer buffers add up to 4 MiB. Scratch is not durable storage. One shared-host run per mode, not controlled paired speedup.

Selective pattern workload: exact piece placement of the terminal position from a real >=40-ply game, ignoring turn/castling/EP. Independent P0 partial-position oracle found one matching game. SparseSorted replay API scans all 25000 games, median 1095.227 ms (5 samples). Hybrid candidate summaries retain 2 games, exact replay finds the same one, median 3.318 ms (5 samples). This is a highly selective pattern, not a broad-search performance guarantee. No extra game reads for pruning itself.

Hybrid median warm exact query results: common page with total 0.108255 ms; rare full query 0.015326 ms; filtered page+count 1.655618 ms; filtered full query 9.921433 ms; filtered aggregate 3.895631 ms; cached unfiltered aggregate 0.000329 ms. Partitioned build produced same oracle results. Tests include material changes after promotion, pawn absence, partial-mask equivalence, duplicate generation checks, scratch cleanup on success/resource failures/cancellation. Raw results reach-*.json. No data copied into repository.

Reproduce:
```sh
zstd -dc /path/to/realistic-25000.pgn.zst | cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 25000 --pgn --mode=Hybrid --pattern
zstd -dc /path/to/realistic-25000.pgn.zst | cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 25000 --pgn --mode=Hybrid --spill=/path/to/owned/scratch
```

## P0 contract integration and complete annotated corpus
P3 merged P0 foundation ad34ad8. All ten index modes pass P0's original rich semantic fixture and shared query-path conformance, including nested variations, unknown values, Chess960 castling, promotions, en passant, stable cursors and exact counts. The full annotated 25k PGN corpus now uses P0's common GigaChess PGN reader, rather than the restricted mainline reader. Verified 1648722 mainline plies and 61828 variation plies (1710550 total), 1518890 distinct positions. All three sampled exact queries use all-variation scope. The original date/Elo filter returned zero rows in the annotated projection; use a separate nonempty draw + both Elo 1800..2600 filter instead. Do not compare that different filter/projection as a paired speedup.

|Operation|Matches|Hybrid p50 ms|
|---|---:|---:|
|Common first page + exact count|25000|0.050494|
|Rare full exact query|1|0.014032|
|Filtered first page + exact count|243|2.325981|
|Filtered full query|243|3.783954|
|Filtered aggregate|243|3.953343|
|Cached common aggregate|25000|0.000327|

Build 2802.09 ms; estimated key payload 13316656 bytes, postings 25277565, metadata 898880, cache 531377, reach 5625000. Mainline/variation counts verified against manifest; no data published. Oracle verified complete sampled query rows and aggregates. Raw rich-hybrid-25000.json. Reproduce:
```sh
zstd -dc /path/to/realistic-25000.pgn.zst | cargo run --release -p plybyte-index-lab --example screen --features experiments --locked -- 25000 --annotated-pgn --mode=Hybrid
```

### Isolated integrated protocol adapter
`integrated_screen MODE CORPUS PLAN CASE METRIC CORPUS_SHA256 PLAN_SHA256` reads the actual P0 canonical JSONL and independently hashes both input files, builds the requested index on identical sorted owned-memory storage, returns actual full and timed result objects and 30 warm timings. Deep-page cursor setup is untimed; full-query timing includes opening computation when present because P0's full result requires it. Only the registered operation is measured, not input/build/serialization. Supports Adaptive, AdaptiveMeta, SparseSorted and Hybrid. Use warm, one-thread index-only registration with fixed memory storage revision/configuration. This does not duplicate P0's composed P1/P2 storage runner. Fixture check: two modes, 114 case/metric combinations, both actual digests verified against P0 plan; 132 original fixture-derived records. No performance ranking inferred. Real native canonical paired matrix remains P0's integration responsibility; no claim of completion here.

```sh
cargo build -p plybyte-index-lab --example integrated_screen --features experiments --release --locked
cargo build -p plybyte-conformance --example oracle_plan --release --locked
python3 benchmarks/p3/check-integrated-fixture.py
```

## Persistent compact posting store and hybrid sidecars

The `persistent` feature now provides an engine-neutral disk index codec and an actual redb/LMDB physical experiment. The same scratch partition stream writes directly into a fresh table in one atomic transaction, with the versioned source/generation manifest last. No full in-memory final index. Full compact keys identify repeated positions; singleton keys use fingerprint + unique ordinal and require GigaChess replay verification. Large posting groups split at 128 distinct game boundaries; range seek uses each block's last GameId, avoiding decoding the whole hot list for first/deep pages. Small groups inline exact distinct counts plus compressed occurrences. Typed errors reject stale generation/cursor, unsupported partial and non-ID page paths, malformed record shapes and over-limit blocks. Full query supports ordinary result sorts. Initial physical screen does not authenticate every record at open; complete integrity verification remains a qualification gate.

All runs below use the same complete annotated 25k PGN fixture and shared reader, all-variation scope, 1518890 positions, 1482467 singleton positions, 37203 inline/external posting blocks. 101804900 scratch payload bytes, largest partition 53572 observations. Common query matches 25000 games, rare terminal from longest game matches 1, draw filter matches 834, missing board 0. Actual full rows, aggregate, first page and deep page verified against the independent oracle. Each timing is median of 30 warm samples using one pinned read transaction; query results are not precomputed by the oracle in the timed path. Engine reopen excludes projection loading, reported separately. These are separate shared-host screening runs, not controlled paired benchmarks. Raw disk-*.json. Physical file bytes exclude lock file and game storage; scratch removed after each run.

|Mode|Data file bytes|Logical KV bytes|Build ms|Peak process RSS KiB|Common page + count ms|Deep page ms|Filtered page + count ms|Common aggregate ms|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|LMDB postings|80289792|38347571|3500.46|413084|0.028643|0.028700|27.49652|29.28136|
|redb postings|135278592|38347571|8265.88|411176|0.027121|0.028168|33.53475|27.10722|
|LMDB hybrid|82366464|39608083|5468.37|416152|0.026584|0.062686|0.205649|0.002312|
|redb hybrid|135278592|39608083|13999.53|413272|0.052939|0.059651|0.114294|0.003991|

Hybrid stores an explicit 16-byte numeric record per game (presence mask, result, year, both ratings), reconstructs generation-bound metadata bitmaps once at open, and stores both hot scope membership bitmaps plus four binary opening aggregates at >=128 occurrences. Sidecars total 1260511 logical KV bytes including keys. Projection/manifest open time 22.575 ms LMDB, 19.625 ms redb. Unsupported text/mixed predicates correctly fall back to source headers. Filtered aggregate 3.674 ms LMDB, 2.490 ms redb. Rare query still reconstructs a source game. No reachability summaries in persistent layout yet; source games remain in benchmark RAM. LMDB uses real READ_ONLY data open with normal lock-file behavior, rejects write transactions; redb 2.6 uses a logically read-only adapter over normal Database::open, not a physical readonly guarantee. Reopen in warm OS cache is not a cold I/O measurement. File allocation granularity explains redb's unchanged file length; do not interpret as zero sidecar cost. The two engines use the same serialized logical records. No production engine selection.

Tests on both physical engines cover reopen, zero-bit forced fingerprint collisions, multiblock first/deep pages, both scope/occurrence modes and numeric cache/metadata filters, stale generation rejection, deterministic cancellation/injected write error with aborted transaction, and actual child-process kill after new manifest written but before commit. Reopen verifies old committed data and new table absent. This is process termination before commit, not simulated power loss, disk-full recovery, an atomic external generation pointer or cross-store game/index publication. Current prototype requires fresh tables, caller-owned transaction, immutable source with matching identity, and uses experimental format version. Limits are 160 MiB partition scratch and 250k records per partition for this screen, 16 MiB per posting/sidecar block, 128 MiB numeric projection. Large skew may fail explicitly. Scratch cleanup under graceful abort is verified, not orphan cleanup after process kill. Persisted hot caches and count hints rely on correct committed contents; comprehensive integrity scan/checksums and bounded allocation for adversarial backend records remain pending. No private corpus records committed.

Reproduce:
```sh
cargo build -p plybyte-index-lab --example disk_screen --features persistent --release --locked
zstd -dc /path/to/realistic-25000.pgn.zst | target/release/examples/disk_screen lmdb /path/to/owned/scratch --hybrid
zstd -dc /path/to/realistic-25000.pgn.zst | target/release/examples/disk_screen redb /path/to/owned/scratch --hybrid
# omit --hybrid for posting-only controls
cargo test -p plybyte-index-lab --example disk_screen --features persistent --locked
```

## Sealed persistent hybrid v2 and 100k prefix

P3IDX002 adds a full-table integrity seal (SHA-256 per record, order-independent accumulator, record count, manifest checksum), persistent reachability summaries, partial-position queries and bounded ranked windows. Rebuild older experimental indexes. The seal detects accidental data changes, missing and extra records; it is not a signature or an independent semantic replay. Use open_verified on a new immutable generation before serving queries. The source identity remains a trusted integration contract.

Ranked pages scan matching groups and retain at most page size + 1 result rows, plus the current posting/game. They do not provide physical rank seeks. Partial-position candidates are verified using GigaChess. Broad patterns can still require full replay. LMDB map-capacity failure recovery was exercised; this is not an OS disk-full or power-loss test.

The scale run uses the first 100000 complete games from realistic-1000000.pgn.zst (SHA-256 64cff7d3ac1887c723a7dbc7f5f5d1b2cbdc683a9d85c7c06250aaca59f2f26f). It retains 6697455 mainline and 268956 variation plies, and indexes 6072520 distinct positions. All sampled rows, counts, pages and aggregates matched the independent oracle. Warm single-process screens, not controlled paired or cold-I/O measurements.

| Engine / games | File bytes | Build ms | Seal ms | Common page + count ms | Deep page ms | Filtered page + count ms | Cached aggregate ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| LMDB 25k | 89075712 | 4350.87 | 595.37 | 0.026984 | 0.035379 | 0.114613 | 0.002270 |
| redb 25k | 135278592 | 9645.68 | 734.75 | 0.028931 | 0.033190 | 0.121265 | 0.002693 |
| LMDB 100k | 358555648 | 21539.96 | 2438.00 | 0.028551 | 0.030600 | 0.125085 | 0.002311 |

100k: 414853730 temporary payload bytes, largest partition 217477 observations, 6178419 verified records, metadata initialization 47.65 ms. Selective partial placement: 118 candidates, 2 exact matches, page with count 22.693 ms; 25k workload uses another terminal board, 3 candidates and 1 match, 3.349 ms. Filtered aggregate at 100k 9.238 ms. Actual data file excludes game storage and lock file. No scale RSS measurement. Scratch cleaned. Full million-game build was not attempted because the current disk budget is inadequate.

Reproduce with the previously verified corpus:
```sh
cargo build -p plybyte-index-lab --example disk_screen --features persistent --release --locked
zstd -dc /path/to/realistic-1000000.pgn.zst | target/release/examples/disk_screen lmdb /path/to/owned/scratch --hybrid --limit=100000
```

## P3IDX003 compressed construction and singleton pages

Scratch now writes variable-length game IDs, plies, path components and moves with full 40-byte position keys, in bounded 64 KiB blocks using miniz_oxide 0.8.9 zlib compression level 1, raw fallback if not profitable. Compressed payload plus 9-byte headers is capped before physical writes; up to 64 raw buffers and one compression/decoding block, independent of corpus size. Per-partition observation count remains capped. This is scratch-only compression, not a change to canonical game encoding. SpillStats.scratch_bytes now means encoded bytes; raw_bytes is pre-compression variable-record bytes, not the v2 fixed-record baseline. Scratch cleaned on graceful errors and completion.

Sparse singleton pages sort references by fingerprint, grouping approximately 128 entries with indivisible collision groups; page key is tag plus highest fingerprint. Lookup seeks first page with maximum >= wanted, verifies page ordering and boundary, decodes only equal-fingerprint entries and verifies full reconstructed GigaChess key. Equal routing fingerprints always enter the same partition (including forced zero-bit tests). A collision group exceeding the maximum record size fails explicitly, not split. Version bumped to P3IDX003; rebuild v2 rather than migrate. Other postings, sidecars and seal semantics unchanged. New test covers 385 distinct legal custom starts at 0, 8 and 64 fingerprint bits, including collisions spanning the nominal page capacity, all keys and missing key. All local P3 tests and strict isolated lint pass.

Same real annotated 25k and 100k-prefix corpora, same queries and independent oracle checks as v2. Each mode separate warm shared-host run; not a controlled paired experiment. All values from raw compact-v3-*.json; no corpus data published.

| Engine / games | File bytes | Logical KV bytes | Encoded scratch bytes | Build ms | Seal ms | Common page + count ms | Deep page ms | Filtered page + count ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| LMDB 25k | 62271488 | 33502927 | 42767842 | 4137.50 | 176.88 | 0.026887 | 0.035372 | 0.115694 |
| redb 25k | 67907584 | 33502927 | 42767842 | 4282.73 | 200.26 | 0.029891 | 0.032794 | 0.117670 |
| LMDB 100k | 252575744 | 138572639 | 174435302 | 18350.27 | 739.41 | 0.029366 | 0.031667 | 0.123643 |

100k: 6072520 positions, 5924427 singleton positions represented by 46315 pages, 300307 verified records instead of 6178419 in v2. 333260969 raw variable-record scratch bytes, 5116 compressed blocks, 217477 largest partition observations. Peak process RSS 1795896 KiB (includes source games, oracle, index construction and readers). Filtered aggregation 9.195 ms, cached aggregate 2.25 us, partial first page + count 22.77 ms, 118 candidates / 2 matches. Rare exact query uses a repeated position at 100k (2 games), not a singleton lookup; at 25k the singleton rare page is 48.30 us LMDB, 50.03 us redb. Minimum observed free bytes 6169370624, scratch removed. Physical index lengths exclude game storage and lockfiles.

Full million-game qualification remains unrun: actual current server headroom above reserve is insufficient for the likely final index plus construction data, and 64 partitions can exceed the per-partition cap on highly frequent positions. Next work should use configurable partition fanout or external merge, reduce singleton fingerprint/page overhead further, and qualify scale on adequate capacity. Do not infer a million-game result from these measurements. Use same previous disk_screen reproduction commands, now at this version.

## P3IDX004 configurable partitions and delta-coded singleton pages

DiskBuildOptions selects power-of-two partition counts from 1 to 1024, routing fingerprint width, and nominal singleton page capacity from 32 to 1024. Defaults remain 64 partitions, 64 bits, 128 entries for backward API behavior. Routing aligns reduced fingerprints to contiguous prefix ranges so no equal fingerprint straddles a partition. One writer descriptor is open at a time; raw blocks shrink from 64 KiB to 8 KiB as fanout grows, with 8 MiB aggregate nominal buffer budget plus maximum-record slack per partition. This reduces partition pressure, but not the memory needed to group a single exceptionally frequent key. Explicit caps still apply; no external merge or full-million build claim.

Singleton pages now encode an initial absolute fingerprint and unsigned deltas plus self-delimiting occurrence fields, removing the separate per-entry length field. Full semantic replay verification remains mandatory for matching fingerprints. Page boundaries never split collision groups. Tests cover 385 unique legal starts at 0, 8, 48 and 64 bits with 1, 64, 256 and 1024 partitions, and physical recovery and ordered-page conformance. Format version P3IDX004 requires rebuild. Existing build_disk_hybrid remains a default-options wrapper. No game encoding changes.

On the same 25k annotated corpus, 48-bit/64-partition/128-entry pages reduce logical payload to 26489720 bytes (64-bit v4: 30118941; v3: 33502927). LMDB physical allocation remains close to 62 MB, so larger singleton pages were tested. Page-size sweeps retain identical oracle checks; 768-entry LMDB page reduces the file to 34926592 bytes, with a modest increase in rare-query decoding. Redb's allocation size remains 67907584 bytes at 384 and 768 entries. Each benchmark is a separate warm screening run under shared-host load, not a paired performance ranking. 100k 48-bit/256-partition/128-entry run has 126534 largest partition observations vs 217477 in v3, logical 108949261 bytes vs 138572639, scratch 180716518 vs 174435302, build 20.279 s vs 18.350 s. Peak RSS 1735068 KiB vs 1795896, including source and oracle. Physical file 249802752 bytes vs 252575744. Slightly higher scratch and construction time are the tradeoff for lower partition pressure. Raw v4-*.json.

Reproduce e.g.:
```sh
cargo build -p plybyte-index-lab --example disk_screen --features persistent --release --locked
zstd -dc /path/to/realistic-25000.pgn.zst | target/release/examples/disk_screen lmdb /path/to/owned/scratch --hybrid --bits=48 --partitions=64 --singleton-page=768
```

The full million-game corpus remains unqualified on this host. The best tested page capacity is engine-dependent; do not change the default or select a physical format on this screening evidence alone. Rare-page costs include replay of matching singleton candidate; 100k rare workload is a two-game repeated position, not a singleton latency test.

Follow-up 100k 48-bit/256-partition/768-entry LMDB run: physical file 154652672 bytes, logical KV 108407972, scratch 180716518, build 19247.47 ms, seal 572.37 ms, peak RSS 1641796 KiB. Singleton pages 7868, verified records 261860. Common page + count 0.028762 ms, deep 0.031035 ms, filtered page + count 0.125942 ms, cached aggregation 0.002256 ms. Filtered aggregate 14.497 ms vs 9.687 ms for 128-entry screen; absent page 0.021590 ms vs 0.005042 ms, selective partial page + count 37.403 ms vs 22.631 ms. Separate run variability and page decoding cost must be distinguished by paired tests. All sampled oracle checks passed, scratch removed. Minimum observed available bytes 6311780352. 38.1% smaller physical file than the 128-entry v4 configuration, with identical positions and singleton count. Larger pages are a promising LMDB option, not a universal default.

## Ordered-input hot-position streaming
An optional build_disk_hybrid_ordered API takes HotBuildOptions (disk configuration and up to 32 selected exact Start positions). It requires strictly ascending GameId input, and emits selected positions' 128-game posting blocks directly during traversal, with incremental distinct counts and hot sidecar aggregation. Selected full keys bypass scratch, other keys use the existing compressed partition builder. No changes to P3IDX004 physical record encoding. A selected one-occurrence key uses a full inline posting rather than sparse singleton representation; the reader already supports this. Per selected key at most 16384 buffered hits, plus compressed membership bitmaps and aggregate buckets; limits on encoded block/sidecar sizes still apply. This is not a fully general external merge for arbitrary skew. Standard root and all legal one-move successors (21 keys) are the explicit selected workload, not an automatically inferred frequency set.

All 18 local tests pass including actual redb and LMDB ordered paths, variation and scope/occurrence semantics, and dedicated 4097 identical-position games with max scratch 1 byte and max partition count 1. The ordinary path fails the tight cap as expected; ordered path writes 33 blocks with zero scratch and peak 128 buffered hits for the selected position. Unsorted IDs rejected. Existing physical reopen and abort/recovery tests remain green. Strict isolated Clippy passes.

| Corpus | Streamed hot occurrences | Largest remaining partition | Peak individual hot buffer hits | Scratch bytes | File bytes | Build ms | Common page + count ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| 25k, 64 partitions | 50401 | 31052 | 148 | 42354529 | 34967552 | 4317.87 | 0.027314 |
| 100k, 256 partitions | 201721 | 47280 | 151 | 179419232 | 154664960 | 18300.13 | 0.029111 |

Same annotated corpora, 48-bit fingerprints, 768-entry singleton pages, LMDB. All benchmark outputs verified against oracle including seal verification. Same distinct positions and logical KV bytes as ordinary v4 for each corpus. At 100k, largest partition drops from 126534 to 47280 (62.6%); 100k common page latency essentially unchanged, deep 0.030818 ms, filtered page+count 0.123719 ms, cached aggregate 0.002311 ms. Peak process RSS 1645376 KiB includes source/oracle data; not isolated construction memory. 100k full seal 573.90 ms. All scratch removed. Separate shared-host runs, not controlled paired comparisons. Raw hot-stream-*.json. Reproduce using prior disk_screen with --ordered-hot, --hybrid, --bits=48, --singleton-page=768 and appropriate partition count. Remaining skew from arbitrary positions still requires discovery or external merge.

## Automatic frequent-position discovery
The optional discover_hot_positions pass runs deterministic Misra-Gries over full 40-byte semantic keys, all variations and terminal positions. Default 4096 counters, select up to 32 candidates with residual lower bound >=128; configurable counter cap 65536 and selection cap 32. Counts are lower bounds, not exact frequencies. Every tracked true frequency lies between residual and residual + number of global decrement rounds; untracked true frequency <= decrement rounds. After selection, unselected_upper_bound includes the largest discarded residual, so it conservatively bounds any omitted individual position. Discovery is not an exact top-k ranking. The selected keys are routed through the existing bounded ordered hot-position builder; every occurrence is still indexed and all result semantics unchanged. No physical format change. Requires two passes over the same ordered immutable source; the plan binds snapshot ID and checks game and observation counts and order before manifest emission. Equal counts do not authenticate source contents; the source identity contract still applies. Caller must abort on error. Discovery's approximate frequencies are never used to answer a query.

| Corpus | Discovered keys | Streamed occurrences | Largest partition | Peak individual hot buffer | Discovery ms | Build ms | File bytes | Scratch bytes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 25k | 28 | 79002 | 27357 | 155 | 1229.75 | 4326.66 | 34955264 | 42009907 |
| 100k | 32 | 326021 | 29109 | 155 | 4831.99 | 20352.30 | 154583040 | 178262476 |

Both LMDB, same real annotated corpora, 48-bit sparse fingerprints, 768-entry pages, 64/256 partitions. Discovery sees 1743814/7102289 observations (positions including starts and variation terminals); global decrement rounds 408/1666. Peak counters 4096. At 100k the ordinary v4 largest partition 126534, manually streamed 47280, automatic 29109. All query oracle checks passed, same positions and logical KV payload as ordinary v4. Common page + count 0.026925/0.029006 ms, deep page 0.035769/0.030734 ms, filtered count page 0.120139/0.125183 ms, cached aggregate 0.002159/0.002293 ms. Peak RSS 413188/1612852 KiB includes source/oracle. Separate shared-host runs; discovery overhead separately timed before build. Raw discovery-lmdb-*.json were captured before the final extra second-pass count/observation validation and unselected-upper-bound reporting were added; same selection algorithm. No full-scale or paired performance claim. General arbitrary partition skew remains possible (many moderately frequent keys or more than 32 hot keys), and explicit caps still reject such input rather than risk unbounded allocation.

Tests cover deterministic frequency bounds on exact positions, a nonstandard custom-start hot key, selection truncation upper bound, pre-cancellation, wrong generation and shortened stream before manifest, and actual redb/LMDB automatic-mode oracle conformance. Reproduce:
```sh
cargo build -p plybyte-index-lab --example disk_screen --features persistent --release --locked
zstd -dc /path/to/realistic-25000.pgn.zst | target/release/examples/disk_screen lmdb /path/to/owned/scratch --hybrid --discover-hot --bits=48 --singleton-page=768 --partitions=64
```

## Broad partial-position paging and streaming aggregation
Persistent partial ID-sorted pages without exact total seek to the inclusive cursor GameId in reachability records, verify cursor membership, and stop after the page plus one matching result. Cursor tag 6 binds query and snapshot; ranked cursor tag 5 remains for non-ID sorts. Exact total still scans all relevant candidates. Numeric metadata bitmap selection happens before replay, not after. FirstPerGame traversal can stop at the first matching position (trusted verified immutable source; complete game legality is validated during construction, not by a short query). Partial aggregation streams per-game matches and uses the numeric projection when possible instead of collecting/sorting all rows. Non-numeric/mixed filters retain correct header fallback. No disk format change.

Annotated 25k LMDB, 48-bit/768-entry/64-partition manually selected hot construction, same independent replay oracle. Broad queries use FirstPerGame, all variations. Existing selective placement uses All occurrences. Thirty warm samples, 25 rows per page; separate exact-count and no-count operations (not before/after paired comparison). Read counts measured with an instrumented memory Source separately from timing, [game bodies, headers].

| Query | Matches | No-count p50 ms | Count p50 ms | Aggregate p50 ms | No-count body/header reads | Count body/header reads | Aggregate body/header reads |
|---|---:|---:|---:|---:|---:|---|---|---|
| White to move |25000|0.113320|99.733207|103.570015|26/25|25000/25|25000/0|
| White to move, draw |834|0.212859|6.444573|6.596286|26/25|834/25|834/0|
| White pawn e4 |20438|0.246432|183.531206|189.290517|26/25|20438/25|20438/0|
| Selective placement |1|3.203689|3.186890|3.206271|3/1|3/1|3/0|

All actual rows, pages (including deep pages), aggregate values and exact counts checked. Broad no-count page reads 26 bodies vs 25000 for the counted page; next page needs 27 bodies including cursor verification. This is a work comparison between different requests, not a speedup against the previous implementation. Missing/rare positions can still require scanning all reachability summaries; sorted partial results need bounded rank scans. Source games are in RAM, so disk-backed game retrieval will affect latency. Test suite includes deterministic external cancellation (separate thread signals on the 100th body read, synchronized via bounded channels), full page verification, stale forged cursor, and numeric pruning. Not a statistical cancellation latency test. Physical file remains 34967552 bytes, scratch 42354529, minimum observed free bytes 6413307904. No raw corpus published. Raw broad-pattern-lmdb-25000.json.

Reproduce with disk_screen lmdb /path/to/owned/scratch --hybrid --ordered-hot --bits=48 --singleton-page=768 on the verified annotated 25k PGN.

## Tantivy candidate screening
Actual disk-backed Tantivy 0.22.1 standalone workspace, one document per game, multivalued 40-byte full semantic keys, fast u64 GameId. Distinct per-game keys emitted by shared GigaChess walker (all variations), candidate IDs obtained from TermQuery and DocSetCollector, exact full rows reconstructed via the shared candidate replay helper. The independent oracle is used only for verification, not the timed query path. Source game bodies in RAM, 30 warm samples, same annotated 25k corpus. Separate physical reopen and shared semantic fixture tests passed.

25,000 games, 1,730,734 distinct game-position pairs, physical file bytes 47,350,471, build 5,209.73 ms, reopen 0.729339 ms, whole-process peak RSS 515416 KiB (includes corpus and oracle); scratch removed. Minimum observed free bytes 6578769920. Raw tantivy-25000.json.

| Query | Candidates | Matches | Candidate median ms | Verified full rows median ms |
|---|---:|---:|---:|---:|
| Standard all occurrences, all variations |25000|25000|2.733199|778.655021|
| Rare terminal |1|1|0.018896|0.075259|
| Standard all variations, drawn games |25000|834|2.714733|68.303000|
| Standard mainline first occurrence |25000|25000|2.732121|125.827595|
| Absent position |0|0|0.014645|0.015377|

Candidate retrieval is not equivalent to exact occurrence results. Tantivy has no direct posting occurrence metadata or opening cache in this experiment. Candidate collection materializes all document matches, no bounded first/deep page, metadata pushdown, partial search, or crash-qualified cross-store publication. Native collector is not mid-search cancellable; extraction/replay is. Not a fully optimized search-engine implementation or a controlled paired ranking. Reproduction commands in research/tantivy-position/README.md. Main workspace dependency graph unchanged.

### Matched full-result LMDB screen and file-local cold-read probe
The same five complete query objects in tantivy-25000.json match exactly (including rare terminal Board96, scope, occurrences, filter and sort) in exact-full-cold-lmdb-25000.json. Each independently verified against oracle, 30 warm samples, same annotated 25k corpus and in-memory game source. LMDB P3IDX004 hybrid, 48-bit fingerprints, 768-entry singleton pages, 64 partitions, manually selected hot positions. Physical file 34967552 bytes, construction 4774.44 ms. Not controlled randomized paired runs: separate processes, time and host load, different index capabilities.

| Query | Tantivy complete median ms | LMDB complete median ms |
|---|---:|---:|
| Standard all occurrences/all variations |778.655021|29.936474|
| Rare terminal |0.075259|0.068364|
| Standard draw filter |68.303000|3.798131|
| Standard mainline first occurrence |125.827595|28.941567|
| Absent position |0.015377|0.020896|

Tantivy file size is 47350471 bytes; LMDB's 34967552-byte file includes persistent occurrence references, numeric metadata, reachability and hot aggregates. This is a comparison of these two actual layouts, not an upper bound on Tantivy performance. A Tantivy per-occurrence document model or more advanced collector might change results. No engine selection from this isolated screen alone.

Optional Linux P3_COLD_PROBE=1 exercises the previously seal-verified immutable LMDB data file. After dropping every environment/read handle, advise POSIX_FADV_DONTNEED on the owned data.mdb only (via Python3), reopen a read-only environment and projection, then obtain the first 25 rows with exact total. Record /proc/self/io read_bytes deltas across open and query separately, outside timing. No global cache dropping, no other server file affected. Five trials each; actual process storage reads observed on every trial. Advisory eviction is not a proof of completely cold hardware cache. Game source remains in RAM. Seal verification intentionally excluded from reopen (already verified same immutable file); opening the numeric projection remains included.

| Query | Open median ms | First page median ms | Read bytes open (each) | Read bytes query (each) | Warm page median ms |
|---|---:|---:|---:|---:|---:|
| Common |16.147137|3.645284|966656|483328|0.033881|
| Rare |16.204976|3.947802|966656|524288|0.069063|
| Absent |16.113574|4.895959|966656|655360|0.021653|

All cold-probe pages verified against independent oracle. Reproduce:
```sh
cargo build -p plybyte-index-lab --example disk_screen --features persistent --release --locked
zstd -dc /path/to/realistic-25000.pgn.zst | P3_COLD_PROBE=1 target/release/examples/disk_screen lmdb /path/to/owned/scratch --hybrid --ordered-hot --bits=48 --singleton-page=768
```
Full-result timing has been added to the ordinary exact-position screen; historical JSON remains unchanged. No final multi-engine cold ranking; fully disk-backed game retrieval and end-to-end paired scale still open.

## General external-merge fallback (P3IDX004, unchanged)
The opt-in build_disk_hybrid_external API replaces the ordinary partition-overflow rejection with bounded external sorting. Unordered input is supported. Compressed input partitions exceeding max_partition_records are decoded into chunks capped at that observation count, sorted by fingerprint/full semantic key/GameId/variation path/ply, and written as length-delimited temporary runs. At most 16 readers and one intermediate writer are used during each merge, with multiple passes when needed. The final merge emits posting blocks and singleton pages directly, without materializing a complete oversized partition or posting. Reuses the existing hot-posting accumulator and ordinary persisted record encoding. Ordinary-sized partitions continue to use the existing path. Original and intermediate run bytes count against the same scratch limit, and peak_scratch_bytes accounts for their overlap. Explicit 4096 initial-run cap per partition and existing posting/collision/projection/bitmap caps still apply. These bounds concern sorting and posting buffers, not total source/metadata memory.

Adversarial tests exercise 385 distinct legal starts under forced zero-bit collisions and reduced fingerprints, with 16-record chunks and multiple merge passes; a 600-game unordered rich fixture on physical redb validates exact and partial rows, opening aggregates, page totals, cap exhaustion and cancellation after a posting is written. Aborted transactions do not publish the new table, and previously committed sealed data is reopened and verified. Temporary scratch is removed on graceful failure and completion. These are not power-loss tests.

The 25k annotated corpus is intentionally screened with a 10,000-record sorting chunk limit, 64 partitions, 48-bit fingerprints and 768-entry singleton pages; manual hot-key streaming/discovery disabled. LMDB index (same 1518890 positions, 1482467 singletons and 1710550 plies) has 34910208 file bytes, 26356979 logical KV bytes, 42758760 initial compressed scratch bytes, 44020070 peak simultaneous scratch payload bytes, 50498 largest input partition observations, 64 externally merged partitions, 199 runs, 64 final merge stages, 10000 maximum sort chunk, build 5527.86 ms, seal 138.66 ms. Whole-process RSS 592680 KiB includes source and oracle. Common first page+count median 0.030616 ms, filtered 0.120012 ms, common cached aggregate 0.002135 ms. Full result, page, deep page and opening oracle checks all pass. This is a separate screening run, not a paired comparison with the previous manually streamed construction. Raw external-merge-lmdb-25000.json.

Reproduce with:
```sh
cargo build -p plybyte-index-lab --example disk_screen --features persistent --release --locked
zstd -dc /path/to/realistic-25000.pgn.zst | P3_EXTERNAL_MERGE=1 target/release/examples/disk_screen lmdb /path/to/owned/scratch --hybrid --bits=48 --singleton-page=768
```

The 100k annotated prefix also completed, with 256 partitions, the same 10000-observation sorting cap, 48-bit fingerprints and 768-entry pages. All 256 partitions externally merged, 804 runs, 256 final merge stages. Largest input partition 126534 observations vs maximum sorting chunk 10000. Initial scratch 180716518 bytes, peak simultaneous scratch 182083152 bytes. File 154607616 bytes, logical KV 108407972 bytes; 6072520 distinct positions, 5924427 sparse singletons, 152070 posting blocks, 6966411 plies. Build 24426.95 ms, seal 657.95 ms, common page+count median 0.036637 ms, filtered page+count 0.139675 ms, cached aggregate 0.002260 ms. Whole-process peak RSS 2395032 KiB includes oracle, resident game source and broad full/count query workloads, not isolated construction memory. All sampled results oracle checked, scratch removed; minimum observed free bytes 7874437120. Raw external-merge-lmdb-100000.json. This is a deliberately forced fallback stress configuration, not the preferred normal path or a paired latency ranking. Million-game construction still unqualified.

## Streaming scale qualification
The standalone stream_scale example uses a fallible ordered game stream, a 16-item producer queue, selected opening hot-key bypass and external sorting fallback together. The independent oracle makes a separate input pass and retains at most 50 rows per selected query (four queries: start/all variations/all occurrences, draw-filtered start, start/mainline/first occurrence, e4/all variations/all occurrences). It accumulates exact counts and opening aggregates over all input games and validates the first two pages, not every result row. At most 200 source game bodies are retained. Missing unsampled bodies return NotFound rather than pretending to implement a general game store. Input file SHA-256 is checked before and after the build. Build timing includes parsing and rehashing, but excludes the separate oracle pass. Full index seal verification included in open_verified_ns, not query timings.

Reproduce on a compressed annotated prefix:
```sh
cargo build --release --locked -p plybyte-index-lab --features persistent --example stream_scale
target/release/examples/stream_scale pgn-zstd-prefix /path/to/realistic-1000000.pgn.zst 150000 /path/to/owned/scratch 320 512 256 10000
```
Arguments: format, input file, exact game count (prefix for PGN), scratch root, scratch MiB, LMDB map MiB, partitions and sort chunk records. Canonical JSONL must contain exactly the requested game count; PGN decoder drains and checks the remainder of the compressed stream. The source is assumed immutable during both passes. No format migration. The dedicated p3-stream-scale workflow runs the public verified native standard 1M projection on hosted CI to avoid competing for local server space. Its projected mainline corpus differs from the annotated PGN prefix. CI success/evidence must be checked before claiming million-game qualification.

The annotated 150k prefix completed: source compressed SHA-256 matches the full standard PGN manifest; 10012053 mainline plies, 9019123 positions, 8796510 singletons, 162571031 logical KV bytes, 231497728 physical LMDB bytes. 268505201 initial scratch bytes, 270546032 peak simultaneous scratch bytes, 70936 largest partition, 256 externally merged partitions, 1114 runs, 10000 maximum sort records, 302552 streamed hot occurrences, 151 maximum individual hot buffer hits. Only 120 sampled bodies retained; whole-process peak RSS 413008 KiB (includes oracle and index reader, not a comparison under identical workloads to previous in-memory corpus screens). Oracle pass 21021.52 ms, build including parser/rehash 45064.99 ms, verified open 943.52 ms, total wall 69.04 s. Minimum observed free bytes 6363688960. For start/all, draw-filtered start, start/mainline/first and e4/all: exact counts 150000/5304/150000/84171; 30 warm page medians 0.028198/0.172984/0.027310/0.029940 ms and aggregate medians 0.003405/15.022988/0.003393/0.003947 ms. Both first pages and complete oracle count/aggregate results checked. Raw stream-scale-lmdb-150000.json. Full row verification is limited to two sampled pages per query; not an exhaustive large-scale row comparison.

## Hosted million-game qualification (9217a58)
Successful dedicated GitHub Actions run 47224222068 (standard canonical native mainline projection; verified public input, Rust 1.88). Raw artifact archived in ci-million-9217a58/, including identity, environment and GNU time resource evidence. Source archive SHA-256 ed120c9ce9504ef254e9e445513ac399de9d6e8aed92c5c6bcadf957d5be60fd; canonical SHA-256 dfd9776b7bd00daa69af68601f31ca3259a058b30437411ed678eaca4a47031a. 1,000,000 games, 66,636,922 mainline plies, 55,542,529 distinct positions, 54,296,771 sparse singletons. Physical LMDB file 1,273,524,224 bytes; logical KV 1,024,831,485 bytes. Peak scratch 1,752,741,337 bytes; largest partition 264,812, 11 externally merged partitions and 23 runs, maximum sort chunk 100,000. Streamed 1,996,164 selected-hot occurrences, maximum individual hot buffer 130; 120 retained verification game bodies. Construction including parse and rehash 160.157 s; oracle 47.693 s; verified reopen 1.324 s. Total process wall 215 s, peak RSS 2,068,352 KiB, zero swaps. Index size excludes authoritative game storage and canonical input (5,721,572,483 bytes). Counts/aggregates and sampled first two pages checked against independent oracle, not an exhaustive occurrence stream at this revision.

| Exact query | Matching games | Warm first page + count median us | Warm opening aggregate median us |
|---|---:|---:|---:|
| Standard, all occurrences |1000000|7.3665|1.6325|
| Standard, draw filter |35270|175.626|64513.2185|
| Standard, mainline first |1000000|7.5465|1.650|
| e4, all occurrences |559527|8.0075|1.7945|

Separate hosted machine and native mainline projection, not paired against local annotated 150k. This is a construction and selected-query qualification, not a fully integrated engine or comparison with incumbents. The broader correctness run 47224221905 passed Linux x86_64/ARM, Windows and feature-boundary jobs but failed macOS because two concurrent tests chose identical timestamp-derived scratch names. Fixed in follow-up using atomic directory creation, monotonic process-local sequence, collision retries and 32-thread regression; do not conflate successful scale workflow with all-platform correctness.

The follow-up scale harness also digests every matching ID and exact occurrence (absolute ply, variation path, optional next move) in stable ID order independently of stored header pages. The new visit_exact_hits API streams posting groups; metadata predicates use the sealed projection, text filters fetch the source header, and singleton candidates still require exact source replay. Complete occurrence digests, counts, aggregates, and sampled full headers are verified independently. No change to P3IDX004. Subsequent million-game CI must pass to qualify the enhanced gate at scale.
