# CBVault-inspired native replay and compact storage follow-up

Base: P3 38ccc26 on P0 e9866d6. Isolated branch research/p3-borrowed-moves preserves the ongoing million/scale workflow on research/p3-native-summary-qualification.

## Source inspection (actual CBVault 0.4.0, pinned 09326bbcd8232ac766ff0d5530d38267db956930)

Reviewed docs/format-spec.md, docs/format-spec-2cbh.md; crates/cbvault-format/src/{cbh,twocbh}/moves.rs; crates/cbvault/src/query/{position,ending}.rs and bridge/search.rs. Classic fixed 46-byte headers and 24-bit entity IDs, separately addressed move and annotation records; classic move record starts with 4-byte framing, optional 28-byte start and 8-byte Chess960 addition. 2CBH fixed 192-byte headers, separate entity table, framed 16-bit little-endian state-dependent move stream with setup/variation markers. CBVault searches directly through borrowed streams, skips unused piece lanes, stops once a membership decision is known and retains branch-local persistence. Ending+position replay tracks the terminal mainline board, not the PGN score. These are architectural lessons from documented formats and inspected released MIT code, not a proposal to adopt the proprietary encodings or change moves2/Board96.

## Completed prior official evidence

Run 47285927187, smoke 1/4 workers and rich 4 workers: complete=true, all memberships and occurrence comparisons passed. Full raw reports are archived as zstd, SHA256 of expanded content and per-case timing/resource summaries recorded in benchmarks/cbvault-advanced/evidence/p3-native-47285927187. The million and 3.41M jobs were still running when archived; do not claim their results yet.

At 25k, sparse base 3,616,944 payload bytes; early32 adds 349,459 bytes (13.98/game) and covers 24,981 games (99.924%). Compacted whole DB increases from 107,438,080 to 107,827,200 bytes. Early64 covers 25,000 but adds 350,128 logical bytes. Early16 covers 20,067 and adds 257,387 bytes; full raw early adds 2,450,000. At rich 100k, sparse base 13,234,976 bytes; early32 covers 95,859 games and adds 1,881,954 B, whole DB 1,609,121,792 vs sparse 1,607,049,216. Sparse base improves rare/mirrored fragments; prior unconditional early decoding regresses unrestricted queries. Four-worker smoke early-joker-or 37.89 ms sparse, 11.09 ms early32, 8.28 ms raw early; sparse rare 7.63 ms vs CBVault 34.27, initial sparse 21.37 vs CBVault 1.85. Same-runner warm full IDs. Rich runs sequential, not paired CBVault comparisons. One-worker smoke durable median mainline edits direct 260.9 us, sparse 286.1 us, early32 282.4 us; annotation direct 118.1 us, sparse 117.4 us. These are separate 30-cycle samples, not causal overhead estimates, and other runner/tier results vary.

## Implementation

1. Compile active piece/joker lanes per orientation. Exact evaluator fetches only relevant GigaChess piece or color occupancy masks and short-circuits; summary candidate evaluator skips inactive lanes. No new chess engine.
2. Native borrowed mainline visitor consumes contiguous canonical LE moves2 bytes directly from the pinned LMDB moves record; standard start is recognized from existing bincode variant tag; custom starts still decoded with bounded existing codec. Check exact word count/length, inclusive window, cancellation, first/all occurrence and next-move identity. Uses GigaChess checked play_fast (no hash/checker caches observed by the fragment-only visitor), rather than redundant legal move enumeration plus checked play. Variation and ending-dependent paths retain full replay unless terminal classification proves ending. Existing exact-position posting path unchanged.
3. Game-only scope-only mainline requests can read PBX2 fixed ID and trailing ply-count projection without constructing variable metadata. Header framing, ID, move-count agreement checked; does not replace full validation at writes/sealing. Other metadata/typed-record paths use full header decoder. Analysis-only on a known game-only snapshot returns empty immediately.
4. Lazy sparse early decoder first tests full summary; only expands early subset if candidate and query end label is within covered window. Material/pawn controls need only sparse base. Structural and semantic full validation remains in seal/codec tests; skipped extensions are not used to reject. No format change to existing early profiles.
5. Experimental profile sparse-early32-terminal appends a one-byte exact terminal class (other/check/mate/stalemate) to sparse+early32. Classified from checked GigaChess final mainline board, including zero-move setup and null moves; not from result tag. Can reject ending mismatch before fragment replay, or prove ending and use lightweight fragment visitor. Same transactional summary record; unchanged annotation/metadata leaves unchanged bytes. Profile ID 10 explicit. Additional build replay is currently necessary: measure durable overhead before selecting. No final format choice.
6. Report live page footprint for each named LMDB table, not just summary. This identifies where more compact metadata/framing may matter. Fixed metadata/entity IDs, omission of empty annotation records and reducing standard-start framing are promising later consolidation opportunities. Do not redesign the shared PBX2 codec or silently change source records here: P0 owns migration and data contracts.

