# Combined candidate counted native query qualification

Exact candidate `705226b3478c31d843857dc926d981ae420e1d36`, [52506342938](https://github.com/forceply/plybyte/actions/runs/52506342938), all six jobs pass. Baseline published v0.3.0; four ABBA process blocks, seven samples per block per arm; independently reconciled 3,920 raw measurements and ordered typed output. Median wall ms, geometric paired block-median candidate/baseline ratios and pooled nearest-rank p95 ratios; smaller better; native query only.

## rich-ubuntu-24.04

Manifest SHA256 `f1800fd636ec8a6872522372164ffb6a6579b80d401892fa5e2f526080cc8ce4`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.031023 | 0.054617 | 1.651355 | 1.8495 | None |
| balanced / all_counted | 34.616246 | 0.039920 | 0.001020 | 0.0014 | 100000 |
| balanced / all_count | 32.971728 | 0.003622 | 0.000095 | 0.0001 | 100000 |
| balanced / all_next_counted | 35.008289 | 0.039439 | 0.001025 | 0.0015 | 100000 |
| balanced / games_counted | 0.023414 | 0.039314 | 1.478217 | 1.4549 | 100000 |
| balanced / union_name_filter | 125.613544 | 74.954403 | 0.597237 | 0.6015 | None |
| balanced / union_year_order | 35.091729 | 34.209480 | 0.986251 | 0.9928 | None |

## rich-ubuntu-24.04-arm

Manifest SHA256 `304f87781d04db1cbb43880fbc1e155d3ce623f28b786844eac8098ff60bc570`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.022565 | 0.022217 | 0.980867 | 0.8795 | None |
| balanced / all_counted | 24.120797 | 0.016539 | 0.000684 | 0.0007 | 100000 |
| balanced / all_count | 23.168266 | 0.001561 | 0.000067 | 0.0001 | 100000 |
| balanced / all_next_counted | 24.042386 | 0.016717 | 0.000694 | 0.0007 | 100000 |
| balanced / games_counted | 0.016699 | 0.016393 | 0.986486 | 0.9202 | 100000 |
| balanced / union_name_filter | 88.517511 | 53.725337 | 0.606500 | 0.6010 | None |
| balanced / union_year_order | 23.931566 | 23.915424 | 0.999412 | 0.9989 | None |

## smoke-ubuntu-24.04

Manifest SHA256 `90d90b683a0cf440add95bd3394d3bbd29179780baa5d836936110f7059a84af`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.028988 | 0.029649 | 0.978040 | 0.9635 | None |
| balanced / all_counted | 6.454429 | 0.019173 | 0.003159 | 0.0041 | 25000 |
| balanced / all_count | 6.201468 | 0.001537 | 0.000273 | 0.0004 | 25000 |
| balanced / all_next_counted | 6.431656 | 0.018808 | 0.003091 | 0.0041 | 25000 |
| balanced / games_counted | 0.018502 | 0.018693 | 1.064329 | 1.3215 | 25000 |
| balanced / union_name_filter | 26.158964 | 15.672286 | 0.602630 | 0.6212 | None |
| balanced / union_year_order | 6.398938 | 6.574185 | 1.026353 | 1.0496 | None |
| compact / all_free | 0.032308 | 0.035427 | 1.144792 | 1.1247 | None |
| compact / all_counted | 6.834011 | 0.025612 | 0.003411 | 0.0037 | 25000 |
| compact / all_count | 6.695548 | 0.001467 | 0.000199 | 0.0002 | 25000 |
| compact / all_next_counted | 6.709028 | 0.025478 | 0.003496 | 0.0042 | 25000 |
| compact / games_counted | 0.018227 | 0.025342 | 1.271189 | 1.4427 | 25000 |
| compact / union_name_filter | 26.775978 | 16.043160 | 0.603921 | 0.6113 | None |
| compact / union_year_order | 7.106050 | 6.447579 | 0.973592 | 1.0304 | None |
| extended / all_free | 0.029819 | 0.032778 | 1.046793 | 1.3895 | None |
| extended / all_counted | 7.337192 | 0.019279 | 0.002822 | 0.0037 | 25000 |
| extended / all_count | 7.035294 | 0.001453 | 0.000225 | 0.0003 | 25000 |
| extended / all_next_counted | 7.115421 | 0.019594 | 0.002979 | 0.0044 | 25000 |
| extended / games_counted | 0.018933 | 0.020330 | 1.113510 | 1.3821 | 25000 |
| extended / union_name_filter | 26.995870 | 16.520556 | 0.612309 | 0.6094 | None |
| extended / union_year_order | 7.159972 | 7.336511 | 1.018764 | 1.0387 | None |

## smoke-ubuntu-24.04-arm

Manifest SHA256 `cec41d55ae63e6d39b09b66ef84248489aeb5c689f77c06eca1174d8727bd319`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.029953 | 0.029913 | 0.990500 | 0.9115 | None |
| balanced / all_counted | 7.224625 | 0.022509 | 0.003113 | 0.0031 | 25000 |
| balanced / all_count | 6.966813 | 0.001988 | 0.000284 | 0.0003 | 25000 |
| balanced / all_next_counted | 7.210713 | 0.022284 | 0.003090 | 0.0031 | 25000 |
| balanced / games_counted | 0.022933 | 0.022537 | 0.982459 | 0.9777 | 25000 |
| balanced / union_name_filter | 28.944869 | 17.021884 | 0.588357 | 0.5901 | None |
| balanced / union_year_order | 7.257818 | 7.249758 | 1.044972 | 1.1922 | None |
| compact / all_free | 0.029249 | 0.028868 | 0.987865 | 1.0339 | None |
| compact / all_counted | 7.261400 | 0.022076 | 0.003037 | 0.0031 | 25000 |
| compact / all_count | 6.961060 | 0.001256 | 0.000180 | 0.0002 | 25000 |
| compact / all_next_counted | 7.272701 | 0.021893 | 0.003007 | 0.0031 | 25000 |
| compact / games_counted | 0.022361 | 0.022033 | 0.986731 | 1.0737 | 25000 |
| compact / union_name_filter | 28.926917 | 17.175630 | 0.593733 | 0.5980 | None |
| compact / union_year_order | 7.266648 | 7.317857 | 1.006467 | 1.0082 | None |
| extended / all_free | 0.030089 | 0.029609 | 0.982452 | 0.8654 | None |
| extended / all_counted | 7.234074 | 0.022445 | 0.003098 | 0.0049 | 25000 |
| extended / all_count | 6.953614 | 0.001856 | 0.000265 | 0.0003 | 25000 |
| extended / all_next_counted | 7.236301 | 0.022221 | 0.003065 | 0.0032 | 25000 |
| extended / games_counted | 0.022905 | 0.022457 | 0.979030 | 1.2020 | 25000 |
| extended / union_name_filter | 28.948491 | 17.101892 | 0.590178 | 0.5924 | None |
| extended / union_year_order | 7.256214 | 7.241882 | 0.998035 | 0.9905 | None |

## standard-ubuntu-24.04

Manifest SHA256 `3565703632e3739c071db2b643fe2189fd89b80907abc9c551871593691a4d87`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.034825 | 0.071879 | 2.189409 | 2.0002 | None |
| balanced / all_counted | 393.799845 | 0.050385 | 0.000126 | 0.0001 | 1000000 |
| balanced / all_count | 383.052112 | 0.003988 | 0.000010 | 0.0000 | 1000000 |
| balanced / all_next_counted | 400.651364 | 0.043717 | 0.000112 | 0.0001 | 1000000 |
| balanced / games_counted | 0.025653 | 0.044548 | 1.737357 | 2.1256 | 1000000 |
| balanced / union_name_filter | 1518.769634 | 976.834650 | 0.640312 | 0.6411 | None |
| balanced / union_year_order | 397.223890 | 399.066350 | 1.021793 | 1.0517 | None |

## standard-ubuntu-24.04-arm

Manifest SHA256 `b949dab901013d9046d36739c7c20bbb87e8a1692e1b1d2d9d1311689f5dec6b`.

| Profile / lane | Base ms | Candidate ms | Paired ratio | p95 ratio | Exact total |
|---|---:|---:|---:|---:|---:|
| balanced / all_free | 0.032585 | 0.031758 | 0.977780 | 0.9399 | None |
| balanced / all_counted | 329.299438 | 0.024066 | 0.000073 | 0.0001 | 1000000 |
| balanced / all_count | 320.443266 | 0.002160 | 0.000007 | 0.0000 | 1000000 |
| balanced / all_next_counted | 331.015675 | 0.023790 | 0.000072 | 0.0001 | 1000000 |
| balanced / games_counted | 0.024720 | 0.024008 | 0.971121 | 0.9746 | 1000000 |
| balanced / union_name_filter | 1359.411562 | 846.095159 | 0.622669 | 0.6229 | None |
| balanced / union_year_order | 329.765600 | 330.458017 | 1.002999 | 1.0014 | None |

## Interpretation and consolidated disposition

Both new query paths retain exact behavior and substantial native wins. At 1M, counted unfiltered page+headers takes 0.050 ms x64 and 0.024 ms ARM64 (baseline 394/329 ms); exact count takes 4.0/2.2 microseconds. Either-player filter also improves on this separate corpus/build, which is intentionally not the same physical index as the staged name harness. The 1M year-sort unchanged guard is +2.18% paired/+5.17% p95 x64 and near-neutral ARM64. A 25k ARM Balanced year guard has +4.50% paired/+19.2% p95 despite unchanged pooled median, and one Extended Games-counted tail is +20.2%, absolute microseconds. Disclose rather than claiming universal zero regression.

There is a repeated **x64 micro-lane relative regression** in unchanged count-free and Games-counted pages on the larger corpora. At 100k median absolute increases are 23.6/15.9 microseconds; at 1M 37.1/18.9 microseconds, with 1M paired ratios 2.19/1.74 and p95 ratios 2.00/2.13. ARM64 is near-neutral. Individual earlier pure counted builds also showed smaller relative tail variance. No semantic failure or material daily latency regression is established, but these measured slowdowns should not be described as neutral. The next exact registry-converged candidate must repeat this guard and inspect any stable causal code-generation or routing effect; no speculative runtime edits or blanket waiver here.

Correctness [52506342902](https://github.com/forceply/plybyte/actions/runs/52506342902) is actually 13/13 green: macOS ARM first attempt canceled before any step, failed-only retry job `162450428015` completed all 15 steps successfully (11:18:14Z–11:21:04Z); Intel `162450498166` completed all 15 steps. The independent name matrix [52506342877](https://github.com/forceply/plybyte/actions/runs/52506342877) passed 6/6, see `combined-native-name-raw-audit.md`; altogether 7,280 paired raw observations independently reconciled. Strict OpenSpec/format and original independent behavior tests are retained. This qualifies the current combined source as an engineering candidate, **not a release**; actual published GigaChess and PgnVault dependency convergence, package qualification, selected workload performance rechecks and separate owner disposition remain. No production Git dependency or downstream workaround.
