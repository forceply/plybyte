# Initial isolated screen

Brett source: Lakis01/Brett, revision 61cf21fa7f9a05f7031df5287e20b04741d9a7be, MIT code. No external source or ICCF data copied. Its 56-byte mainline summary motivates testing a different, independently implemented 56-byte all-variation screen: six ever planes plus always home-rank pawn bits. Unrepresented facts remain unknown. The experiment is separate from the release candidate.

Screening and survivor replay are measured separately against the existing verified sparse screen, with exact replay truth and a candidate-superset assertion, on deterministic 25k/100k generated legal games and canonical semantic fixtures, two seeds. The build currently derives both encodings from the same full summary. This is an initial feasibility screen, not a claim of construction/mutation or real-corpus parity; no production adoption, no persistent schema change. 


## Hosted evidence: 2026-12-08

Run: https://github.com/forceply/plybyte/actions/runs/48166177061
All four jobs (25k/100k records, seeds 19471/4824) completed successfully.
The 72 query/corpus/seed configurations checked membership against exact replay.
These are generated legal games plus canonical semantic fixtures, not a Mega DB or Brett ICCF corpus reproduction.

- Sparse summary: 183.07–183.12 bytes/game; structural screen: 56 bytes/game.
- The supported mainline examples preserve candidate counts: Pe4 pe5 Nf3, Bc4, Na8.
- At 100k, those three screens are 3.18–3.49x faster; screen plus replay ratios are 0.619–0.956.
- Qa8: 773/796 sparse candidates versus 100,000 structural candidates; total cost ratio 68.6/67.8.
- Xe4: 47,857/47,867 versus 100,000; total cost ratio 2.47/2.49.

Decision: do not replace the general sparse summary. Retain a specialized predicate-aware experiment only. No production format or query planner change is accepted. A future integration would require a proven eligibility classifier, full real-corpus and mutation/durability qualification, and independent review. The experiment is not evidence for final API acceptance.
