# Million-game sketch-only qualification — admit as build-only improvement

Exact candidate runtime96bfb4ed2589fcd040c0344bff65f60ac4cb3e5e (normal strict correctness [52516076174](https://github.com/forceply/plybyte/actions/runs/52516076174), 13/13 including both Macs); workflow/evidence-only revision fbd2bf98c8727ff57edee367ddea55b36a9d5883 has identical crate and manifests. [Paired standard1M run52520910198](https://github.com/forceply/plybyte/actions/runs/52520910198), both actual Linux hosts successful. Artifacts18147967744 sha256:126f2b84ed6f153cc29135e1e44953eb58bb6908e6d667eee282023e24bd6915 (x64),18149675632 sha256:ec4950427d4ea1b226a8a452363c3d0aafbae42894bedf36f5564f18260dcb0e (ARM64). Every raw manifest checksum verified (remove evidence/ prefix in downloaded directory). Same public verified corpus and baseline9a061570 with identical research-only seal measurement accessor.

All twelve independently constructed million-game Extended copies have exact occurrence seal 8f684919df1d2e4c1bd001081ac54ece82e69d64a8ce097fb24f7d807063adae, exact logical SHA256 f163a6dd2e315a0f29aebeca491256b3c364838c1e0a2b23dfa5efd4967539d5, 30750 selected positions, exact890146816 compacted bytes. Every full witness, counted page, ordinary opening, five long pages and finite first/individual record result digest matches. Eight replace/restore cycles per process, exact witness restoration, pre-cancellation atomicity, stale prepared-handle rejection, reopen independent verification and logical equality verified.

Three interleaved paired process blocks per architecture, each with seven warm samples per lane. Ratios report geometric mean baseline/candidate and two-sided t(2) log-ratio confidence intervals. These are not cold OS cache tests.

| Phase/workload | x64 ratio [95% CI] | ARM64 ratio [95% CI] |
|---|---:|---:|
| Whole verified-ready |1.0874 [1.0527,1.1234]|1.0593 [1.0191,1.1011]|
| Profile construction |1.1515 [1.1049,1.2002]|1.1147 [1.0867,1.1433]|
| Verify and close |1.0034 [.9879,1.0192]|.9908 [.9287,1.0569]|
| Copy/open |1.1889 [.8240,1.7154]|.9620 [.8662,1.0684]|
| Individual e4 witnesses32 |1.0189 [.9812,1.0580]|1.0315 [.9196,1.1571]|
| Complete e4 witnesses |1.0089 [.9560,1.0647]|1.0001 [.9939,1.0063]|
| All-variation counted page |1.0362 [.9934,1.0809]|.9993 [.9776,1.0214]|
| Ordinary opening |1.0026 [.9343,1.0759]|.9848 [.9748,.9950]|
| Five long pages |1.0192 [.9623,1.0795]|1.0024 [.9879,1.0171]|
| Finite first record witnesses |1.0076 [.9438,1.0756]|1.0024 [.9997,1.0052]|

Actual medians-of-three builds: x64 156.272→134.809s, ARM154.829→139.117s; whole verified-ready264.455→241.515s and265.245→250.073s respectively. Construction gain13.7% and10.1% in median absolute time, independently supported by paired intervals. Whole HWM near5.96million KiB, nearly unchanged per pair, file size identical. CPU user seconds x64 base515.69–519.36/candidate494.08–498.62, ARM564.98–572.74/552.39–558.00; full process includes benchmark, verification and edit probes.

Do not claim every microbenchmark is faster: ARM ordinary opening has a consistent minor (~1.54%; p95 +1.15–1.88%) regression, also seen at rich100k, below material guard; unchanged query path. All other warm lanes neutral/inconclusive, x64 nominally slightly faster. Edit tail samples noisy (eight operations per process), isolated x64 replacement p95 +10.4% block3, ARM +7.2% block1, other blocks neutral or improved, no persistent adverse direction. Selective-decoder combined candidate previously rejected due confirmed 6–8% bulk page regression; no change to record lookup or codec in current source. Current rich and 1M evidence supports admitting only same-sketch observation fusion with existing format/profile/selection, after dependency convergence requalification. Do not adopt low caps into Balanced, change defaults, remove Extended, extrapolate 12M results, or publish from this research branch.
