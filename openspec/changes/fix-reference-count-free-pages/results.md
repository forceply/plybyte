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


## Follow-up: remove the unrestricted primary-ID prepass

On the same previously generated snapshot, retain the first-fix binary as
an independent repeat and measure the final lazy count-free scan candidate.
The counted path remains on the qualified first-fix traversal. All six
page digests and cursors match across the original, repeated first-fix and
final lazy binaries. Seven measurements per workload, sequential arms
rather than randomized paired repetitions; no general performance claim
for the small observed changes in counted/sorted/filtered workloads.

| Workload | Original ms | First fix repeat ms | Final lazy ms | Original/final |
|---|---:|---:|---:|---:|
| first_count_free | 895.247 | 13.040 | 0.209 | 4292.91 |
| first_counted | 890.647 | 897.740 | 847.796 | 1.05 |
| next_count_free | 893.831 | 13.167 | 0.380 | 2352.16 |
| exact_count_free | 0.361 | 0.357 | 0.346 | 1.04 |
| sorted_count_free | 1101.095 | 1115.718 | 1035.443 | 1.06 |
| filtered_count_free | 990.849 | 107.096 | 94.611 | 10.47 |

The unrestricted first page now consumes 21 primary IDs and decodes 21
headers (including lookahead). A focused fallible iterator test injects a
storage error on entry 22: the 20-row first page succeeds without consuming
it, counted and subsequent pages propagate the error. Local native lab
16/16 and native preview 22/22 passed. No cursor or storage format change.

The earlier independent public release benchmark on a separate generated
fixture measured 88.170 -> 0.986 ms first-page latency, 88.072 -> 0.975 ms
next-page latency, and 74.674 -> 8.346 ms filtered first-page latency, with
all six digests equal (run 47606395206). This is evidence for the first
fix, not the new lazy candidate. The final candidate requires its own CI.

## Final public CI

Qualified ba7376e3cde682872482d46da3418f7e0c31952d: paired benchmark and Linux/macOS/Windows lab and native tests (47607462501), all eight correctness/feature jobs (47607462500), Tantivy candidate (47607462555) passed. Independent generated 100k fixture release profile; all six page digests equal.

| Workload | Original ms | Final ms | Speedup |
|---|---:|---:|---:|
| first_count_free | 124.196139 | 0.028894 | 4298.34 |
| first_counted | 123.766637 | 98.200040 | 1.26 |
| next_count_free | 124.056347 | 0.042369 | 2928.00 |
| exact_count_free | 0.032692 | 0.031750 | 1.03 |
| sorted_count_free | 162.158724 | 160.992643 | 1.01 |
| filtered_count_free | 105.341948 | 10.271326 | 10.26 |

P0 integrated the pagination changes into the separate convergence branch in 8345f03. Practical application adoption remains coordinated and the qualified dependency is unchanged.
