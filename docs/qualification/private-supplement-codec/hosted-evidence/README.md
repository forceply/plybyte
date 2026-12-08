# Hosted supplemental codec and opening controls

449e304 correctness run 48102047171 (including macOS ARM64 rerun)
11/11 successful. Codec 48102047285: 9/9 jobs, 24/27 intervals
below baseline, three bare-retrieval intervals include parity.
No compensation, no proof of zero slowdown for those three cells.
Bare selected dictionary page/count median reductions 38–46%.
Opening 48102152745 completed 64 cells including one million records;
its workflow execution success did not enforce a strict performance gate.

4beb638 controlled repeat 48112295563: 4/4 hosted jobs, 40 paired
process blocks each, two seeds at 25k and 100k Reference. All result
identities and fixture hashes verified. 24 of 64 cells have positive
intervals across the four jobs (5+2+4+13). Previously flagged 25k
either rows +7% becomes +1.24% [1.01%,1.76%] on one repeat; other
repeat does not flag it. e4 counted and next repeatedly flagged.
100k e4 counted +1.27% and +0.57%, not-control rows +1.46% and
+0.57%. Stage receipts do not show a single consistent cause; record
and posting counts unchanged. Do not discard these flags as noise.

a31b4d5 diagnostic (run 48118133918) isolates original opening
baseline 66aa8144, source-identical rebuild, pre-codec native
de40562, codec candidate 449e304 (benchmark-only adaptations),
and same-executable repeats. Forty paired blocks with CPU affinity;
four independent jobs. No new physical format change. Pending
attribution; no review acceptance. Full native repin and independent
extended codec/digest remediation remain separate.
