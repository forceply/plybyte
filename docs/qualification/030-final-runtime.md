# PlyByte 0.3.0 — final runtime qualification evidence

Runtime candidate: `2fa4577535b2233238e8b5da721f46a78255e738`. All measurements below use this immutable runtime; no cross-run timing ratios. Raw evidence is retained in the linked GitHub Actions artifacts. Package identity and final owner release decision are separate.

## Profile matrix

[Production profile matrix](https://github.com/forceply/plybyte/actions/runs/52283859961) and [durability](https://github.com/forceply/plybyte/actions/runs/52283855416). All profiles retain identical logical and query/witness semantics. MB is decimal. Ready + verified includes construction, not just opening.

### 100,000 records

| Profile | Compacted MB | Ready + verified (s) | Covered occurrence positions |
| --- | --- | --- | --- |
| compact | 147.54 | 4.06 | 0 |
| balanced | 203.84 | 26.44 | 0 |
| extended | 216.57 | 57.86 | 4552 |

| Workload (median ms) | Compact | Balanced | Extended |
| --- | --- | --- | --- |
| meta_selective_event | 29.679 | 0.220 | 0.196 |
| meta_year | 23.284 | 0.110 | 0.078 |
| exact_dense_e4 | 57.852 | 0.054 | 0.032 |
| exact_sparse_ply12 | 1696.683 | 0.339 | 0.324 |
| exact_deep_singleton | 1689.771 | 0.137 | 0.129 |
| exact_absent | 1703.451 | 0.159 | 0.142 |
| exact_finite_window | 57.870 | 1.672 | 1.647 |
| material_three_queens | 1888.942 | 1894.575 | 1894.223 |
| opening_e4_ordinary | 633.300 | 82.340 | 82.452 |
| opening_e4_prepared | 219.214 | 36.927 | 37.397 |
| opening_e4_filtered_event_prepared | 147.141 | 30.420 | 30.458 |
| opening_sparse_ordinary | 1295.410 | 0.209 | 0.162 |
| witness_dense_e4_all | 1769.021 | 1067.305 | 9.230 |
| witness_dense_e4_finite_main | 84.581 | 57.959 | 8.595 |
| witness_game_sweep_32 | 57688.404 | 114.847 | 5.571 |
| witness_deep_singleton_batch16 | 28972.844 | 2.735 | 2.766 |
| witness_absent | 1807.084 | 0.151 | 0.147 |

Process high-water RSS 1598.7 MiB across all profiles; peak scratch 0.78 GB. Prepared matrix timings include preparation/first calculation rather than isolated warm cache hits.

### 1,000,000 records

| Profile | Compacted MB | Ready + verified (s) | Covered occurrence positions |
| --- | --- | --- | --- |
| compact | 407.19 | 11.77 | 0 |
| balanced | 666.48 | 115.96 | 0 |
| extended | 890.15 | 247.71 | 30750 |

| Workload (median ms) | Compact | Balanced | Extended |
| --- | --- | --- | --- |
| meta_selective_event | 399.297 | 0.228 | 0.215 |
| meta_year | 312.569 | 0.112 | 0.088 |
| exact_dense_e4 | 748.308 | 0.080 | 0.062 |
| exact_sparse_ply12 | 6795.273 | 0.523 | 0.518 |
| exact_deep_singleton | 6797.154 | 0.343 | 0.323 |
| exact_absent | 6793.932 | 0.330 | 0.311 |
| exact_finite_window | 735.499 | 17.373 | 17.341 |
| material_three_queens | 8003.848 | 8027.424 | 8016.268 |
| opening_e4_ordinary | 7224.413 | 986.499 | 990.860 |
| opening_e4_prepared | 2515.935 | 424.021 | 430.036 |
| opening_e4_filtered_event_prepared | 1828.252 | 480.389 | 480.066 |
| opening_sparse_ordinary | 13251.662 | 0.762 | 0.704 |
| witness_dense_e4_all | 7143.353 | 4038.639 | 63.313 |
| witness_dense_e4_finite_main | 1012.239 | 669.145 | 63.342 |
| witness_game_sweep_32 | not run | 5270.083 | 89.093 |
| witness_deep_singleton_batch16 | not run | 3.284 | 3.191 |
| witness_absent | 6985.033 | 0.332 | 0.333 |

Process high-water RSS 5827.4 MiB across all profiles; peak scratch 2.85 GB. Prepared matrix timings include preparation/first calculation rather than isolated warm cache hits.

### Durability — 100,000 records
Restored logical SHA-256 `591c66b0f7e69bd13f08af96c8affcac447df657574c4a64cf0ff2ed816c9cae` and query/witness SHA-256 `c5f00563c25ce6e945caa11fcb38b0feda96bb394807f862a40c8949a8809cd3` match across all profiles.

| Profile | Single replace median / p95 ms | 256 insert ms | Batch delete ms |
| --- | --- | --- | --- |
| compact | 0.382 / 0.634 | 13.7 | 5.845 |
| balanced | 1.407 / 2.229 | 95.895 | 71.223 |
| extended | 1.831 / 3.126 | 168.488 | 141.609 |

### Durability — 1,000,000 records
Restored logical SHA-256 `f163a6dd2e315a0f29aebeca491256b3c364838c1e0a2b23dfa5efd4967539d5` and query/witness SHA-256 `f76c5f7b585c6e9e105f841b732acb9f211368ce66c7aacef0eb313ee76cd985` match across all profiles.

| Profile | Single replace median / p95 ms | 256 insert ms | Batch delete ms |
| --- | --- | --- | --- |
| compact | 0.522 / 0.907 | 5.608 | 2.607 |
| balanced | 1.531 / 2.071 | 79.346 | 67.681 |
| extended | 1.938 / 2.854 | 111.619 | 160.169 |

## Shared PGN interchange

[Six paired jobs](https://github.com/forceply/plybyte/actions/runs/52283848687) compare prior local PGN implementation with exact registry PgnVault 0.3.2. Read is bounded full typed records; write is timed emission, excluding read. Full logical digests match, not formatting bytes. Rich synthetic parity mode includes additional overhead and is not a generic read/write timing; its total elapsed time was slower on both architectures despite faster isolated read and emit phases. The registry-backed candidate also used more peak RSS (bounded read remains in the low single-digit MiB range).

| Runner/corpus | Games | Read speedup | Write speedup | Full semantic SHA-256 |
| --- | --- | --- | --- | --- |
| ubuntu-24.04-arm-lichess-121k | 121332 | 3.943× | 2.774× | 3c7ce205550510707f09f2bffe69b03ce4cdf2ebcb158acd0cf891b6e63d1cc0 |
| ubuntu-24.04-arm-lichess-1m | 1000056 | 3.498× | 2.682× | 4849e62c8305b23393aa11d3de6bbbf64183ecdb05007ff7e3189d5d60648a43 |
| ubuntu-24.04-arm-rich-100k | 100000 | 2.269× | 2.100× | 91ffdf766f01b7a29548ae1c08ecb1d1f5b2b7c8dc1f1b07cac73c6bf68255bc |
| ubuntu-24.04-lichess-121k | 121332 | 4.022× | 3.179× | 3c7ce205550510707f09f2bffe69b03ce4cdf2ebcb158acd0cf891b6e63d1cc0 |
| ubuntu-24.04-lichess-1m | 1000056 | 3.501× | 2.806× | 4849e62c8305b23393aa11d3de6bbbf64183ecdb05007ff7e3189d5d60648a43 |
| ubuntu-24.04-rich-100k | 100000 | 2.187× | 2.057× | 91ffdf766f01b7a29548ae1c08ecb1d1f5b2b7c8dc1f1b07cac73c6bf68255bc |

## Native real-corpus driver comparison

[Real-corpus comparison](https://github.com/forceply/plybyte/actions/runs/52283848651), public fixture only. Every starting Board96/mainline move is hashed; counted queries compare exact totals and first 25 ordered game ordinals, and opening continuation counts. Rich proprietary annotations are not claimed as lossless: coverage receipts report unsupported codes, unrepresented items and symbol roles. 15 warmed repeats after identity catalogue; OS cache uncontrolled. Decode/build/open measurements are single observations; process peak RSS includes build/open/catalogue/decode.

### 100,000 records

All mainline SHA-256: `29e24eb5f2edc337a8a397580a5a46bd54198a5cfbf9a0103bc16ca0da59a7f6`. Counted e4 hits: 59449, Elo >=2500 hits: 0, combined: 0.

| Arm | Stored MB | Peak RSS MiB | Decode all (s) |
| --- | --- | --- | --- |
| cbh | 90.23 | 91.0 | 4.836 |
| 2cbh | 181.13 | 174.0 | 4.754 |
| compact | 147.91 | 305.9 | 1.011 |
| balanced | 204.10 | 306.0 | 1.002 |
| extended | 216.83 | 1458.0 | 0.999 |

| Warm median ms | cbh | 2cbh | compact | balanced | extended |
| --- | --- | --- | --- | --- | --- |
| all | 1.541076 | 1.988871 | 0.001293 | 0.001743 | 0.001893 |
| e4 | 26.396949 | 31.966240 | 91.442705 | 0.028052 | 0.030156 |
| opening_e4 | 643.865509 | 615.180696 | 802.309099 | 110.644777 | 112.678386 |
| opening_e4_prepared | 1.959192 | 3.941720 | 0.001953 | 0.002455 | 0.002545 |
| opening_root | 69.912874 | 88.393842 | 0.009628 | 0.010479 | 0.010439 |
| opening_root_prepared | 3.118790 | 6.371553 | 0.001924 | 0.002445 | 0.002545 |
| root | 12.766303 | 22.389909 | 0.001332 | 0.001863 | 0.001983 |
| white_elo_2500 | 1.194990 | 1.182865 | 33.362506 | 0.002275 | 0.002534 |
| white_elo_2500_and_e4 | 3.168302 | 4.161453 | 32.199850 | 0.244655 | 0.245627 |

| Prepared e4 | Preparation ms | First aggregate ms | Repeat median ms | Retained bytes |
| --- | --- | --- | --- | --- |
| cbh | 214.413107 | 2.047407 | 1.959192 | 1048856 |
| 2cbh | 207.580600 | 4.286221 | 3.941720 | 1048856 |
| compact | 237.196167 | 46.273890 | 0.001953 | 1050816 |
| balanced | 4.318124 | 44.685973 | 0.002455 | 1050816 |
| extended | 4.354963 | 43.526067 | 0.002545 | 1050816 |

PlyByte 2CBH import coverage: `{"language_labels_not_stored": 0, "metadata_coverage_incomplete": true, "record_text_relocated": 0, "source_items": 2573938, "symbol_items": 1545927, "symbol_roles_not_stored": 1545927, "text_decoding_fallback": 0, "text_items": 675476, "unrepresented_items": 352535, "unresolved_attachments": 0, "unsupported_codes": {"33": 67147, "36": 92968, "39": 31335, "4": 57853, "5": 71188, "7": 32044}}`.

### 25,000 records

All mainline SHA-256: `d6316b41ea0c266f4e58417824bcac0d9454301dedc6721b8c129fdeba344964`. Counted e4 hits: 14219, Elo >=2500 hits: 40, combined: 19.

| Arm | Stored MB | Peak RSS MiB | Decode all (s) |
| --- | --- | --- | --- |
| cbh | 9.36 | 14.6 | 0.205 |
| 2cbh | 45.86 | 46.9 | 0.234 |
| compact | 11.49 | 62.4 | 0.064 |
| balanced | 19.83 | 62.5 | 0.063 |
| extended | 21.03 | 189.6 | 0.063 |

| Warm median ms | cbh | 2cbh | compact | balanced | extended |
| --- | --- | --- | --- | --- | --- |
| all | 0.250189 | 0.387041 | 0.000911 | 0.001250 | 0.001224 |
| e4 | 3.277091 | 4.576166 | 14.712976 | 0.015478 | 0.015528 |
| opening_e4 | 114.356059 | 104.005686 | 177.731667 | 18.776153 | 18.796043 |
| opening_e4_prepared | 0.382635 | 0.723105 | 0.001419 | 0.001701 | 0.001740 |
| opening_root | 9.580308 | 12.534131 | 0.007137 | 0.007602 | 0.007644 |
| opening_root_prepared | 0.620556 | 1.246059 | 0.001426 | 0.001763 | 0.001754 |
| root | 1.817698 | 2.991833 | 0.000978 | 0.001279 | 0.001246 |
| white_elo_2500 | 0.199691 | 0.210142 | 5.373268 | 0.004794 | 0.004722 |
| white_elo_2500_and_e4 | 0.488088 | 0.779651 | 5.408015 | 0.175396 | 0.175232 |

| Prepared e4 | Preparation ms | First aggregate ms | Repeat median ms | Retained bytes |
| --- | --- | --- | --- | --- |
| cbh | 38.375421 | 0.422273 | 0.382635 | 262424 |
| 2cbh | 34.875230 | 0.954698 | 0.723105 | 262424 |
| compact | 52.088912 | 8.309827 | 0.001419 | 264384 |
| balanced | 0.905942 | 7.457374 | 0.001701 | 264384 |
| extended | 0.926331 | 7.507996 | 0.001740 | 264384 |

PlyByte 2CBH import coverage: `{"language_labels_not_stored": 0, "metadata_coverage_incomplete": true, "record_text_relocated": 0, "source_items": 50732, "symbol_items": 9779, "symbol_roles_not_stored": 9779, "text_decoding_fallback": 0, "text_items": 6972, "unrepresented_items": 33981, "unresolved_attachments": 0, "unsupported_codes": {"36": 23796, "39": 8893, "4": 551, "5": 741}}`.

### 1,000,000 records

All mainline SHA-256: `e5432d082ed1097e8d9666b9bf1885ad17d447da1a983d4bfde97dd077c54e44`. Counted e4 hits: 559527, Elo >=2500 hits: 1635, combined: 611.

| Arm | Stored MB | Peak RSS MiB | Decode all (s) |
| --- | --- | --- | --- |
| cbh | 338.91 | 319.1 | 11.117 |
| 2cbh | 981.58 | 893.4 | 13.073 |
| compact | 408.20 | 1265.8 | 4.049 |
| balanced | 667.36 | 1265.6 | 4.105 |
| extended | 891.03 | 5440.7 | 4.060 |

| Warm median ms | cbh | 2cbh | compact | balanced | extended |
| --- | --- | --- | --- | --- | --- |
| all | 15.538670 | 20.302708 | 0.001243 | 0.002013 | 0.002064 |
| e4 | 238.099061 | 290.613975 | 945.499671 | 0.040977 | 0.042850 |
| opening_e4 | 6334.953670 | 6199.756060 | 8942.856778 | 1190.418985 | 1187.407427 |
| opening_e4_prepared | 20.062348 | 42.213193 | 0.001994 | 0.002696 | 0.002785 |
| opening_root | 613.137985 | 817.507823 | 0.010379 | 0.011361 | 0.011472 |
| opening_root_prepared | 30.814561 | 64.038369 | 0.002014 | 0.002705 | 0.002845 |
| root | 103.526749 | 199.581437 | 0.001352 | 0.002114 | 0.002114 |
| white_elo_2500 | 12.049396 | 13.801715 | 368.826883 | 0.075270 | 0.075581 |
| white_elo_2500_and_e4 | 33.003681 | 42.344407 | 370.927470 | 3.200027 | 3.164789 |

| Prepared e4 | Preparation ms | First aggregate ms | Repeat median ms | Retained bytes |
| --- | --- | --- | --- | --- |
| cbh | 2135.222252 | 19.885647 | 20.062348 | 16777496 |
| 2cbh | 2058.637868 | 42.340202 | 42.213193 | 16777496 |
| compact | 2519.358548 | 470.734200 | 0.001994 | 16779552 |
| balanced | 40.291011 | 463.027353 | 0.002696 | 16779552 |
| extended | 41.153193 | 463.270445 | 0.002785 | 16779552 |

PlyByte 2CBH import coverage: `{"language_labels_not_stored": 0, "metadata_coverage_incomplete": true, "record_text_relocated": 0, "source_items": 2032559, "symbol_items": 394143, "symbol_roles_not_stored": 394143, "text_decoding_fallback": 0, "text_items": 285956, "unrepresented_items": 1352460, "unresolved_attachments": 0, "unsupported_codes": {"36": 946071, "39": 351913, "4": 24661, "5": 29815}}`.

## Portable external engines

Same legal normalized mainline projection within each comparison; exact count and first 25 ordered ordinals checked against the independent oracle, not full annotation or full membership parity. Warm medians (ms); no GUI responsiveness or cross-run comparison. Brett has cached all/event lookups and wins these cells. Official SCID wins the unfiltered counted page.

### [external-realistic-scid-retry-scid-100000](https://github.com/forceply/plybyte/actions/runs/52283864298)

official SCID 4a0d935680980ef135db089d7292bac18f76b1ca

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| balanced | 0.002294 | 0.004337 | 0.001562 | 0.023705 |
| compact | 0.001512 | 19.430410 | 0.001002 | 55.154919 |
| extended | 0.001442 | 0.004106 | 0.001502 | 0.025027 |
| official-scid | 0.000120 | 0.613492 | 0.077514 | 1.715603 |
| scidvault | 2.288097 | 0.696889 | 260.449564 | 263.929481 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

### [external-realistic-scid-retry-scid-25000](https://github.com/forceply/plybyte/actions/runs/52283864298)

official SCID 4a0d935680980ef135db089d7292bac18f76b1ca

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| balanced | 0.002023 | 0.004478 | 0.002044 | 0.026750 |
| compact | 0.001232 | 6.634737 | 0.001312 | 15.996216 |
| extended | 0.001803 | 0.004448 | 0.001863 | 0.025547 |
| official-scid | 0.000161 | 0.202227 | 0.029495 | 0.424402 |
| scidvault | 0.799202 | 0.250909 | 78.206793 | 79.358153 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

### [external-realistic-aix-ruru-aix-100000](https://github.com/forceply/plybyte/actions/runs/52283868694)

En Croissant v0.16.2 5c5a83a2f419d028e4af355ed882f80852dd7972
Aix 13ea5fd6530028edbde6ad5de929ea8de1531737
En Croissant DuckDB wrapper 4acbea84794582c4cd962ee971a3d7a5dcb72e39; DuckDB v2.0.0

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| en-croissant-aix | 2.103424 | 1.848450 | 12.796880 | 15.683280 |
| balanced | 0.001312 | 0.003285 | 0.001292 | 0.014482 |
| compact | 0.001252 | 19.476981 | 0.000902 | 45.617168 |
| extended | 0.001462 | 0.003435 | 0.001342 | 0.015032 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

### [external-realistic-aix-ruru-aix-25000](https://github.com/forceply/plybyte/actions/runs/52283868694)

En Croissant v0.16.2 5c5a83a2f419d028e4af355ed882f80852dd7972
Aix 13ea5fd6530028edbde6ad5de929ea8de1531737
En Croissant DuckDB wrapper 4acbea84794582c4cd962ee971a3d7a5dcb72e39; DuckDB v2.0.0

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| en-croissant-aix | 2.486727 | 2.483962 | 7.256732 | 8.196585 |
| balanced | 0.001754 | 0.004398 | 0.001883 | 0.025358 |
| compact | 0.002394 | 6.770023 | 0.001313 | 16.647107 |
| extended | 0.001814 | 0.004348 | 0.001833 | 0.025598 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

### [external-realistic-aix-ruru-ruru-100000](https://github.com/forceply/plybyte/actions/runs/52283868694)

RuruChess 94adcdf7292df1fff3e6f6c4d25bc206bc44d229

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| balanced | 0.001242 | 0.003315 | 0.001353 | 0.015874 |
| compact | 0.001272 | 18.271524 | 0.000861 | 44.545137 |
| extended | 0.001272 | 0.003626 | 0.001332 | 0.014732 |
| ruruchess | 25.048276 | 3.166453 | 0.083976 | 0.045368 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

### [external-realistic-aix-ruru-ruru-25000](https://github.com/forceply/plybyte/actions/runs/52283868694)

RuruChess 94adcdf7292df1fff3e6f6c4d25bc206bc44d229

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| balanced | 0.002124 | 0.005471 | 0.002284 | 0.036609 |
| compact | 0.001333 | 6.676110 | 0.001303 | 15.928927 |
| extended | 0.002254 | 0.005831 | 0.002334 | 0.034736 |
| ruruchess | 11.700907 | 1.405609 | 0.093566 | 0.061206 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

### [external-realistic-brett-full-brett-100000](https://github.com/forceply/plybyte/actions/runs/52283872852)

official SCID 4a0d935680980ef135db089d7292bac18f76b1ca
Brett 61cf21fa7f9a05f7031df5287e20b04741d9a7be

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| balanced | 0.001382 | 0.004076 | 0.001432 | 0.024297 |
| brett | 0.000030 | 0.000190 | 60.644835 | 952.937617 |
| compact | 0.001482 | 20.163848 | 0.001031 | 55.741366 |
| extended | 0.001452 | 0.004157 | 0.001462 | 0.024477 |
| official-scid | 0.000130 | 0.822129 | 0.077176 | 1.693383 |
| scidvault | 0.626635 | 6.136471 | 262.062283 | 265.159425 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

### [external-realistic-brett-full-brett-25000](https://github.com/forceply/plybyte/actions/runs/52283872852)

official SCID 4a0d935680980ef135db089d7292bac18f76b1ca
Brett 61cf21fa7f9a05f7031df5287e20b04741d9a7be

| Engine | All | Event | Root | e4 |
| --- | --- | --- | --- | --- |
| balanced | 0.001442 | 0.003054 | 0.001402 | 0.015313 |
| brett | 0.000030 | 0.000200 | 12.790706 | 223.403327 |
| compact | 0.000932 | 5.349557 | 0.000982 | 11.306800 |
| extended | 0.001302 | 0.002995 | 0.001362 | 0.014953 |
| official-scid | 0.000090 | 0.242435 | 0.017486 | 0.312291 |
| scidvault | 0.135975 | 1.222703 | 59.805342 | 60.820402 |

Physical file sizes and peak RSS are distinct from latency; raw artifact includes per-arm GNU time and full file inventory.

## Prepared aggregate reuse (identical snapshot and selection)

[Dedicated paired jobs](https://github.com/forceply/plybyte/actions/runs/52283848651): 100K Lichess, 59,449 e4 games, eight alternating pairs and 15 warmed observations per arm, identical full statistics, counts and ranked first page. No first-query speedup promised.

| Runner | Uncached repeat | Cached repeat | Preparation uncached/cached | First uncached/cached | Additional retained bytes |
| --- | --- | --- | --- | --- | --- |
| Linux x64 | 17.823 ms | 2.074 µs | 3.935 / 3.941 ms | 18.419 / 18.131 ms | 1920 |
| Linux ARM64 | 11.978 ms | 2.112 µs | 4.869 / 4.880 ms | 12.072 / 12.163 ms | 1920 |

The optional bounded success-only memo belongs to the prepared snapshot handle. Stale snapshot, cancellation, error and no-spare-budget tests pass. New selection/snapshot requires fresh calculation.

## Verified raw artifact file digests

Recorded below for review and reproducibility; `environment.txt` in each group identifies the same runtime SHA. Hash lists supplied by the workflows were independently checked; where none was emitted, these are SHA-256 values of the downloaded summary and oracle files.

| Artifact relative file | SHA-256 |
| --- | --- |
| aix-ruru/external-realistic-aix-ruru-aix-100000/oracle.json | d0d72ba9b0c2abd64740ed6f1adc11162a4ef80c86cd4997270f526294043acf |
| aix-ruru/external-realistic-aix-ruru-aix-100000/qualification.json | 92e134a0fd2998f7fb0c14861948def8569dfb903709cef33cafe964079e40f1 |
| aix-ruru/external-realistic-aix-ruru-aix-100000/summary.json | 1204823e19e6103069d6e523b6fe19aa55e8727e8609020a125596f9da2e96bb |
| aix-ruru/external-realistic-aix-ruru-aix-25000/oracle.json | 89fcd78049769f17bcb6eacfe3265d51b610ba5ef4fbbdeb02c0cb55acbca2c4 |
| aix-ruru/external-realistic-aix-ruru-aix-25000/qualification.json | 92e134a0fd2998f7fb0c14861948def8569dfb903709cef33cafe964079e40f1 |
| aix-ruru/external-realistic-aix-ruru-aix-25000/summary.json | b9e4a5e27005d4af98b884e111398b3b6471d3d7b62d760341cca720f6e32b6e |
| aix-ruru/external-realistic-aix-ruru-ruru-100000/oracle.json | d0d72ba9b0c2abd64740ed6f1adc11162a4ef80c86cd4997270f526294043acf |
| aix-ruru/external-realistic-aix-ruru-ruru-100000/qualification.json | 55666e5884f99e419fd27cc7ab585fead0c90aae850f5fdabc58b284ef29ad85 |
| aix-ruru/external-realistic-aix-ruru-ruru-100000/summary.json | 8289b60ca308cb4de66c61641d823df20d72ebd6d33c646213cbb7e69a92469f |
| aix-ruru/external-realistic-aix-ruru-ruru-25000/oracle.json | 89fcd78049769f17bcb6eacfe3265d51b610ba5ef4fbbdeb02c0cb55acbca2c4 |
| aix-ruru/external-realistic-aix-ruru-ruru-25000/qualification.json | 55666e5884f99e419fd27cc7ab585fead0c90aae850f5fdabc58b284ef29ad85 |
| aix-ruru/external-realistic-aix-ruru-ruru-25000/summary.json | 166f7e9548315ed00e0e4cd2a1bd005d351511eeb8de03c9717651950f62d889 |
| brett/external-realistic-brett-full-brett-100000/oracle.json | d0d72ba9b0c2abd64740ed6f1adc11162a4ef80c86cd4997270f526294043acf |
| brett/external-realistic-brett-full-brett-100000/qualification.json | afecef1fe56247981d9b5a4312369774a91ce6a7f1a2ce332c01d827f9663bf4 |
| brett/external-realistic-brett-full-brett-100000/summary.json | ea0c391c6c1d9b6a3e18a8141081bc2702e2be8b0fa7ec62b21f318560ef58f0 |
| brett/external-realistic-brett-full-brett-25000/oracle.json | 89fcd78049769f17bcb6eacfe3265d51b610ba5ef4fbbdeb02c0cb55acbca2c4 |
| brett/external-realistic-brett-full-brett-25000/qualification.json | afecef1fe56247981d9b5a4312369774a91ce6a7f1a2ce332c01d827f9663bf4 |
| brett/external-realistic-brett-full-brett-25000/summary.json | a6b628ecb57623ae2854af0421872f4aa4ce4ef2e1ca3a7f3f4275ba4791e286 |
| cache/prepared-cache-ubuntu-24.04/RESULTS-SHA256SUMS | 603c0f777808d712ce862a3761bf2191f2be7f676682675fd40ae737e6e45e47 |
| cache/prepared-cache-ubuntu-24.04/summary.json | ec13c14e9f6147dccce003392453c1926956d7cb3fc2be8c3003eb5da608b360 |
| cache/prepared-cache-ubuntu-24.04-arm/RESULTS-SHA256SUMS | d444244c403f47c7dc85a6bd963f0111ab71440d4f73893437e79f93e016afee |
| cache/prepared-cache-ubuntu-24.04-arm/summary.json | 54032f447da35d2c2d18a36b5d46ce72cf7cf2e8263d4426c2f01e2cc9cb8214 |
| durability/external-prod-durability-scale-durability-100000/RESULTS-SHA256SUMS | b02ab33d597510eede3b46a704f282183acc1c8ac4dd70100d6ee97c9092912f |
| durability/external-prod-durability-scale-durability-100000/durability.json | bd2b29ad8e018d7a322e7e4975971bba55c32e660beddd8f99bf59ef63084b7a |
| durability/external-prod-durability-scale-durability-1000000/RESULTS-SHA256SUMS | 2646440df887e030d7cb8ee605d712e49ad608601938ecf6f6979a9db247f91e |
| durability/external-prod-durability-scale-durability-1000000/durability.json | 421522e7a25705a3a57dd117062eaa9d2fc967c6a876f4d7969c37f71872ea96 |
| matrix/external-prod-targeted-matrix-prod-matrix-100000/RESULTS-SHA256SUMS | 7b03c170d6260c8184b4fc1f36e80703cd7558355b7fb6813cd531d12f5e1f65 |
| matrix/external-prod-targeted-matrix-prod-matrix-100000/matrix.json | ab0e2070c1ace25b2d92a2768a75e66cb99e2f9cc94464c26de9e07fb4d7562f |
| matrix/external-prod-targeted-matrix-prod-matrix-1000000/RESULTS-SHA256SUMS | ca0d7167b96fe7b9bf8c5b97056f12aa994647bfd815dd6c33ac33a5a0630c48 |
| matrix/external-prod-targeted-matrix-prod-matrix-1000000/matrix.json | af5bca6b458fb0f6597a274e4ef520efe71e1b4939562fb77bbadcef89596017 |
| native/native-driver-100000-classic/RESULTS-SHA256SUMS | 88fc4dc32d6ff6d458f9d1e7093dc2e3afa75f49dcb8e102edaed6a9ddac4822 |
| native/native-driver-100000-classic/report.json | e0a1c2afe3b448ab6153d8196c17fdd69538c783fcbaf70f810fa9112dc38bff |
| native/native-driver-100000-native/RESULTS-SHA256SUMS | 742e53320043e0228af6424d56d80a5d592065d27af2247406aa9073d45134da |
| native/native-driver-100000-native/report.json | 9fd2c96c758522e917d33d07147d44e8f57990492283924ff629c32428b74ee5 |
| native/native-driver-25000-classic/RESULTS-SHA256SUMS | cd3fc7fad54c614f5f53d4a773448275cc6183603282060f894ed7fe7266f1de |
| native/native-driver-25000-classic/report.json | c2399c0124975d64874f68a8394d75bc6d9c6f1a896e0c8dcc005940cc7b404c |
| native/native-driver-25000-native/RESULTS-SHA256SUMS | 3d43e99fd20bcb486f309f6dc2b310c6291cbc8aa3b1b619b0180d665601fd2c |
| native/native-driver-25000-native/report.json | 6ca41a416e4561ff0067f8686e5a49e59b9f171dd327a9662fe926a8f0ece02c |
| real/prepared-cache-ubuntu-24.04/RESULTS-SHA256SUMS | 603c0f777808d712ce862a3761bf2191f2be7f676682675fd40ae737e6e45e47 |
| real/prepared-cache-ubuntu-24.04/summary.json | ec13c14e9f6147dccce003392453c1926956d7cb3fc2be8c3003eb5da608b360 |
| real/prepared-cache-ubuntu-24.04-arm/RESULTS-SHA256SUMS | d444244c403f47c7dc85a6bd963f0111ab71440d4f73893437e79f93e016afee |
| real/prepared-cache-ubuntu-24.04-arm/summary.json | 54032f447da35d2c2d18a36b5d46ce72cf7cf2e8263d4426c2f01e2cc9cb8214 |
| real/real-driver-native-rich/RESULTS-SHA256SUMS | b534817dbae37238a1a33becdac87860c46d7a7b87d8b3fb83f0e7c21feae0a8 |
| real/real-driver-native-rich/summary.json | 88d97e57b3a29a952eed39135f1dbe0722abaacdbf866862c6ebf008c3cedd3b |
| real/real-driver-native-smoke/RESULTS-SHA256SUMS | 59cbe3ee363fb0183144d2f2c7c3eef47488415c8abd729c06fa9697d9f4b962 |
| real/real-driver-native-smoke/summary.json | 178997a64e497a8212bc3254de437112a682a7f70eb2275a7585183bab9b5ee5 |
| real/real-driver-native-standard/RESULTS-SHA256SUMS | 8fe3d57dd9e95a3f52d9d3e8885ff9c990656d1639f1a3f9ccbaae08154c2a15 |
| real/real-driver-native-standard/summary.json | 79f7760ff1fc56c12a1a74698f0ae3fa8b4eba6c6e71ea00dc010c61b0fc8ea4 |
| real/real-driver-portable-smoke/RESULTS-SHA256SUMS | 2d2179abd6b5273e4e3c36c364d223ddcb2cf402165998382dc703c0994d0e30 |
| real/real-driver-portable-smoke/oracle.json | 89fcd78049769f17bcb6eacfe3265d51b610ba5ef4fbbdeb02c0cb55acbca2c4 |
| real/real-driver-portable-smoke/summary.json | 6225ea981b1a195e9bd7afc26decb38a3d471234c3202a6527307faacc0d86d6 |
| scid/external-realistic-scid-retry-scid-100000/oracle.json | d0d72ba9b0c2abd64740ed6f1adc11162a4ef80c86cd4997270f526294043acf |
| scid/external-realistic-scid-retry-scid-100000/qualification.json | 3c6a0d00996ee04dd793d73385f3512be116720686cf72d4cd5971f950cc1f6b |
| scid/external-realistic-scid-retry-scid-100000/summary.json | 39f83d7d02d00bcfec22c042177dbd2c9ce985f749ea5defaecd894eacf8d412 |
| scid/external-realistic-scid-retry-scid-25000/oracle.json | 89fcd78049769f17bcb6eacfe3265d51b610ba5ef4fbbdeb02c0cb55acbca2c4 |
| scid/external-realistic-scid-retry-scid-25000/qualification.json | 3c6a0d00996ee04dd793d73385f3512be116720686cf72d4cd5971f950cc1f6b |
| scid/external-realistic-scid-retry-scid-25000/summary.json | a398fb9fc9745082b6b63f2544fe63b08f4cae26f035609a9405a1bc81bbbd90 |
| shared/shared-pgn-ubuntu-24.04-arm-lichess-121k/RESULTS-SHA256SUMS | 557e5b843805701030fef24a38ddd7040a6aa512f753b3b728b3987bcb0d571b |
| shared/shared-pgn-ubuntu-24.04-arm-lichess-121k/report.json | 7fbdc388c911efa1ad54170444c619ebb7b52d2e80400bd21ffaa77c915cd2b1 |
| shared/shared-pgn-ubuntu-24.04-arm-lichess-1m/RESULTS-SHA256SUMS | b7b28fbb88b26ee28ccac5440dbce5d9af9654cc62c55cb9ad695a3f7044540a |
| shared/shared-pgn-ubuntu-24.04-arm-lichess-1m/report.json | 23c032f1b7fbe2cdf8875c4e20c4a06de9d406d51c1ff280fc903f8e3a6ecd09 |
| shared/shared-pgn-ubuntu-24.04-arm-rich-100k/RESULTS-SHA256SUMS | ba979d1f75eeee6f63800892e43341becc9aace6d7dbef37461dd544ae857d2c |
| shared/shared-pgn-ubuntu-24.04-arm-rich-100k/report.json | b1e76291e9f9c75cf1075ed06c5090a9c8ae583a5648dbe3d924b21803940be0 |
| shared/shared-pgn-ubuntu-24.04-lichess-121k/RESULTS-SHA256SUMS | dd9dd30756d8abb22f23928aef5ecb3b88f7a80e0678903b423822622b642ec1 |
| shared/shared-pgn-ubuntu-24.04-lichess-121k/report.json | 2b40b2655f4b543443a6e907531e4d6d3d3953b68ed44e2a8f3470ea39fb0e66 |
| shared/shared-pgn-ubuntu-24.04-lichess-1m/RESULTS-SHA256SUMS | 6686e8b2f55ce617ea7ab40cdac3f53177cd092644ea7891f0d8cd85d5befb5f |
| shared/shared-pgn-ubuntu-24.04-lichess-1m/report.json | becf7537e4203572409d69d49057c46690651bb7ce2dd893d5f97bfa2ae9aae7 |
| shared/shared-pgn-ubuntu-24.04-rich-100k/RESULTS-SHA256SUMS | e669323e9d3b99862702a25ccc07bda981e02e124507f29dfd6898580cd0ff92 |
| shared/shared-pgn-ubuntu-24.04-rich-100k/report.json | 4139dff08b73472767e3de64c725156dbf99c6d9a56ad75cf94c182bf1d37a01 |

## Portable PGN, ScidVault and PlyByte comparison

[Real-corpus comparison suite](https://github.com/forceply/plybyte/actions/runs/52283848651). The portable projection strips richer annotations and normalizes metadata; the separate full PGN interchange and native fixture suites establish their own contracts. Bounded stream does not maintain a database or query index and is not a comparable query arm.

### 100,000 projected games
Projection: `{"excluded": {}, "included_games": 100000, "mainline_plies": 6717385, "position_contract": "root/e4 unique occurrences, e4 with a continuation before the 16-ply index boundary", "projection": "standard legal mainlines, normalized event/round, no comments or variations", "source_games": 100000}`. Independent UCI reparse SHA-256 `b63e008b183fb85044dfc783c98d94953369da9eb241fc4486bdacc2a9112a83`; full Board96/mainline SHA-256 `29e24eb5f2edc337a8a397580a5a46bd54198a5cfbf9a0103bc16ca0da59a7f6`. Elo>=2500 matches 0, combined 0.

| Arm | Stored MB | Peak RSS MiB | Decode all s | Create/import s | Profile build s | PGN write+flush s | Additional fsync ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| pgn-stream | stream only | 5.3 | — | — | — | 1.808 | 25.594585 |
| pgn-resident | 57.10 | 275.9 | 1.240 | — | — | 4.338 | 20.353314 |
| pgn-disk | 86.78 | 39.7 | 2.260 | — | — | — | — |
| scidvault | 12.18 | 1034.7 | 0.671 | — | — | — | — |
| compact | 24.76 | 40.1 | 0.256 | 2.320 | 0.000 | 1.304 | 23.060314 |
| balanced | 47.69 | 90.6 | 0.261 | 2.304 | 5.763 | 1.335 | 18.128947 |
| extended | 55.06 | 720.6 | 0.258 | 2.291 | 14.957 | 1.322 | 18.426746 |

| Warm median ms | pgn-resident | pgn-disk | scidvault | compact | balanced | extended |
| --- | --- | --- | --- | --- | --- | --- |
| all | 5.105775 | 3.125353 | 0.920382 | 0.001232 | 0.001743 | 0.001844 |
| e4 | 268.929573 | 1533.922292 | 321.143692 | 67.518849 | 0.027612 | 0.027792 |
| opening_e4 | 44.686821 | 3644.586131 | 1101.353918 | 697.736228 | 60.785050 | 55.923951 |
| opening_e4_prepared | 2.460993 | 723.246482 | 1.594284 | 0.001944 | 0.002485 | 0.002485 |
| opening_root | 30.115572 | 3741.953593 | 1065.191802 | 0.009488 | 0.010270 | 0.010330 |
| opening_root_prepared | 2.213338 | 1214.372244 | 2.364186 | 0.001934 | 0.002424 | 0.002525 |
| root | 263.998178 | 1535.664875 | 316.254011 | 0.001342 | 0.001834 | 0.001903 |
| white_elo_2500 | 0.000340 | 2.795394 | 2.367940 | 15.453845 | 0.002244 | 0.002364 |
| white_elo_2500_and_e4 | 0.000591 | 9.032508 | 4.862090 | 15.028899 | 0.246552 | 0.251300 |

| Prepared e4 | Preparation ms | First aggregate ms | Repeat median ms |
| --- | --- | --- | --- |
| pgn-resident | 11.471059 | 2.367357 | 2.460993 |
| pgn-disk | 1215.699152 | 720.346655 | 723.246482 |
| scidvault | 371.775401 | 1.611697 | 1.594284 |
| compact | 229.239654 | 15.397302 | 0.001944 |
| balanced | 4.279408 | 16.083285 | 0.002485 |
| extended | 4.292955 | 14.395667 | 0.002485 |

Bounded stream timings (hash sink, no native database build): `{"canonical_bytes": 57101742, "canonical_sha256": "5022b653a97bf21c5590b80c3fbbee92c767983bd191df30dba19a849783a91e", "combined_stream_ns": 1821301803, "game_count": 100000, "mainline_sha256": "29e24eb5f2edc337a8a397580a5a46bd54198a5cfbf9a0103bc16ca0da59a7f6", "plies": 6717385, "read_and_digest_excluding_write_ns": 1006065275, "scope": "Bounded complete typed Game stream; writer to SHA256 counting sink; no durable database build.", "source_bytes": 57103890, "write_to_hash_sink_ns": 815236528}`.

### 24,813 projected games
Projection: `{"excluded": {"empty": 125, "non_equivalent_position_occurrences": 62}, "included_games": 24813, "mainline_plies": 1648660, "position_contract": "root/e4 unique occurrences, e4 with a continuation before the 16-ply index boundary", "projection": "standard legal mainlines, normalized event/round, no comments or variations", "source_games": 25000}`. Independent UCI reparse SHA-256 `f18dd47a3a5236cb0084b5bf46e937757bdc6e4c7c416c5fe3b12d1cf683f882`; full Board96/mainline SHA-256 `6ab8b0c58a7786614629f722a59380c51b47c1e3e89cea8286dcfa3b4eb8212c`. Elo>=2500 matches 40, combined 19.

| Arm | Stored MB | Peak RSS MiB | Decode all s | Create/import s | Profile build s | PGN write+flush s | Additional fsync ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| pgn-stream | stream only | 5.6 | — | — | — | 0.325 | 10.731337 |
| pgn-resident | 14.10 | 72.0 | 0.207 | — | — | 0.777 | 7.741756 |
| pgn-disk | 21.55 | 19.5 | 0.340 | — | — | — | — |
| scidvault | 3.07 | 258.9 | 0.110 | — | — | — | — |
| compact | 7.40 | 22.3 | 0.045 | 0.436 | 0.000 | 0.250 | 7.412016 |
| balanced | 13.37 | 43.0 | 0.045 | 0.434 | 1.097 | 0.251 | 7.243446 |
| extended | 14.54 | 184.2 | 0.045 | 0.436 | 2.296 | 0.252 | 7.027454 |

| Warm median ms | pgn-resident | pgn-disk | scidvault | compact | balanced | extended |
| --- | --- | --- | --- | --- | --- | --- |
| all | 0.936885 | 0.575585 | 0.142731 | 0.000921 | 0.001199 | 0.001195 |
| e4 | 50.166615 | 274.368768 | 57.532651 | 11.209136 | 0.015188 | 0.015485 |
| opening_e4 | 4.611051 | 628.851416 | 204.920788 | 156.652735 | 9.918778 | 9.946743 |
| opening_e4_prepared | 0.339165 | 121.346247 | 0.324458 | 0.001363 | 0.001733 | 0.001706 |
| opening_root | 3.000527 | 656.734012 | 190.108332 | 0.007175 | 0.007553 | 0.007517 |
| opening_root_prepared | 0.600276 | 211.558201 | 0.508762 | 0.001378 | 0.001730 | 0.001676 |
| root | 49.023317 | 275.055286 | 56.931856 | 0.000942 | 0.001225 | 0.001225 |
| white_elo_2500 | 0.002940 | 0.500114 | 0.381547 | 2.588042 | 0.004663 | 0.004664 |
| white_elo_2500_and_e4 | 0.065581 | 2.257073 | 0.914076 | 2.598405 | 0.162992 | 0.163119 |

| Prepared e4 | Preparation ms | First aggregate ms | Repeat median ms |
| --- | --- | --- | --- |
| pgn-resident | 1.430253 | 0.363982 | 0.339165 |
| pgn-disk | 208.842381 | 121.088082 | 121.346247 |
| scidvault | 68.310718 | 0.349464 | 0.324458 |
| compact | 51.767138 | 2.599751 | 0.001363 |
| balanced | 0.898567 | 2.419748 | 0.001733 |
| extended | 0.895228 | 2.483074 | 0.001706 |

Bounded stream timings (hash sink, no native database build): `{"canonical_bytes": 14102623, "canonical_sha256": "5e849c7f7b983b98025ed9aed68bb7417856d17bbba524c31c8325ee27dc7fa5", "combined_stream_ns": 327412558, "game_count": 24813, "mainline_sha256": "6ab8b0c58a7786614629f722a59380c51b47c1e3e89cea8286dcfa3b4eb8212c", "plies": 1648660, "read_and_digest_excluding_write_ns": 179737650, "scope": "Bounded complete typed Game stream; writer to SHA256 counting sink; no durable database build.", "source_bytes": 14102623, "write_to_hash_sink_ns": 147674908}`.

## Additional current published driver comparison

[Four paired synthetic jobs](https://github.com/forceply/plybyte/actions/runs/52283850650), exact same canonical games, counted first-page and continuation parity; 30 rotated paired repeats. Distinct corpus and workload, no mixing with real-corpus timings.

### native-driver-100000-classic

| Median ms | cbvault-0.9.1 | scidvault-0.3.0 | plybyte-compact | plybyte-balanced | plybyte-extended |
| --- | --- | --- | --- | --- | --- |
| all | 2.435449 | 1.655470 | 0.002814 | 0.002964 | 0.003445 |
| white_elo_2800 | 2.289390 | 5.169635 | 74.086386 | 0.079209 | 0.069424 |
| exact_root | 20.424870 | 31.096469 | 0.010866 | 0.007201 | 0.007521 |
| exact_e4 | 41.988597 | 37.279712 | 168.414158 | 0.087371 | 0.063115 |
| root_ordinary | 58.563553 | 50.414667 | 0.024427 | 0.017957 | 0.018688 |
| root_prepared_including_preparation | 23.487729 | 18.275781 | 9.496177 | 9.506680 | 9.534845 |

### native-driver-100000-native

| Median ms | cbvault-0.9.1 | scidvault-0.3.0 | plybyte-compact | plybyte-balanced | plybyte-extended |
| --- | --- | --- | --- | --- | --- |
| all | 2.563570 | 1.299118 | 0.004914 | 0.003127 | 0.004581 |
| white_elo_2800 | 1.802993 | 3.750696 | 47.380000 | 0.042080 | 0.038983 |
| exact_root | 20.995425 | 22.708311 | 0.005784 | 0.003338 | 0.004096 |
| exact_e4 | 30.152396 | 25.699396 | 120.192336 | 0.052888 | 0.040005 |
| root_ordinary | 40.876631 | 32.791431 | 0.012322 | 0.010035 | 0.010107 |
| root_prepared_including_preparation | 18.317357 | 12.764095 | 6.756401 | 6.688502 | 6.702669 |

### native-driver-25000-classic

| Median ms | cbvault-0.9.1 | scidvault-0.3.0 | plybyte-compact | plybyte-balanced | plybyte-extended |
| --- | --- | --- | --- | --- | --- |
| all | 0.336858 | 0.233151 | 0.001903 | 0.002153 | 0.002334 |
| white_elo_2800 | 0.319452 | 0.766666 | 12.564498 | 0.035113 | 0.026110 |
| exact_root | 2.736517 | 4.670624 | 0.009675 | 0.005559 | 0.005629 |
| exact_e4 | 5.821070 | 5.451548 | 26.260088 | 0.047963 | 0.030255 |
| root_ordinary | 8.260381 | 7.121236 | 0.020751 | 0.012559 | 0.013110 |
| root_prepared_including_preparation | 2.942058 | 2.646332 | 1.575792 | 1.469302 | 1.481018 |

### native-driver-25000-native

| Median ms | cbvault-0.9.1 | scidvault-0.3.0 | plybyte-compact | plybyte-balanced | plybyte-extended |
| --- | --- | --- | --- | --- | --- |
| all | 0.490482 | 0.227850 | 0.001643 | 0.002083 | 0.002133 |
| white_elo_2800 | 0.367458 | 0.755819 | 13.040439 | 0.035313 | 0.025859 |
| exact_root | 4.133481 | 4.561710 | 0.007502 | 0.005498 | 0.005599 |
| exact_e4 | 6.783627 | 5.538509 | 27.705812 | 0.047300 | 0.030856 |
| root_ordinary | 9.886109 | 7.399857 | 0.013801 | 0.012509 | 0.012689 |
| root_prepared_including_preparation | 3.873523 | 2.696186 | 1.702842 | 1.539318 | 1.522734 |

## Storage and memory context for external engines (100K)

Same projection: PlyByte Compact 24.76MB, Balanced 47.69MB, Extended 55.06MB; official SI5 13.07MB, Aix DuckDB 12.86MB, RuruChess sqlite+position+tree 44.82MB, Brett SI4+accelerator 12.66MB (actual recorded files, excluding locks). Different physical representations and coverage. Per-arm process RSS measurements include setup where executed; Aix import and query separately.

### external-realistic-scid-retry-scid-100000
| Process | Peak MiB |
| --- | --- |
| balanced | 65.6 |
| compact | 37.8 |
| extended | 717.6 |
| official-scid | 18.3 |
| scidvault | 10.2 |

### external-realistic-aix-ruru-aix-100000
| Process | Peak MiB |
| --- | --- |
| aix-import | 152.9 |
| aix-query | 89.3 |
| balanced | 65.7 |
| compact | 37.9 |
| extended | 717.8 |

### external-realistic-aix-ruru-ruru-100000
| Process | Peak MiB |
| --- | --- |
| balanced | 65.8 |
| compact | 38.0 |
| extended | 717.8 |
| ruru | 671.4 |

### external-realistic-brett-full-brett-100000
| Process | Peak MiB |
| --- | --- |
| balanced | 65.8 |
| brett | 135.7 |
| compact | 37.7 |
| extended | 717.9 |
| official-scid | 17.8 |
| scidvault | 9.0 |

## Runtime hosted qualification

All nine runtime/evidence workflows succeeded: [correctness](https://github.com/forceply/plybyte/actions/runs/52283848633) 13/13, [PGN](https://github.com/forceply/plybyte/actions/runs/52283848687) 6/6, [real-driver](https://github.com/forceply/plybyte/actions/runs/52283848651) 7/7, [current driver](https://github.com/forceply/plybyte/actions/runs/52283850650) 4/4, [durability](https://github.com/forceply/plybyte/actions/runs/52283855416), [profile matrix](https://github.com/forceply/plybyte/actions/runs/52283859961), [SCID](https://github.com/forceply/plybyte/actions/runs/52283864298), [Aix/Ruru](https://github.com/forceply/plybyte/actions/runs/52283868694), [Brett](https://github.com/forceply/plybyte/actions/runs/52283872852). Package qualification must separately complete on the final source revision.

- `RESULTS-SHA256SUMS`: `08b67457d0969b2ff675ac3e511d2598b0c8a92ad67c2204eb42def8d7715b4f`
- `independent-pgn-reparse.json`: `24294e48affd4dc6710db530883b93beb2ae472016fdc5ff3204f029b3d6c54c`
- `summary.json`: `d42feb9729fcdb33b450ad505f66b550978c6428a15732987dc6643a25925dd9`
