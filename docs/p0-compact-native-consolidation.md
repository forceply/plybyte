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

## Accepted P0LAB05 evidence and next integration

Official compact layout run 47311637475 passed at 25k and 100k: physical
107859968 -> 101670912 and 1609248768 -> 1072394240 bytes respectively.
The canonical logical hashes, exact page and aggregate identities, restored
record hashes and repeated-edit traces agreed. Position-index table is
unchanged at 76468224 and 862449664 bytes respectively (including aggregate
rows); separate sparse text/variation tables account for the major rich
corpus savings. No inferred 1M figure; extend the same hosted comparison.
Independent 47311637288 passed both worker counts, 40 membership/page and
40 occurrence checks per worker configuration. Positive typed scope tests
also passed. Installed package run 47311637290 passed 19/19 jobs; representative
native portability rerun 47311637314 passed after a cancelled macOS ARM
producer. The newer 1M mutation run remains pending.

Automatic fragment planning: real secondary candidate set used before
replay; selective indexed metadata and broad short initial fragments choose
direct borrowed replay; other fragments use combined sparse/early/terminal
summary, with terminal pruning favored even for early queries. All paths
retain the same matcher, prefix proof off, exact path unchanged. Material
patterns use the existing conservative summary path. Developer diagnostics
record route counts, stages and actual replay work; exact diagnostics expose
cached aggregate eligibility. Same-file auto/direct/summary vs CBVault
benchmark added with matched workers and five paired warm samples. Still
requires measured planner results, larger-tier tests and broader adaptive
selectivity (not a fully qualified planner yet). Repeated chunk metadata
candidate construction remains a potential optimization.

Dictionary reclamation is explicit and transactional: no refcount write
on ordinary edits, scan compact headers to collect live names, rebuild
dictionary and remap internal IDs while preserving stable logical records.
Bounded at 1M dictionary names and 64 MiB live name payload; run on private
maintenance generation, then compact/verify/publish. Names are exact
UTF-8 interned strings, not normalized entity identities; case-normalized
search remains in secondary keys. No global rename implied by changing a
game association. Local test covers repeated name edits, unrelated records,
pre-cancel, generation change and subsequent insertion. Large maintenance
and multi-process fairness remain acceptance work.

Shared API proposal establish-shared-chessdb-contract is additive and
provisional. Do not extract/publish until maintainers agree. Existing
exact/advanced semantic tests remain authoritative.

## Completed production regression (2026-12-04)
47317198480 passed all four jobs, including 1M on official LMDB 1.0.3.
Verified canonical corpus and 30 samples/operation. At 1M median/p95 ms:
annotation .375/.403, header .723/.830, mainline .841/1.068,
variation 1.069/1.129, rating 1.562/2.131, insert 2.205/2.245,
delete 2.022/2.105, restore 2.487/3.203. Allocated bytes including side
files unchanged at 4,731,627,648 during trace. Distinguish this from
compacted file size; 1M compact A/B still running.
47317198597 actual automatic planner passed one/four worker gates.
Four-worker auto vs CBVault ms: rare 4.270/42.851, compound mirror
4.651/54.703, ending+position 5.244/41.069, initial 4.624/1.918,
strict-last-2 8.776/5.153. Manual direct 6.685 for strict-last-2,
indicating remaining planner opportunity. No universal superiority claim.
Archived complete evidence; convergence code remains on separate draft branch.

## Million-game compact comparison completed

Run 47317198320 passed 25k, 100k rich and 1M standard compact A/B,
including canonical hashes, exact page/aggregate identity and restored
record hashes. The 1M compact file is 4,525,064,192 bytes versus
4,811,128,832 bytes before (5.95% reduction). See the raw report for
exact component sizes. Authoritative game columns occupy roughly 280 MB;
position postings/aggregates and secondary indexes dominate the file.
Root-page median 26.5 -> 62.3 us; aggregate 3.726 -> 4.9075 us.
These regressions are not dismissed. Commit 1acdb93 eliminates two
temporary header/dictionary key allocations and prefers direct replay
for mainline last<=2. Its correctness run 47338861499 passed; fresh
native paired/compact/mutation qualification remains in progress.
The independent prepare-native-developer-preview change defines
promotion of the qualified implementation into native package/API,
optional index coverage, production bindings, operational qualification
and owner acceptance. It does not depend on convergence or format freeze.