## Gates and remaining work

Local bundled-LMDB tests: 6/6 advanced-prefix/borrowed/lazy/terminal tests, 5/5 native unified tests (10 summary-enabled codecs in mutation/rollback/old-reader/compaction matrix), 594 native CLI full+counted-page checks, 9 database profiles and 11 query variants, 27 cases, first/all identities and two durable edit cycles per profile. Strict isolated index-library Clippy passed. Prior hosted correctness failure on inherited cbvault_bridge.rs needless closure borrows fixed; also addressed newer local modulo lint. Local tests do not establish official-engine speed. New smoke/rich workflow runs on separate branch; same canonical corpus, workers and P0 registered workload plus controls, terminal profile and physical table breakdown. Preserve prior evidence and compare new results against same-runner CBVault; do not compare independently hosted absolute timings as a causal speedup. Production remains provisional sparse + query-selective early32; terminal and borrowed replay require hosted correctness/performance acceptance. Full variations still materialize bodies, and an eventual compact independent variation stream requires separate semantic and mutation qualification.

## Completed four-worker official qualification (47307179400, commit 3bab4ca)

The smoke/4 job completed with complete=true and 1,862 measurement/profile records, all ordered membership, count, counted-page and first/all occurrence digest gates passed. Official LMDB 1.0.3, 25,000 verified native games, 20 registered cases and seven PlyByte controls. Raw report archived losslessly under benchmarks/cbvault-advanced/evidence/p3-borrowed-47307179400, with expanded SHA256, compact summary and environment/provenance. The smoke/1, rich and older million/scale jobs were not yet complete at this checkpoint.

### Production decision evidence

Sparse+early32+terminal uses 3,991,403 logical summary bytes (159.656 B/game), 4,829,184 live summary table bytes and 107,859,968 whole compacted database bytes. Sparse+early32 without terminal uses 107,827,200 whole bytes. The terminal byte costs only 32,768 additional physical bytes. A full 217-byte summary uses 109,465,600 whole bytes; the terminal-enabled profile saves 1,605,632 bytes while adding temporal and ending information.

| Native table (terminal profile) | Live pages in bytes |
|---|---:|
| Exact position index | 76,468,224 |
| Secondary metadata index | 12,652,544 |
| Annotations | 5,054,464 |
| Fragment summary | 4,829,184 |
| Headers | 4,472,832 |
| Moves | 4,366,336 |
| Meta | 4,096 |
| Record facts | 0 |

Live B-tree pages exclude shared environment/freelist/meta overhead. Exact postings account for 70.9% of the full image. Headers and annotations jointly 8.8%; P0 owns storage consolidation. Do not infer that a header redesign alone can halve the database.

Warm median full IDs, milliseconds (same runner, 4 workers):
| Case | CBVault | Direct | Sparse | Early32-terminal |
|---|---:|---:|---:|---:|
| initial | 2.066 | 5.105 | 7.147 | 11.966 |
| rare | 43.248 | 49.208 | 5.252 | 5.656 |
| mirror-horizontal | 46.423 | 47.017 | 5.674 | 5.736 |
| mirror-both-or-exclude-length | 56.831 | 52.638 | 5.637 | 6.208 |
| variation | 35.416 | 88.307 | 28.740 | 30.031 |
| ending-plus-position | 41.029 | 60.586 | 63.541 | 5.419 |
| metadata-selective | 1.547 | 1.101 | 1.939 | 1.480 |
| bounded-fen | 12.671 | 19.239 | 15.843 | 16.398 |
| early-joker-or (extension) | n/a | 76.126 | 43.082 | 9.451 |
| material-queenless (extension) | n/a | 225.534 | 99.895 | 103.111 |
| pawn-structure-e4 (extension) | n/a | 137.529 | 93.026 | 92.803 |

Terminal ending p95 nearest rank 6.297 ms vs CBVault 41.607 ms. This is a strong production candidate. Durable 30-cycle mainline edit median 279.62 us terminal vs 279.77 us early32 without terminal; p95 624.93 vs 531.76 us. Insert median 358.49 vs 363.30 us, annotation 120.33 vs 117.01 us (zero summary writes/builds). Construction 10.406 vs 10.194 s. These samples establish small absolute observed costs, not statistical equivalence.

