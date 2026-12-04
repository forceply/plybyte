# P0 compact native consolidation

## Decisions and scope

- Integrated P3 PRs #3/#4 (3bab4ca) in fd8cc5d; subsequently imported
  borrowed material/pawn matcher and tests from 2e88026723ec0d7015bf65e8fa7e4e8699d614c2.
- Select sparse reachability + bounded early32 + terminal byte as the
  production candidate, not a frozen on-disk format. P3's official 25k/4-worker
  run 47307179400 at 3bab4ca measured 159.656 logical B/game and 4,829,184
  live summary table bytes. Terminal classification adds 32 KiB to that
  compacted file and improves ending+position 41.029 -> 5.419 ms (CBVault
  vs candidate). Full evidence resides on P3's evidence branch 65cf2f8.
  Best-per-query numbers are not measurements of an automatic planner.
  Prefix proofs remain disabled by default. P3 owns remaining scale/algorithm
  qualification; P0 owns native integration and shared API.
- P0LAB05 compact record columns: one authoritative LMDB environment;
  dictionary-backed exact UTF-8 names with separate source entity IDs;
  unframed 2B/ply standard mainline, explicit custom start; optional
  independently stored variation moves and text/NAG records. Logical PBX2
  transport and exact posting keys unchanged. No old-format reinterpretation.
- Dictionary is append-only in this experimental generation: no reuse or GC
  of IDs; obsolete names require future rebuild/GC qualification. SHA-256
  reverse lookup rejects collisions, never aliases. Typed imported facts
  remain a separate optional column; further metadata dedup may be worthwhile.
- Mainline and variation searches do not load textual annotation records.
  Mainline fragment and material routes use the same P3 borrowed moves2
  matcher. The temporal and exact search routes remain distinct.
- No format freeze, publication, upstream submission or BlindBase migration.

## Acceptance

The compact-layout workflow compares fd8cc5d and current source on the
same native annotated 25k/100k corpora, official 1.0.3, identical terminal
summary profile, canonical logical SHA-256 before and after restored edits,
per-table bytes, exact page/count/aggregate digests and repeated edit costs.
No performance claims until results are checked. Independent membership/
occurrence and six-platform package workflows are separate required gates.
P0 local bundled tests are supplementary only.

The million-game durable baseline from 47245425242 uses the historical
GigaChess 0.3.0/mainline input and older mutable schema; median annotation,
header, mainline, variation, rating, insertion and deletion latencies in ms
were .445, .582, .762, 1.119, 1.626, 2.013 and 2.032 respectively.
All sample counts, canonical identity and runtime version are retained
in the standard evidence directory. No direct claim of equivalently indexed
SQLite write comparison. These are not P0LAB05 results.

The newer 47275238307 matrix also completed (GigaChess 0.3.1, prior
P0LAB03 with advanced summaries), with verified input hashes and 30 samples
per operation. At 1M, medians/p95 ms: annotation .452/.488, header .583/.629,
mainline .886/1.071, variation 1.240/1.335, rating 1.601/2.520, insert
2.147/2.184, delete 2.169/2.208. Native physical allocation including side
files was 4,941,019,264 bytes before and after the measured trace. These
remain historical noncompacted measurements, not final schema data.
