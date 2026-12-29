# Exact selective occurrence screen (research only)

Source: dc93b9d788aa173240e33ce8f9ec7e0b73f8f3b7; hosted [52500307182](https://github.com/forceply/plybyte/actions/runs/52500307182), both actual x86-64 jobs passed. Strict research checks at 9a061570671590c4d82628f466dc779253b98182: [52501380858](https://github.com/forceply/plybyte/actions/runs/52501380858) 12 passed, Apple Silicon cancelled without steps; no claim of Mac ARM qualification. All original artifact manifest checksums verified. Artifact ZIP digest per GitHub: rich 18135383744 sha256:8dcbf6fe12854ad395c7c41fb096f6615e3d4d3ad1ed33061685f297f2cbe939; standard 18138846891 sha256:ad35afcb3960a47ed2e16d45b3dc5511fc210e984efb39690180e80ed8331273. JSON copies in this directory.

| Corpus/profile | Compact | Balanced | Extended | top128 experiment | top1024 experiment |
|---|---:|---:|---:|---:|---:|
| Rich 100k compacted MB |147.542|203.837|216.572|208.179|211.325|
| Rich ready verified seconds |4.181|27.632|57.751|56.398|56.927|
| Standard 1M compacted MB |407.187|666.477|890.147|696.033|717.529|
| Standard ready verified seconds |11.378|110.068|234.484|216.640|222.952|

Exact all-variation witness and counted page operations benefit strongly when covered (1M e4 full witnesses 3658.065 vs 60.741 ms; all-var e4 counted page 3372.457 vs 33.921 ms; d4 page 4985.428 vs 16.507 ms). Both low caps cover only five of twelve sampled targets at 1M; Extended covers seven. Ordinary and prepared opening queries, finite mainline counted pages, material/compound guards remain essentially unchanged. In contrast individual e4 witness requests across 32 records cost 0.446 ms Balanced vs 10.300 ms top128, 10.291 ms Extended (100k rich 0.739 vs 20.777/20.854 ms). Dense full-row decoding explains this distinct cost. All result digests, logical data, eight replace/restore cycles per arm, pre-cancel atomicity and reopen verification match. First observed is not forced OS cold. Material guard repeated once; Compact is first observation only. No inference to 12M.

Disposition: keep production Balanced and Extended distinct; reject both caps as default Balanced additions on current evidence. Preserve existing format/profile decisions. A narrow research follow-up examines (a) collecting the identical saturating sketch during hybrid observations (not deduplicated memberships) and (b) validating the entire occurrence row with reusable paths while retaining only the requested record. Direct replay bypass rejected because it may hide existing corruption errors. No publication or production selection from this branch.