Recommend one sparse/early32/terminal profile, with conservative query gating and a direct path for broad or highly selective metadata queries. Keep the full/compact/sparse-only/raw early variants as controls. Native per-record prefix proof is slower than borrowed direct streaming on all broad smoke cases; do NOT enable it by default. The earlier amortized shared-prefix catalog is a distinct approach and would require separate integration cost evidence. Early32 is almost the same storage as early64 on ordinary games, but rich coverage is lower; retain bounded fallback rather than impose a second permanent index. Raw early is slightly faster for some early queries (e.g. early-joker-or 6.556 vs 9.451 ms) but costs far more space. Preserve exact postings and no independent index engine.

Do not claim universal outperformance: broad initial, exclusion-only, OR-only, narrow temporal and metadata-result cases still lose to CBVault. P0 should use measured plan selection rather than pay summary/prefix overhead on every search. Further performance work should be limited to existing material/pawn and variation replay overhead; no reopening format/engine selection.

### Targeted material/pawn replay follow-up

The smoke/4 profile exposed a remaining avoidable expense: material/pawn queries were generating a full reversible exact-position key at every board, then decoding its bitboards. The separate research/p3-material-replay patch adds a borrowed mainline visitor on the existing Pattern type, using only the required GigaChess masks, popcounts and turn. Native material/pawn mainline queries now read the fixed header identity and borrowed moves2 frame, with record eligibility checked first; variation scope retains the original key-based walker. Original Pattern::visit_hits remains a semantic reference. No storage-format change and no new production table. Seven local targeted tests passed, including equality of first/all Hit vectors and work counters across 59 patterns and the rich fixture set; native advanced CLI type-check passed. Strict index Clippy and format gates run before commit. The focused official smoke/4 workflow uses the previous verified corpus and requires the original key-based ordered membership, exact totals, counted pages and first/all occurrence digests to agree before timing each of the four material/pawn workloads. It does not re-run the complete previous study or cancel ongoing jobs. New speed measurements remain pending; compare independently hosted absolute times with due caution. P0 may review this small patch separately after PR #4 consolidation.

## Completed material/pawn and single-worker native gates

The focused official LMDB 1.0.3 run 47309728252 (commit 2e88026, 25k, four workers) completed successfully: 72 timing/profile records, exact canonical/mapping hash checks, and all four controls' ordered membership, first/all occurrence digests, totals and counted pages equal to the pre-optimization key-based visitor's archived results. All eight correctness jobs (47309728290) passed, including Linux x64/ARM, Windows, macOS and feature boundaries. The single-worker smoke job in 47307179400 also completed with complete=true and 1,862 timing/profile records. Both reports are archived as verified compressed originals and summaries.

| Material/pawn control | Direct median ms | Sparse median ms | Sparse p95 ms | Terminal profile median ms | Matches |
|---|---:|---:|---:|---:|---:|
| Queenless | 39.940 | 23.120 | 25.138 | 23.307 | 10794 |
| No white rook, variations | 261.383 | 93.484 | 106.527 | 90.815 | 6771 |
| Eight white pawns | 7.075 | 10.768 | 11.237 | 10.891 | 25000 |
| e4 pawn structure | 29.730 | 24.754 | 27.215 | 24.891 | 14344 |

The older key-based sparse measurements were 99.895, 95.782, 20.653 and 93.026 ms respectively (47307179400 smoke/4). Different hosted machines: these are screening improvements, not a paired causal speedup. The unchanged variation control is a useful sanity check. No persistent layout change: all three built file sizes exactly match the prior report. Material/pawn controls are PlyByte extensions, not CBVault comparisons.

Single-worker same-runner CBVault vs sparse+early32+terminal warm full IDs: rare 84.920 vs 12.364 ms; mirror-horizontal 89.826 vs 14.195; mirrored/or/exclude/persistence 119.556 vs 13.076; ending-plus-position 87.737 vs 13.420; variation 72.421 vs 65.269; initial 4.300 vs 29.140 (direct 11.503). This reinforces query-selective summary use and the one-byte ending classification. Do not enable speculative per-record prefix or summary decoding on broad initial/material searches. The integrated automatic planner remains P0's responsibility.

P0's local consolidation commit fd8cc5d includes reviewed PRs 3 and 4; the isolated material/pawn patch 2e88026 is qualified for selective adoption after resolving P0's concurrent compact-record changes. P3 does not modify P0's worktree. The outstanding original million/scale jobs and optimized rich job are still in progress at this checkpoint. Their incomplete state is not a failed or passed gate. No new large-scale experiment is required until those reports complete.
