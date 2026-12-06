# P3 material and temporal execution experiment

Base: current accepted P0 milestone record 2dd9b10. Do not change
accepted 0.2 release. All work is on research/p3-native-material.
Original contribution: Tulio Vianna (tuliovianna-lab), CBVault PR 16.
The contributor head f4a8048 is NOT the corrected reference. Pin review
branch 252ea14d50392a7daf08a700238a60d17b584730 (CBVault CI 47601678592
and material qualification 47601678439 successful); acceptance/merge
still owned by CBVault reviewer and P0. Source and MIT attribution
retained beside material_experiment/semantics.rs. This is an experimental
source-sharing extraction to make native measurement possible before
a common package/type exists, not a competing permanent material engine.
Adapt error/window interface and Rust 2021 syntax only. Replace this
temporary copy with the coordinated shared compiled predicate at adoption.

## Capability matrix

| Predicate | Existing native Pattern | Corrected CBVault review | Experiment |
|---|---|---|---|
| Per-side role counts | yes | yes | reused |
| Minors B+N | no | yes | reused |
| Nonpawn total includes king | no | yes | reused |
| Signed difference Black-White | no | yes | reused |
| Combined total | no | yes | reused |
| Colour swap incl pawn boxes | no | yes | reused |
| Doubled/passed/connected/isolated/backward | exact pawn square masks only | yes, each positive/negative | reused |
| Opposite/same bishop colour | no | yes, exactly one each | reused |
| Good/bad bishop | no | strict pawn majorities | reused |
| File symmetry/asymmetry | no | yes | reused |
| One/both wings | no | yes (pawnless is not one wing) | reused |
| Inclusive last/persistence/initial | fragment only | yes mainline | existing label rule, mainline replay |
| Board-derived exact material | manual per-role range | yes | reused |
| Tablebases/blocked/not blocked | no | explicitly unsupported | refused |

Material remains mainline-only for exact CBVault parity. Independent
Position/Material pages mean independently existential in one record;
the combined record may use Position variation matches, but cannot
satisfy Material exclusively in a variation. Simultaneous board
conjunction and same-branch persistence are distinct possible contracts,
not part of the corrected CBVault page semantics. No final public
query types or bindings. The experiment deliberately does not advertise
new public support in released PlyByte.

## Implemented zero-storage-cost proof

Use existing 12 per-role min/max bounds, ever/always masks, and optional
early union. Sum interval endpoints for minors/nonpawn/combined totals;
signed difference interval [black_min-white_max, black_max-white_min];
evaluate each colour orientation independently. For positive pawn
features require enough possible pawns, bishop-colour boxes require
possible single bishops with reachable square colours, good/bad needs
pawns of both colours and at least one bishop; wing and symmetry
necessary conditions use ever/always masks. Negative pawn predicates,
asymmetry and unconstrained joint conditions remain conservative replay
fallbacks. Early-window maximum counts tighten from popcount of early
ever masks; full-game minima remain lower bounds. Missing early extension
never rejects. Existing summary build already includes promotion and
all variations, so mainline-only filtering cannot be falsely narrowed to
one path. No extra bytes, codec, schema or mutation maintenance introduced.
No claims yet of selective material postings or measured acceleration.

Native hidden scanner merges ordered header/summary cursors or ordered
metadata candidates, projects record kind and filter-relevant metadata,
borrows moves2 and emits canonical ordered hits. Four internal experiment
arms direct, full summary, early summary, automatic. Automatic provisional
heuristic skips summary for first-hit start-eligible predicates or small
metadata candidate sets. Not a public profile selector. All arms use
the same pinned board evaluator and exact endpoint semantics. Stage and
replay counters retained. Compare only after CI. Existing fragment,
variation, opening-cache and count-free API untouched.

## Temporal preparation

Ordered board/next-edge event visitor uses existing validated moves2,
initial/terminal endpoints, inclusive FEN/relative labels, cancellation.
Actual before/after placement delta supports future capture, promotion,
castling and EP observation without inventing piece identity. Experimental
single-mainline combined endpoint visitor preserves independent material
and fragment runs and an explicitly separate simultaneous run. Regression
requires independent matches with no simultaneous match. Branch-local
state restoration, same-path semantics, bounded event distances, true
piece identity, terminal combination and native combined planner are
remaining work, pending contract. No manoeuvre language.

## Qualification

Pinned contributor tests include independent coordinate-level pawn
geometry. Additional checked GigaChess replay fixture compares complete
first/all occurrence vectors for many count/flag/window/colour combinations,
FEN starts, underpromotion and EP, and asserts every actual hit survives
both full and early proofs. Combined experiment distinguishes independent
and simultaneous results and tests capture deltas/cancellation. Tests
not yet executed; formatting and Python syntax checked. Disk near 6 GiB:
hosted normal correctness plus 25k, rich 100k, 1M paired workflow,
same Personal compacted file, rotated arms, exact membership and full
occurrence digest comparisons, fresh pinned corrected CBVault CLI
membership/timing. Existing builder records physical table sizes/import
time; process RSS from time -v. New summary storage/maintenance zero by
construction; measure any optional new structures before adoption.
The CBVault CLI only supplies membership IDs, not occurrence identities;
native checked fixture is independent replay control for occurrence
numbering. 3.41M, explicit material transition summaries, richer pawn
possibility summaries, selective postings, native combined replay/ending,
full branch-local temporal execution, and acceptance of shared nominal
query types remain outstanding. Do not promote this branch before gates.
