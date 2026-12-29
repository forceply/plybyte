# Sketch-only rich 100k paired screen — advance to standard 1M

Exact96bfb4ed2589fcd040c0344bff65f60ac4cb3e5e, [paired execution52516076089](https://github.com/forceply/plybyte/actions/runs/52516076089), [strict correctness52516076174](https://github.com/forceply/plybyte/actions/runs/52516076174) 13/13 passed, both actual Macs. Index crate byte-identical to baseline9a061570, original single-record decoder unchanged. Both arms include identical read-only seal accessor and boundary-only timers. Artifacts18143022936 sha256:9fb9d7b94357a0f1490c737c32596995e3e2cac33928ebcbdd5d00780bf9558b (x64),18142394314 sha256:766889f3ad7740d1b0dd56c72b93fce6e61d586ce234fe84cfe4e360e496a3f5 (ARM64); every manifest checksum verified.

All 12 full verified copies have identical full occurrence seal80e997f57c69b11490e94b05b443c4008f6fdc14f4123833d00a29785977da77 and logical591c66b0f7e69bd13f08af96c8affcac447df657574c4a64cf0ff2ed816c9cae, 4552 covered keys, 216571904 compacted bytes. Every workload digest, restored edit result, cancellation and reopen matches. HWM all near 1.633 million KiB. Three paired block log-ratio geometric means and t(2) 95% CI; queries use independent seven-sample median in each process.

| Phase/workload | x64 | ARM64 |
|---|---:|---:|
| Whole verified ready |1.0987 [1.0847,1.1128]|1.0918 [1.0807,1.1031]|
| Profile construction |1.1738 [1.1518,1.1961]|1.1692 [1.1425,1.1966]|
| Verification/close |1.0004 [.9859,1.0150]|.9990 [.9907,1.0074]|
| Record witness32 |1.0173 [1.0088,1.0260]|1.0019 [.9987,1.0050]|
| Complete witness |1.0172 [.9996,1.0351]|1.0050 [.9979,1.0122]|
| All-variation counted page |1.0136 [1.0060,1.0213]|.9973 [.9731,1.0221]|
| Ordinary opening |1.0215 [.9441,1.1052]|.9881 [.9847,.9914]|
| Five long pages |1.0150 [1.0043,1.0259]|.9991 [.9912,1.0070]|
| Finite first record |1.0155 [1.0057,1.0255]|1.0025 [.9964,1.0086]|

Actual median x64 profile42–45s baseline (median44.763) to38.285s; ARM36.992→31.837s. Verified-ready median74.217→67.657s x64 and62.833→57.816s ARM. Copy/open noisy sub-second. ARM ordinary opening ~1.2% adverse (unchanged runtime path, below material guard). One x64 full witness p95 outlier12.864→14.471ms in block2, other blocks improve; report, do not characterize all p95 as passing. Individual-record bottleneck remains. Advance this exact sketch-only source to standard1M paired screen; no release/default/new format.
