# Initial isolated screen

Brett source: Lakis01/Brett, revision 61cf21fa7f9a05f7031df5287e20b04741d9a7be, MIT code. No external source or ICCF data copied. Its 56-byte mainline summary motivates testing a different, independently implemented 56-byte all-variation screen: six ever planes plus always home-rank pawn bits. Unrepresented facts remain unknown. The experiment is separate from the release candidate.

Screening and survivor replay are measured separately against the existing verified sparse screen, with exact replay truth and a candidate-superset assertion, on deterministic 25k/100k generated legal games and canonical semantic fixtures, two seeds. The build currently derives both encodings from the same full summary. This is an initial feasibility screen, not a claim of construction/mutation or real-corpus parity; no production adoption, no persistent schema change. 
