# Corrected integrated source qualification

Exact source dacc30d9e59a51dcdb76f0c3cadb9b88bd667914.
ChessDB 86bdaeb75f037595f6a580a410e8b636ea8bb2b3,
CBVault 82ecbeafa0734a898a29789bb5775973601e613a.
All evidence in this directory is attributed to that source.

- 49177700588: benchmark laboratory 2/2, 25K annotation attachment
  oracle 25,000/25,000, zero different trees, equal normalized hash.
  Native 85/85 smoke and 86/86 rich cells, no missing or mismatched
  results, runtime LMDB 1.0.3.
  Frozen original cross-engine matrix 29/29 smoke, 10/10 rich,
  original recovery passed. Historical source and current native
  evidence deliberately separate.
- 49177699565: final opening comparison 4/4 jobs, 64 complete cells,
  no adverse cells vs either incumbent; nine inconclusive cells vs
  historical baseline, all at 25K. Root first-page improvement
  27.3–28.6% at 25K, 26.8–27.0% at 100K. Raw reports retained.
  No equivalence or zero-regression claim; earlier adverse results
  remain in 030-hosted and confirmation in 030-final-inputs.
- 49177700656: prepared explorer 7/7.
- 49177700694: durability 7/7.
- 49177700624: correctness 12/13. One failure in test direct_native
  at line 144: expected old modern coordinate index 5, actual index 3.
  This synthetic fixture had incorrectly reused classic stored replay
  coordinates for 2CBH. Independently remapped authored raw modern
  coordinates to the same expected logical tree and added whole-tree
  equality across both formats and read modes. The original expected
  logical annotations, coverage and committed-prefix assertions remain.
  Targeted local MSRV smoke test passed; hosted correctness required.
- 49177700678: archive rehearsal failure on Linux/macOS before package
  production: attempted cargo fetch of upstream registry-only source
  workspace while ChessDB 0.4.0 is not yet public. Exact-staged path now
  registers coordinator's immutable archives directly and mirrors only
  dependencies already fetched by current development graph. Local
  archive-only packaging succeeded, six archived lockfiles checked for
  exact dependency checksums. Hosted package consumer, prepared
  explorer, CLI, platform identity and final exact archive set remain
  mandatory.

Remediation only touches test fixture and packaging harness; no native
production code, vendor code, dependency pins or statistical gates changed.
No merge or publication authorized.
