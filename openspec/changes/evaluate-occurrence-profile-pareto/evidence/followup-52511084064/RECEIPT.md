# Paired rich 100k follow-up — combined candidate HOLD

Hosted [52511084064](https://github.com/forceply/plybyte/actions/runs/52511084064), exact runtime 652d679b1c43fe21f02943bd5a92c1afce3a3481 and workflow-only 04fa1dc2de2ef4b106cc2b120b2daac06dd5c96d. baseline9a061570 with same read-only seal accessor/harness. Both actual Linux x64 and ARM64 jobs passed. Initial run52510113644 failed at newer Clippy on three pre-existing modulo expressions, no paired work executed; subsequent gate uses existing strict MSRV Clippy. Archive per-artifact SHA256 manifests verified (relative evidence prefix removed upon download). x64 artifact18142195102 sha256:854a2e9d6455bc4e89fbd1fc9f07978c77ca86048926c6998ed9a582b420bb24; ARM18141119289 sha256:d93bbcf3d6007f585d6b5d7aa1911a0d480839a280d407969e3fd701d7b403d5.

All 12 actual independently built copies (three paired interleaved blocks on each architecture) have exact full XOR seal 80e997f57c69b11490e94b05b443c4008f6fdc14f4123833d00a29785977da77, exact logical SHA256 591c66b0f7e69bd13f08af96c8affcac447df657574c4a64cf0ff2ed816c9cae, 4552 selected positions, 216571904 compacted bytes. All scoped witness/page/explorer digests, restored edit digest/witnesses, pre-cancel and reopen verified. HWM approximately 1.633 million KiB on both arms. Whole ready-verified time includes construction and independent verification, not instrumented split phases; no attribution beyond measured combined candidate.

Ratios = baseline/candidate geometric means of three paired full-build times or per-process seven-repetition lane medians; two-sided t(2) log-ratio confidence intervals. Above 1 faster.

| Workload | x64 ratio [95% CI] | ARM64 ratio [95% CI] |
|---|---:|---:|
| Whole ready verified |1.1007 [1.0943,1.1071]|1.0879 [.9835,1.2035]|
| Record witness e4 32 |1.2631 [1.2549,1.2714]|1.2131 [1.2054,1.2208]|
| Complete witness e4 |.9635 [.9365,.9914]|.9718 [.9633,.9804]|
| All-variation page e4 |.9283 [.9216,.9350]|.9437 [.9391,.9483]|
| Ordinary opening e4 |.9927 [.9830,1.0024]|1.0127 [1.0060,1.0194]|
| Five long pages e4 |.9238 [.9221,.9254]|.9408 [.9383,.9433]|
| Finite first record witness e4 |1.2628 [1.2586,1.2671]|1.2128 [1.2071,1.2185]|

x64 middle block verified-ready57.508→52.249s, ARM62.595→57.896s. Individual record e4 x64 median-of-three20.413→16.144ms, ARM25.754→21.208ms. Still far slower than previous independent Balanced 100k screen (~0.739ms, not a same-run ratio). x64 page medians5.871→6.328ms; long page9.189→9.944ms. These material confirmed regressions block combined source regardless of green workflow. Selective reader likely causes legacy full-decode code-shape regression via newly shared unpack_hit; not isolated experimentally yet. Individually isolate sketch-only, retaining original full decoder. Consider 1M qualification only for no-regression sketch-only source. No new profile/cap/default or release. Keep Extended distinct.
