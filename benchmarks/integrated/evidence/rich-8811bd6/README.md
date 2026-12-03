# Verified rich integration evidence

Source: `8811bd6e29c298a436eaf94bb71bf907b76ba8c9`
CI: https://github.com/itshak/plybyte/actions/runs/47203082043
Corpus: 100,000 games, 6,717,385 mainline plies; canonical SHA-256 `beab08c5d59e9a8fa7e73ac38b4ea2e91ee96f690f076809f03ac08e33715d0c`.

| Pair | Baseline median (µs) | Candidate median (µs) | Median paired speedup |
|---|---:|---:|---:|
| header-lmdb | 883.044 | 157.100 | 5.627× |
| body-packed | 1905.726 | 1599.707 | 1.191× |
| hybrid-filtered | 25292.336 | 23601.269 | 1.043× |
| column-body-vortex | 26236.950 | 19892.299 | 1.325× |
| column-body-lance | 26311.031 | 25099.628 | 1.074× |
| metadata-sqlite-indexed | 64249.671 | 12087.094 | 5.337× |
| metadata-packed-v-indexed-sqlite | 12043.868 | 136839.128 | 0.088× |

7 comparable pairs, 70 successful process runs and 2,100 timing observations. Every full and timed result digest matches the independently derived plan.

Warm process operations; build, reopen and cursor setup excluded. Retrieval batches contain 128 fixed IDs. Columnar adapters use Python bindings; native Rust versus Python is an end-to-end comparison, not an isolated engine benchmark. The selective complex metadata predicate is not a general scan benchmark. No final production architecture selection.
