# Independent paired qualification: paired-name-contains

Exact campaign: [run 52500337662](https://github.com/forceply/plybyte/actions/runs/52500337662), revision `eec4b7df59fb289998acd4fc34351f8fdab2a22e`. Baseline published v0.3.0. Raw artifact manifests verified; all same label/ordered IDs/total/more/digest and all sample arrays match summary. Four ABBA process blocks, seven samples per block and arm. Median wall ms, geometric mean of paired block-median candidate/baseline ratios and pooled nearest-rank p95 ratio. Smaller is better. These are native typed query measurements, not full application IPC.

Independently reconciled 3,360 raw timing observations.
## rich-ubuntu-24.04

Manifest SHA-256 `a2498be7a5e50c81bc46389585e0fb7e431ec674de5a3e2506040e12f10ebb5f`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / either_absent_free | 105.425141 | 53.402450 | 0.507820 | 0.5035 | None |
| balanced / either_known_free | 15.452734 | 7.979785 | 0.516015 | 0.5153 | None |
| balanced / either_known_counted | 108.194478 | 56.472104 | 0.522961 | 0.5153 | 143 |
| balanced / either_broad_free | 0.052783 | 0.036989 | 0.701322 | 0.6814 | None |
| balanced / either_broad_counted | 106.914952 | 54.094110 | 0.503621 | 0.4939 | 82414 |
| balanced / either_broad_next_counted | 106.988189 | 54.190547 | 0.504425 | 0.4648 | 82414 |
| balanced / single_guard | 32.476371 | 31.691191 | 0.975274 | 0.9613 | 138 |
| balanced / different_needles_guard | 110.027658 | 107.182283 | 0.969777 | 0.9655 | 57991 |
| balanced / all_guard | 16.772086 | 16.120811 | 0.967543 | 0.9795 | 100000 |
| balanced / year_guard | 16.813718 | 16.167625 | 0.960019 | 0.9800 | None |

## rich-ubuntu-24.04-arm

Manifest SHA-256 `eff907950dd249850254eb25ff9ec100cedc023ec70944debc85717eea72ebbd`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / either_absent_free | 95.568776 | 49.963768 | 0.522694 | 0.5204 | None |
| balanced / either_known_free | 13.922434 | 7.345074 | 0.526239 | 0.5240 | None |
| balanced / either_known_counted | 97.561375 | 52.608995 | 0.539083 | 0.5374 | 143 |
| balanced / either_broad_free | 0.046606 | 0.033925 | 0.729227 | 0.7378 | None |
| balanced / either_broad_counted | 94.792320 | 49.937091 | 0.526093 | 0.5238 | 82414 |
| balanced / either_broad_next_counted | 94.972937 | 50.102215 | 0.527125 | 0.5248 | 82414 |
| balanced / single_guard | 30.079228 | 30.075629 | 1.001499 | 1.0216 | 138 |
| balanced / different_needles_guard | 97.562585 | 96.909300 | 0.993836 | 0.9919 | 57991 |
| balanced / all_guard | 15.632821 | 15.679787 | 1.002604 | 1.0069 | 100000 |
| balanced / year_guard | 15.715039 | 15.825285 | 1.007315 | 1.0083 | None |

## smoke-ubuntu-24.04

Manifest SHA-256 `a804bd2ef4b4be872cdd72c773a63aa5d42ee681a2ac9b31d725c238c3d33fc6`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / either_absent_free | 24.766220 | 14.464737 | 0.576180 | 0.5879 | None |
| balanced / either_known_free | 3.042080 | 1.699820 | 0.565042 | 0.5455 | None |
| balanced / either_known_counted | 24.782737 | 14.529051 | 0.586205 | 0.5825 | 106 |
| balanced / either_broad_free | 0.046199 | 0.032054 | 0.685024 | 0.7410 | None |
| balanced / either_broad_counted | 25.004966 | 14.442777 | 0.581243 | 0.5782 | 21325 |
| balanced / either_broad_next_counted | 24.962025 | 14.247431 | 0.568991 | 0.5669 | 21325 |
| balanced / single_guard | 7.724545 | 7.715842 | 0.978484 | 1.0211 | 54 |
| balanced / different_needles_guard | 25.646625 | 24.903188 | 0.967597 | 0.9739 | 15469 |
| balanced / all_guard | 3.393606 | 3.388914 | 1.008677 | 1.0144 | 25000 |
| balanced / year_guard | 3.352662 | 3.380434 | 1.017260 | 1.0294 | None |

## smoke-ubuntu-24.04-arm

Manifest SHA-256 `cbcae0e1d351a884733ec793e0f439a3afae4cf8a6f8fd13cec2b44dcfbd0a5b`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / either_absent_free | 24.704836 | 13.268615 | 0.537053 | 0.5364 | None |
| balanced / either_known_free | 3.012175 | 1.587829 | 0.527280 | 0.5296 | None |
| balanced / either_known_counted | 24.767987 | 13.396618 | 0.540536 | 0.5399 | 106 |
| balanced / either_broad_free | 0.048605 | 0.035001 | 0.711504 | 0.6285 | None |
| balanced / either_broad_counted | 24.547891 | 13.254646 | 0.539639 | 0.5380 | 21325 |
| balanced / either_broad_next_counted | 24.591781 | 13.301400 | 0.540711 | 0.5392 | 21325 |
| balanced / single_guard | 7.598836 | 7.586362 | 0.998667 | 0.9983 | 54 |
| balanced / different_needles_guard | 24.996455 | 24.903284 | 0.995381 | 0.9927 | 15469 |
| balanced / all_guard | 3.763786 | 3.769582 | 1.004761 | 0.9807 | 25000 |
| balanced / year_guard | 3.770498 | 3.786982 | 1.006210 | 1.0122 | None |

## standard-ubuntu-24.04

Manifest SHA-256 `994d2f2c945f59d8806bf430653311791e738fc42ab93bc93ef14d3bd9d3be15`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / either_absent_free | 762.986358 | 448.540211 | 0.590970 | 0.5876 | None |
| balanced / either_known_free | 2.110734 | 1.141289 | 0.541545 | 0.5638 | None |
| balanced / either_known_counted | 763.242095 | 450.053420 | 0.587265 | 0.5856 | 264 |
| balanced / either_broad_free | 0.034542 | 0.024938 | 0.735564 | 0.8346 | None |
| balanced / either_broad_counted | 775.879434 | 452.887966 | 0.585167 | 0.5811 | 844254 |
| balanced / either_broad_next_counted | 769.293137 | 451.439726 | 0.588771 | 0.5672 | 844254 |
| balanced / single_guard | 251.315105 | 253.498147 | 1.011355 | 1.0051 | 133 |
| balanced / different_needles_guard | 782.844548 | 761.656134 | 0.972320 | 1.0074 | 604682 |
| balanced / all_guard | 105.923013 | 101.949297 | 0.970219 | 0.9788 | 1000000 |
| balanced / year_guard | 104.872994 | 101.658312 | 0.984076 | 0.9586 | None |

## standard-ubuntu-24.04-arm

Manifest SHA-256 `cefbdb62eb63cc003036fafa60df5a7ae12dcc21fdffac32291738370f044bcf`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / either_absent_free | 1167.571172 | 662.050623 | 0.567293 | 0.5662 | None |
| balanced / either_known_free | 3.141896 | 1.641039 | 0.521963 | 0.5259 | None |
| balanced / either_known_counted | 1169.964221 | 666.042450 | 0.569611 | 0.5694 | 264 |
| balanced / either_broad_free | 0.050901 | 0.037058 | 0.729058 | 0.7315 | None |
| balanced / either_broad_counted | 1161.840800 | 660.779545 | 0.570282 | 0.5749 | 844254 |
| balanced / either_broad_next_counted | 1164.596566 | 661.989115 | 0.570265 | 0.5720 | 844254 |
| balanced / single_guard | 373.585695 | 372.698612 | 0.997562 | 1.0020 | 133 |
| balanced / different_needles_guard | 1181.669565 | 1167.029436 | 1.036486 | 1.1925 | 604682 |
| balanced / all_guard | 153.929437 | 154.815756 | 1.006735 | 1.0116 | 1000000 |
| balanced / year_guard | 155.147256 | 155.981443 | 1.006524 | 1.0148 | None |

## Interpretation

Only the exact specialized lane is accelerated. Unchanged lanes are explicit guards, not additional claimed wins. Small microsecond absolute tail noise is reported without hiding ratios. The unchanged different-needle ARM64 1M guard has paired +3.65% and p95 +19.3%, whereas its pooled median improves; no confirmed causal regression, no source change to that lane.

No publication or combined-candidate qualification implied.
