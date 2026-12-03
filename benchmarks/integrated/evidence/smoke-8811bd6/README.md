# Verified smoke integration evidence

Source: `8811bd6e29c298a436eaf94bb71bf907b76ba8c9`
CI: https://github.com/itshak/plybyte/actions/runs/47203082043
Corpus: 25,000 games, 1,648,722 mainline plies; canonical SHA-256 `21acf1bf500d87e3bc5d04fa149961c4a6519763dc3540d57f0efa90d0f4a001`.

| Pair | Baseline median (µs) | Candidate median (µs) | Median paired speedup |
|---|---:|---:|---:|
| header-redb | 434.104 | 158.128 | 2.754× |
| header-lmdb | 433.086 | 115.740 | 3.817× |
| header-duckdb | 432.916 | 32555.441 | 0.013× |
| header-packed | 431.012 | 283.667 | 1.519× |
| body-packed | 1357.053 | 373.120 | 3.657× |
| index-filtered-meta | 48293.556 | 3534.961 | 13.551× |
| index-rare-sparse | 4.407 | 8.367 | 0.523× |
| combined-filtered | 5017.865 | 3447.624 | 1.465× |
| hybrid-aggregate | 2310.345 | 2.491 | 936.033× |
| hybrid-filtered | 3468.740 | 3213.296 | 1.080× |
| hybrid-spill-rare | 8.653 | 8.355 | 1.029× |
| column-body-arrow-zstd | 17534.131 | 24816.233 | 0.710× |
| column-body-vortex | 16897.571 | 16253.032 | 1.045× |
| column-body-lance | 16901.489 | 18010.046 | 0.936× |
| column-body-hybrid-zstd | 17319.176 | 20958.988 | 0.815× |
| column-header-arrow | 275.884 | 1486.899 | 0.185× |
| metadata-sqlite-indexed | 10798.487 | 4501.061 | 2.406× |
| metadata-redb-indexed | 7343.925 | 3901.639 | 1.878× |
| metadata-lmdb-indexed | 5792.560 | 1366.765 | 4.250× |
| metadata-duckdb-indexed | 13355.238 | 32868.916 | 0.404× |
| metadata-packed-v-indexed-sqlite | 4507.083 | 23269.031 | 0.195× |

21 comparable pairs, 210 successful process runs and 6,300 timing observations. Every full and timed result digest matches the independently derived plan.

Warm process operations; build, reopen and cursor setup excluded. Retrieval batches contain 128 fixed IDs. Columnar adapters use Python bindings; native Rust versus Python is an end-to-end comparison, not an isolated engine benchmark. The selective complex metadata predicate is not a general scan benchmark. No final production architecture selection.
