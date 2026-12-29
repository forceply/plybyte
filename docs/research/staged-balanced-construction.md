# Fresh Balanced construction research — no runtime change

For a new, unexposed destination only, compare direct Balanced incremental import against Compact bounded durable ingestion followed by atomic `set_profile(BALANCED)`, using the same released 0.3.0 runtime and exact inputs. The candidate must not be visible as Balanced until final profile build and verification have succeeded. Existing database mutations retain their durable-prefix contract; never convert an existing user file implicitly. Check cancellation/failed profile transition leaves the staged Compact snapshot unchanged. Final semantic export, ordered pages/headers, counts, complete opening aggregates, durable reopen and independent index verification must agree. Include first construction wall, strict PGN parse, index build, verification, compaction, memory and peak scratch/storage; no claimed app speedup before full owner workflow measurement.

Local public varied 25k CBH ABBA: staged import+build 3.047/3.083 s versus direct 15.926/15.536 s; compact file bytes 19,558,400 versus 22,147,072, exact full native logical digest `ff0f7b4e302da1e62aaec202de82dfb705f4c3bae61020609e67f94048cbe2ba`.

Exact historic PGN SHA `6e6eb235825d0d44891765b173333afeb48048a65b83cc3097ef66a168f13995`, 25,000 records: staged import+build 2.868/3.034 s versus direct 15.269/15.378 s; compact file bytes 16,367,616 versus 18,956,288. Full native logical digest `14cc3a065e32fab17e70292400a49a3e807290c329c4e34f60fb635dd78555e9` matches across arms and reopen. These local timings omit app-specific JSON byte accounting, per-batch checkpoint transport and IPC; they are not product end-to-end timings. Larger public corpus and failure qualification remain pending.

Additional independent native proof on the exact PGN: first/next typed pages (all, name, year, e4) including full ordered headers/counts, complete root/e4 WDL/unscored/rating aggregate rows share SHA `821439e40813ee1d1a60b7e4737bd250d60733c64e1b05d7eed19d6d2fe96191`, including compacted reopen. Pre-cancel and timed cancellation (5 ms deadline) rolled back to the same Compact snapshot and full logical SHA; reopen and retry to Balanced verified. One further matched local proof pair: staged 2.828 s versus direct 14.948 s import+index, staged 5.20 s versus direct 17.00 s including native verification/compaction; final file+lock 16,369,792 versus 18,958,464 bytes, peak simultaneously retained original+compact 32,964,864 versus 50,209,024 bytes.

## Additional learned-position and failure proof

`research_hybrid` initializes empty Balanced with seeds and only maintains selected hot keys during incremental writes. Bulk profile construction learns corpus hot keys. This is an intended physical acceleration-policy distinction: do not expect equal physical index bytes or performance for two otherwise semantically identical valid Balanced files. On the exact 25k PGN, the direct and staged compacted files were queried in eight interleaved repetitions per arm for root, e4 and actual long game-derived positions (first standard-start record of at least 32 plies in the first 256). All counted position membership and opening statistics (including full WDL/unscored/rating fields) and ordered page outputs matched. Raw samples and FENs: `staged-balanced-25k/position-opening-raw.jsonl`; reproducible public API harness `staged_balanced_query_probe.rs` accepts direct and staged compacted files.

| Workload | Direct ms | Staged ms | Exact hits / detail |
|---|---:|---:|---|
| ply2 counted position | 6.0523 | 0.0196 | 4827 hits; 4832 vs 0 replayed |
| ply2 ordinary opening | 12.7029 | 5.8799 | complete equivalent statistics/rows/count |
| ply2 preparation + first opening | 5.1717 | 1.9133 | complete equivalent statistics/rows/count |
| ply4 counted position | 2.9159 | 0.0139 | 1867 hits; 1867 vs 0 replayed |
| ply4 ordinary opening | 6.4812 | 2.3792 | complete equivalent statistics/rows/count |
| ply4 preparation + first opening | 2.2484 | 0.7609 | complete equivalent statistics/rows/count |
| root counted position | 0.0035 | 0.0032 | 25000 hits, 0 replay each |
| e4 counted position | 0.0309 | 0.0315 | 14219 hits, 0 replay each |

Sparse game-derived ply8–32 (one hit each), root and e4 ordinary opening were effectively unchanged. This is an illustrative local selected-position effect, not a universal performance claim or an app latency measurement.

Real error rollback: 12 MiB native map Compact ingest of the full public PGN succeeded (25,000 records, generation98); stale generation `set_profile` rejected `Conflict`; Balanced conversion failed with actual `MDB_MAP_FULL: Environment mapsize limit reached`; Compact profile, snapshot, full index/record verification and reopen logical SHA `14cc3a065e32fab17e70292400a49a3e807290c329c4e34f60fb635dd78555e9` remained identical. Harness `staged_balanced_mapfull.rs` accepts fresh database path and verified PGN source. This supports the explicit fresh staging strategy; it does not permit changing a live append contract.

Hosted immutable campaign: [52499578397](https://github.com/forceply/plybyte/actions/runs/52499578397), exact harness commit `432d2da7b51ba38a142bfc1e717aa19df9fb634f`, released runtime unchanged. Preliminary successful 25k and 100k x64 artifacts independently audited; final remaining tiers must be read from the run rather than assumed.

## Deferred: existing-live batch index coalescing

Fresh construction uses existing APIs and removes the bulk loading bottleneck without changing the acknowledged durable-prefix behavior for existing databases. A distinct future incremental append experiment may benefit from transaction-local coalescing: `crates/plybyte-native/src/research_hybrid.rs:651` (`update`) reads/decodes/edits/re-encodes hot occurrence row groups and hot postings per changed record; `research_metadata.rs:230` (`update`) edits/writes packed metadata posting shards per record. Bulk `research_metadata.rs:262` (`configure`) groups by shard and writes once, and the routed cold side already queues transaction-local changes. Any future coalescer must preserve sequential insert/delete/replace/reinsert semantics within the same transaction, bounded pending storage with deterministic flush, validated old membership and exact digest transitions, untouched indexes and full ordered query parity. It must prove cancellation, stale snapshot rejection, actual MapFull rollback, reopen/durability and same-corpus paired batch latency/peak RSS, not merely count writes. This is deferred, not part of the current fresh-construction or read fixes.
