# Combined candidate native name qualification

Exact candidate `705226b3478c31d843857dc926d981ae420e1d36`, [52506342877](https://github.com/forceply/plybyte/actions/runs/52506342877), all six jobs pass. Independent artifact checksums, exact IDs, totals, cursor/more and full header digests reconciled across 3,360 raw observations. Four ABBA process blocks, seven samples per arm per block. Wall milliseconds and geometric paired block-median candidate/base ratios; pooled nearest-rank p95 ratio, smaller is better. Native only, not app IPC. Baseline published 0.3.0.

## rich-ubuntu-24.04

Manifest SHA256 `56f84e2e712fa7774a6245ea199f56e80decaba195b59fbbbfd1f9fdd8f8d3f5`

| Lane | Baseline ms | Candidate ms | Paired ratio | p95 ratio | Total |
|---|---:|---:|---:|---:|---:|
| either_absent_free | 104.018235 | 52.479951 | 0.498527 | 0.4905 | None |
| either_known_free | 15.369563 | 7.888609 | 0.507743 | 0.5018 | None |
| either_known_counted | 107.486267 | 56.399949 | 0.516553 | 0.5085 | 143 |
| either_broad_free | 0.053174 | 0.037200 | 0.704531 | 0.6895 | None |
| either_broad_counted | 106.597664 | 53.321898 | 0.494714 | 0.4832 | 82414 |
| either_broad_next_counted | 106.326290 | 53.500718 | 0.497936 | 0.4903 | 82414 |
| single_guard | 32.144565 | 31.518088 | 0.984894 | 0.9823 | 138 |
| different_needles_guard | 109.859064 | 108.794459 | 0.978786 | 0.9346 | 57991 |
| all_guard | 16.344362 | 0.023740 | 0.001439 | 0.0014 | 100000 |
| year_guard | 16.440415 | 16.518549 | 1.007166 | 1.0288 | None |

## rich-ubuntu-24.04-arm

Manifest SHA256 `c8e4d87a63279cafb301b651811f2cb6c788995357c5aa354e8bb95da117539d`

| Lane | Baseline ms | Candidate ms | Paired ratio | p95 ratio | Total |
|---|---:|---:|---:|---:|---:|
| either_absent_free | 74.160179 | 39.753957 | 0.535358 | 0.5389 | None |
| either_known_free | 10.835470 | 5.886512 | 0.544439 | 0.5499 | None |
| either_known_counted | 75.494980 | 41.444292 | 0.550026 | 0.5532 | 143 |
| either_broad_free | 0.035702 | 0.025438 | 0.710847 | 0.6646 | None |
| either_broad_counted | 74.120890 | 39.884076 | 0.538742 | 0.5417 | 82414 |
| either_broad_next_counted | 74.195610 | 39.921467 | 0.538151 | 0.5404 | 82414 |
| single_guard | 22.895435 | 22.996930 | 1.004674 | 1.0071 | 138 |
| different_needles_guard | 75.903932 | 76.242660 | 1.003136 | 1.0081 | 57991 |
| all_guard | 10.974118 | 0.016663 | 0.001518 | 0.0016 | 100000 |
| year_guard | 11.028530 | 11.014756 | 0.999122 | 1.0002 | None |

## smoke-ubuntu-24.04

Manifest SHA256 `ddb99a2dc0dd1852a583ab387c08209c740d59fda1b2974bc3144c6a2cd68098`

| Lane | Baseline ms | Candidate ms | Paired ratio | p95 ratio | Total |
|---|---:|---:|---:|---:|---:|
| either_absent_free | 20.075114 | 11.615968 | 0.572433 | 0.5531 | None |
| either_known_free | 2.423871 | 1.377252 | 0.561495 | 0.5417 | None |
| either_known_counted | 20.202976 | 11.711234 | 0.574088 | 0.5534 | 106 |
| either_broad_free | 0.037922 | 0.025507 | 0.679021 | 0.7047 | None |
| either_broad_counted | 20.144330 | 11.687583 | 0.574504 | 0.5570 | 21325 |
| either_broad_next_counted | 20.170349 | 11.704629 | 0.574483 | 0.5569 | 21325 |
| single_guard | 6.428069 | 6.400090 | 0.995973 | 0.9924 | 54 |
| different_needles_guard | 20.499639 | 20.141492 | 0.971623 | 0.9392 | 15469 |
| all_guard | 2.952351 | 0.017553 | 0.006009 | 0.0073 | 25000 |
| year_guard | 2.949022 | 2.871878 | 0.973660 | 0.9452 | None |

## smoke-ubuntu-24.04-arm

Manifest SHA256 `f66ec822568db520a5f64f3ab6ddba83843ff402ea1d74c0c1fa79d4c6261d8f`

| Lane | Baseline ms | Candidate ms | Paired ratio | p95 ratio | Total |
|---|---:|---:|---:|---:|---:|
| either_absent_free | 24.804255 | 13.224040 | 0.533044 | 0.5333 | None |
| either_known_free | 3.020921 | 1.601384 | 0.529971 | 0.5330 | None |
| either_known_counted | 24.886771 | 13.338166 | 0.536332 | 0.5383 | 106 |
| either_broad_free | 0.048377 | 0.035837 | 0.734586 | 0.6340 | None |
| either_broad_counted | 24.661427 | 13.206736 | 0.538563 | 0.5458 | 21325 |
| either_broad_next_counted | 24.686992 | 13.222992 | 0.535772 | 0.5360 | 21325 |
| single_guard | 7.572197 | 7.552408 | 0.997685 | 0.9959 | 54 |
| different_needles_guard | 25.080481 | 25.088915 | 1.000487 | 0.9986 | 15469 |
| all_guard | 3.765227 | 0.023269 | 0.006179 | 0.0077 | 25000 |
| year_guard | 3.791492 | 3.805768 | 1.009517 | 1.0249 | None |

## standard-ubuntu-24.04

Manifest SHA256 `351cb7c8d6c075b1a33f5ce50f8d45d7fcfdea1023a93e89df1dae3583c2ffac`

| Lane | Baseline ms | Candidate ms | Paired ratio | p95 ratio | Total |
|---|---:|---:|---:|---:|---:|
| either_absent_free | 788.115395 | 457.572910 | 0.586370 | 0.6160 | None |
| either_known_free | 2.173627 | 1.183520 | 0.597496 | 1.0765 | None |
| either_known_counted | 783.243441 | 460.905003 | 0.587678 | 0.5754 | 264 |
| either_broad_free | 0.035709 | 0.024842 | 0.698255 | 0.7281 | None |
| either_broad_counted | 788.996331 | 459.757846 | 0.581825 | 0.5724 | 844254 |
| either_broad_next_counted | 784.769238 | 460.996974 | 0.585692 | 0.5990 | 844254 |
| single_guard | 260.478056 | 255.106766 | 0.981348 | 0.9002 | 133 |
| different_needles_guard | 805.840716 | 784.519134 | 0.975026 | 0.9575 | 604682 |
| all_guard | 113.391137 | 0.016611 | 0.000149 | 0.0001 | 1000000 |
| year_guard | 112.771824 | 106.303115 | 0.960330 | 1.0385 | None |

## standard-ubuntu-24.04-arm

Manifest SHA256 `9045a5b695178c0303a109556a14c14a575a7dfaa5b9827030659aadeba7de50`

| Lane | Baseline ms | Candidate ms | Paired ratio | p95 ratio | Total |
|---|---:|---:|---:|---:|---:|
| either_absent_free | 1158.698071 | 670.840842 | 0.577896 | 0.5743 | None |
| either_known_free | 3.123068 | 1.658892 | 0.531958 | 0.5302 | None |
| either_known_counted | 1161.976860 | 675.096271 | 0.579775 | 0.5758 | 264 |
| either_broad_free | 0.050725 | 0.038654 | 0.766053 | 0.8486 | None |
| either_broad_counted | 1153.177148 | 672.285076 | 0.581587 | 0.5751 | 844254 |
| either_broad_next_counted | 1154.055866 | 671.993611 | 0.580262 | 0.5720 | 844254 |
| single_guard | 372.660300 | 378.185852 | 1.014434 | 1.0054 | 133 |
| different_needles_guard | 1173.219228 | 1183.866489 | 1.009394 | 0.9957 | 604682 |
| all_guard | 153.675873 | 0.025159 | 0.000165 | 0.0002 | 1000000 |
| year_guard | 155.679719 | 155.943555 | 1.003434 | 0.9938 | None |

The all_guard now intentionally benefits from the independent unfiltered counted optimization. All genuinely unchanged guards have paired ratios approximately 0.960–1.014 and pooled p95 ratios at most 1.039; previous independent ARM1M different-needles noisy tail is not reproduced (now 0.996). The 1M x64 known-name free-page target pooled median improves from 2.174 to 1.184 ms, while p95 rises 7.65%; disclose the isolated tail. No change to API, storage or other query lanes is implied.

Published native dependencies must still be converged after GigaChess and coordinated PgnVault actual registry releases: the current measured candidate intentionally retains published GigaChess 0.6.0 and PgnVault 0.3.2. Future candidate must resolve a single exact compatible published PgnVault core/driver version (including optional CBVault dependency chain where supported), no production Git pin or app-level override. Requalify native, PGN/write semantics, staged construction, package identity and performance against actual registry versions. No merge/tag/publish authorized.
