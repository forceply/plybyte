# Local direct native paired benchmark

Base a289b03439ba40f7846e9a75d4dae74e2f1e2f90; corrected planner 3e40df597f3abc1f1be2eff017d6ffef130fbb48. Rust 1.97.1, Linux x86-64, unoptimized dev profile, debug info disabled. Same 100,000-record Reference database and snapshot; LMDB runtime [1, 0, 3]. Seven timed reads per workload per binary, after an untimed read; sequential arms, not randomized. Corpus SHA-256 `aa9058ce697618d825052acff0b43cbeb18c1fc11e2e9547307f3b2763bb8560`. All six full page digests (including cursors) match.

| Workload | Old median ms | Corrected median ms | Speedup |
|---|---:|---:|---:|
| first_count_free | 895.247 | 12.648 | 70.78 |
| first_counted | 890.647 | 879.233 | 1.01 |
| next_count_free | 893.831 | 12.886 | 69.36 |
| exact_count_free | 0.361 | 0.352 | 1.02 |
| sorted_count_free | 1101.095 | 1071.966 | 1.03 |
| filtered_count_free | 990.849 | 105.796 | 9.37 |

The public independent release-profile synthetic benchmark job passed in run 47606395206. The first cross-platform workflow failed on a pre-existing native-only spill fixture that unconditionally requested persistent-only 128-bit fingerprints; the new example also needed an explicit native feature gate for the cbvault-only boundary. Correct both without altering production storage behavior. Four all-features correctness platforms passed in run 47606395154. Re-run normal CI on the corrected branch.

No application dependency change. These are native timings, not new application-end-to-end measurements. The legacy application evidence remains unchanged.
