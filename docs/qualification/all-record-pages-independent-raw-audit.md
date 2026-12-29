# Independent paired qualification: all-record-pages

Exact campaign: [run 52498101961](https://github.com/forceply/plybyte/actions/runs/52498101961), revision `eb6fe4a34f5d4ca9c646fc17cccdc9027f2044b8`. Baseline published v0.3.0. Raw artifact manifests verified; all same label/ordered IDs/total/more/digest and all sample arrays match summary. Four ABBA process blocks, seven samples per block and arm. Median wall ms, geometric mean of paired block-median candidate/baseline ratios and pooled nearest-rank p95 ratio. Smaller is better. These are native typed query measurements, not full application IPC.

Independently reconciled 3,920 raw timing observations.
## rich-ubuntu-24.04

Manifest SHA-256 `988b8709ff983d8772e317de37ea3b86828812dfba2aa1240e6900c455f0ef5d`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.027887 | 0.041508 | 1.301455 | 1.6344 | None |
| balanced / all_counted | 28.513375 | 0.024869 | 0.000872 | 0.0011 | 100000 |
| balanced / all_count | 26.571382 | 0.002325 | 0.000084 | 0.0001 | 100000 |
| balanced / all_next_counted | 28.540132 | 0.026666 | 0.000911 | 0.0012 | 100000 |
| balanced / games_counted | 0.021337 | 0.030897 | 1.200711 | 1.9826 | 100000 |
| balanced / union_name_filter | 113.820723 | 114.077270 | 1.006153 | 0.9937 | None |
| balanced / union_year_order | 29.247053 | 29.217333 | 1.010180 | 0.9792 | None |

## rich-ubuntu-24.04-arm

Manifest SHA-256 `f842bd32e8c97288b2d1013c6dd3360e7e60c5b4159a167034c9d111156109f9`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.029826 | 0.029198 | 0.976385 | 0.9276 | None |
| balanced / all_counted | 30.960744 | 0.022179 | 0.000715 | 0.0007 | 100000 |
| balanced / all_count | 30.087079 | 0.001927 | 0.000064 | 0.0001 | 100000 |
| balanced / all_next_counted | 31.180118 | 0.022059 | 0.000707 | 0.0007 | 100000 |
| balanced / games_counted | 0.022482 | 0.021910 | 0.976713 | 0.9724 | 100000 |
| balanced / union_name_filter | 113.264036 | 111.884320 | 0.988417 | 0.9950 | None |
| balanced / union_year_order | 31.135940 | 30.719484 | 0.989698 | 1.0002 | None |

## smoke-ubuntu-24.04-arm

Manifest SHA-256 `6efaafb729a77e603928a4688da9d25695ebb2074feed5f1001f77cf455248c7`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.030001 | 0.029189 | 0.969048 | 0.8761 | None |
| balanced / all_counted | 7.311266 | 0.022405 | 0.003062 | 0.0031 | 25000 |
| balanced / all_count | 7.049805 | 0.001920 | 0.000273 | 0.0003 | 25000 |
| balanced / all_next_counted | 7.295905 | 0.022325 | 0.003062 | 0.0031 | 25000 |
| balanced / games_counted | 0.023237 | 0.022333 | 0.965399 | 0.7297 | 25000 |
| balanced / union_name_filter | 28.952582 | 28.680110 | 0.992492 | 1.0010 | None |
| balanced / union_year_order | 7.299805 | 7.225395 | 0.990807 | 0.9917 | None |
| compact / all_free | 0.028969 | 0.028409 | 0.978049 | 0.9314 | None |
| compact / all_counted | 7.248533 | 0.021820 | 0.003002 | 0.0030 | 25000 |
| compact / all_count | 6.989633 | 0.001248 | 0.000179 | 0.0002 | 25000 |
| compact / all_next_counted | 7.262458 | 0.021573 | 0.002959 | 0.0030 | 25000 |
| compact / games_counted | 0.022312 | 0.021796 | 0.978633 | 0.9743 | 25000 |
| compact / union_name_filter | 28.936169 | 28.524274 | 0.985125 | 0.9813 | None |
| compact / union_year_order | 7.281076 | 7.162112 | 0.977252 | 0.9553 | None |
| extended / all_free | 0.030006 | 0.029513 | 0.981064 | 0.7934 | None |
| extended / all_counted | 7.237794 | 0.022340 | 0.003110 | 0.0051 | 25000 |
| extended / all_count | 6.965211 | 0.001796 | 0.000259 | 0.0003 | 25000 |
| extended / all_next_counted | 7.238398 | 0.022073 | 0.003060 | 0.0032 | 25000 |
| extended / games_counted | 0.023021 | 0.022273 | 0.970829 | 0.9792 | 25000 |
| extended / union_name_filter | 28.880792 | 28.418919 | 0.983597 | 0.9779 | None |
| extended / union_year_order | 7.259327 | 7.163147 | 0.987657 | 0.9810 | None |

## smoke-x64

Manifest SHA-256 `61d49514a6409ef19b3e65361f2bd3726510932e081f2c30e5810092c366a408`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.020320 | 0.027380 | 1.202478 | 1.0871 | None |
| balanced / all_counted | 4.958500 | 0.018868 | 0.003672 | 0.0040 | 25000 |
| balanced / all_count | 4.627285 | 0.001582 | 0.000327 | 0.0004 | 25000 |
| balanced / all_next_counted | 4.888826 | 0.021177 | 0.003653 | 0.0027 | 25000 |
| balanced / games_counted | 0.015413 | 0.018733 | 1.199259 | 1.4087 | 25000 |
| balanced / union_name_filter | 20.864511 | 21.040914 | 1.008706 | 1.0005 | None |
| balanced / union_year_order | 5.562106 | 5.620487 | 0.993855 | 1.0413 | None |
| compact / all_free | 0.027266 | 0.023921 | 0.924225 | 0.8869 | None |
| compact / all_counted | 4.841920 | 0.015173 | 0.003400 | 0.0042 | 25000 |
| compact / all_count | 4.510336 | 0.000831 | 0.000198 | 0.0003 | 25000 |
| compact / all_next_counted | 4.770118 | 0.014998 | 0.003400 | 0.0043 | 25000 |
| compact / games_counted | 0.014872 | 0.014993 | 1.100762 | 1.3828 | 25000 |
| compact / union_name_filter | 20.697311 | 20.897164 | 1.020964 | 1.0202 | None |
| compact / union_year_order | 5.028174 | 4.956852 | 1.002342 | 1.0489 | None |
| extended / all_free | 0.025272 | 0.023911 | 0.648448 | 0.1833 | None |
| extended / all_counted | 5.096436 | 0.015824 | 0.002759 | 0.0022 | 25000 |
| extended / all_count | 4.524928 | 0.001222 | 0.000264 | 0.0003 | 25000 |
| extended / all_next_counted | 4.828296 | 0.015598 | 0.003164 | 0.0043 | 25000 |
| extended / games_counted | 0.015748 | 0.015688 | 0.988329 | 1.3410 | 25000 |
| extended / union_name_filter | 20.823300 | 20.984461 | 0.999245 | 0.9790 | None |
| extended / union_year_order | 5.174142 | 5.259118 | 1.011843 | 0.9421 | None |

## standard-arm

Manifest SHA-256 `f006fb12dca3f5f1ee34e6de134e9936dec3b4cc226126b31e5c97e33fcccdea`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.024594 | 0.024049 | 0.989400 | 0.9139 | None |
| balanced / all_counted | 254.656978 | 0.017793 | 0.000070 | 0.0001 | 1000000 |
| balanced / all_count | 247.232117 | 0.001728 | 0.000007 | 0.0000 | 1000000 |
| balanced / all_next_counted | 254.813099 | 0.018034 | 0.000071 | 0.0001 | 1000000 |
| balanced / games_counted | 0.018341 | 0.017877 | 0.974724 | 0.9358 | 1000000 |
| balanced / union_name_filter | 1019.646019 | 1020.863546 | 0.994368 | 0.9749 | None |
| balanced / union_year_order | 254.704140 | 254.615789 | 1.000531 | 1.0032 | None |

## standard-x64

Manifest SHA-256 `261b6f9964a0859d5c66853dfced2d2ab7e025a7419b272e97f2350f549607d7`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.022940 | 0.032429 | 1.318344 | 1.3810 | None |
| balanced / all_counted | 252.011945 | 0.020998 | 0.000082 | 0.0001 | 1000000 |
| balanced / all_count | 237.171085 | 0.001788 | 0.000008 | 0.0000 | 1000000 |
| balanced / all_next_counted | 253.187700 | 0.020292 | 0.000081 | 0.0001 | 1000000 |
| balanced / games_counted | 0.017219 | 0.020490 | 1.170982 | 1.2308 | 1000000 |
| balanced / union_name_filter | 1101.381967 | 1121.897571 | 1.017795 | 1.0232 | None |
| balanced / union_year_order | 251.940074 | 259.317801 | 1.028076 | 1.0408 | None |

## Interpretation

Only the exact specialized lane is accelerated. Unchanged lanes are explicit guards, not additional claimed wins. Small microsecond absolute tail noise is reported without hiding ratios. The x64 1M unchanged free/Game-counted microsecond tails vary in relative terms; absolute few-to-14-microsecond tail changes are not a practical workload regression. ARM64 guard results are near-neutral. Mixed typed records deliberately fall back to the existing exact scan.

No publication or combined-candidate qualification implied.
