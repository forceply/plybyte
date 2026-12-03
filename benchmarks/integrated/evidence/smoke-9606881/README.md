# Verified integration smoke evidence

Source revision: 96068812cd9852576f0a0c87a9451203049362eb
CI: https://github.com/itshak/plybyte/actions/runs/47200209499
Cross-platform: https://github.com/itshak/plybyte/actions/runs/47200209638

25,000 games; 1,648,722 mainline plies. Five alternating pairs per case, 30 timed typed operations per process, 80 successful process observations and 2,400 individual timings. Full and timed result oracle digests matched. All nine P3 modes and four P1 engines passed the original rich semantic integration tests.

| Case | Baseline median (µs) | Candidate median (µs) | Median paired speedup |
|---|---:|---:|---:|
| header-redb | 432.918 | 154.815 | 2.792x |
| header-lmdb | 433.906 | 118.341 | 3.672x |
| header-duckdb | 434.966 | 26524.644 | 0.016x |
| header-packed | 431.876 | 275.884 | 1.573x |
| body-packed | 1333.974 | 368.099 | 3.655x |
| index-filtered-meta | 45935.796 | 3233.944 | 14.187x |
| index-rare-sparse | 4.291 | 7.925 | 0.540x |
| combined-filtered | 4287.846 | 3237.579 | 1.326x |

Retrieval means batch of 128 fixed sorted random IDs, not one record. P1 physical API uses point reads, including a separate DuckDB query per ID; do not infer columnar/analytical engine inferiority. P1 semantic Snapshot adapter still materializes games and is not used for measured raw retrieval. redb read transactions do not imply a native read-only open. P3 indexes rebuild outside measured intervals. Resource sizes are reported as scratch file bytes and approximate payload, not process RSS. No optimized native metadata SQL baseline, no Arrow/Vortex/Lance registered comparison, no durability/performance ranking, no competitors.

Exact candidate source pins are in the integration README. This evidence records the tested source revision, not the subsequent evidence-only commit.
