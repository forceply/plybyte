# Source-only 0.3.1 consolidation receipt (registry hold)

Exact measured runtime source 5c8d492eff0b9cf93d4a7027514c2ddf772c12dc. Current registry lock is intentionally the original single GigaChess0.6.0 / PgnVault0.3.2 core and driver / CBVault0.9.1 + its PgnVault0.2 core chain. No dependency changes or release. Shared-sketch source only, no changes to cap, selector codec, query API, default, archive layout or logical schema.

[Counted combined pages52543949837](https://github.com/forceply/plybyte/actions/runs/52543949837) 6/6, [paired name52543955716](https://github.com/forceply/plybyte/actions/runs/52543955716) 6/6. Independent 7,280 raw samples (3,920 counted /3,360 names), four interleaved blocks with seven samples per arm. Across every block exact ordered IDs, full header digest, cursor/more and total confirmed. Both matrices compare immutable published v0.3.0 da84f559; 25k/100k/1M, both x64/ARM. All 12 uploaded archive SHA256s independently matched provider metadata, all raw file manifests and source IDs matched. See artifact TSVs. Median wall ms from raw measurements:

| 1M Balanced workload | x64 base / candidate | ARM base / candidate |
|---|---:|---:|
| All counted page+headers | 327.532 / 0.026439 | 328.896 / 0.023740 |
| All exact count | 319.314 / 0.002389 | 320.028 / 0.002104 |
| All next counted page | 325.705 / 0.027000 | 331.004 / 0.023524 |
| Either-name filter (combined harness) | 1241.782 / 780.577 | 1375.625 / 854.632 |
| Either broad counted (name harness) | 921.799 / 579.072 | 1156.209 / 663.472 |
| Either known free (name harness) | 2.479 / 1.402 | 3.125 / 1.662 |

Prior repeated x64 count-free/Games-counted micro-lane increases at original combined source were 16–37 µs. This independently constructed successor has smaller but persisting x64 median increases: 1M +9.27/+5.21 µs; 100k +3.43/+0.34 µs. 25k compact Games-counted +6 µs; 25k Balanced Games-counted p95 ratio1.765. 1M x64 all-free/Games-counted geometric paired ratios1.258/1.226, p95 ratios1.168/1.318; ARM medians neutral/slightly faster. Do not claim universal zero regression; these tiny absolute costs need disclosure. Counted union-year unchanged lane paired ratios within 3% of baseline across all tiers; name unchanged lanes generally near-neutral, highest paired3.2% (single-name 25k ARM p95 +13.8%). The earlier known-name free tail issue was not reproduced. Full exact registry successor must recheck guards.

## Independent Extended construction pairing

[Standard 1M consolidated sketch52543951387](https://github.com/forceply/plybyte/actions/runs/52543951387) 2/2. Exact baseline a711f478, same immutable source as previous counted/name consolidation, both arms receive identical disposable research-only seal instrumentation and benchmark harness, never included in production package. All 12 independently constructed databases exact occurrence seal 8f684919df1d2e4c1bd001081ac54ece82e69d64a8ce097fb24f7d807063adae, logical SHA256 f163a6dd2e315a0f29aebeca491256b3c364838c1e0a2b23dfa5efd4967539d5, 30,750 selected keys and 890,146,816 compacted bytes. Every witness, page, opening, five-page and finite record digest matches. All eight replace/restore cycles per copy, exact restored witness, cancel atomicity, and reopen verification matched. Both archive SHA256s and all raw files verified.

Three interleaved process blocks, seven samples per warm lane. Ratios geometric mean base/candidate with two-sided t(2) log-ratio 95% interval; larger is better. Median of three process medians for timing phases.

| Phase/workload | x64 ratio [95% CI] | ARM ratio [95% CI] |
|---|---:|---:|
| Whole verified-ready | 1.104 [1.010,1.207] | 1.094 [1.048,1.142] |
| Profile construction | 1.173 [1.099,1.253] | 1.150 [1.096,1.208] |
| Verify and close | 1.005 [.852,1.185] | 1.017 [.989,1.046] |
| Individual e4 witnesses32 | .951 [.939,.963] | 1.001 [.981,1.021] |
| Complete e4 witnesses | .977 [.872,1.094] | 1.003 [.973,1.035] |
| All-variation counted page | .974 [.924,1.026] | .993 [.977,1.009] |
| Ordinary opening | .989 [.936,1.045] | 1.021 [.948,1.100] |
| Five long pages | .967 [.920,1.016] | 1.002 [.993,1.012] |
| Finite first record witnesses | .986 [.930,1.047] | 1.004 [.974,1.035] |

Actual construction medians x64 131.465→110.267 s, ARM 118.369→103.456 s. Whole verified ready 207.673→189.067s / 197.837→181.640s. Whole process HWM ~5.96M KiB unchanged. One x64 per-game witness32 lane has conclusive adverse direction (8.935→9.453ms, ~5.8% median increase, paired 5.2%); ARM near neutral. Other warm lanes and edit timing inconclusive, no correctness regression. Keep build-only claim; no claim all query paths faster. Inspect stable adverse direction again on exact registry-converged source; no unmeasured query-path workaround.

## Correctness and release disposition
[Correctness52543950924](https://github.com/forceply/plybyte/actions/runs/52543950924) final attempt2: 12/13 passed. First attempt both macOS jobs canceled before any runner steps (ARM162568655607, Intel162568655844; runner_id=0). One bounded failed-only retry: Intel162620270566 actually completed required formatting, PGN architecture, strict Clippy, workspace tests and dual-LMDB audits successfully (16:01:40–16:09:54 UTC). ARM162620270140 canceled again before any runner steps (runner_id=0, empty runner_name, zero steps; 16:16:35 UTC). No further same-run retries; no native ARM test result inferred. Strict OpenSpec, format and shared PGN guard already pass. **Not release-ready:** exact new registry PgnVault and CBVault prerequisites unchanged. Do not publish from this source-only branch. Final registry version, six platform correctness, archive/consumer parity, exact workloads, and release authorization remain open.
