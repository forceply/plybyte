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
