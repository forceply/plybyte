# Coordinated native query maturity — release hold

Owner decision 2026-12-06: PlyByte 0.2.0 is an **internal practical
developer preview**, not the first public release. Preserve the accepted
implementation a289b03439ba40f7846e9a75d4dae74e2f1e2f90, practical
milestone df0364b and evidence checkpoint 2c8145b. Version-aligned
candidate 3b1e802e11190f59bcdd3f1caccb2930188011b7, branch
release/0.2.0-candidate, has the same native implementation. Finish
rehearsal 47600802880 and retain the verified packages, registry audit,
lockfiles, licensing and owner-gated process. No registry publication,
public release, final public tag or default-branch promotion is required
now. Keep PLYBYTE_PUBLICATION_ENABLED disabled. Do not request bootstrap
tokens until publication is separately approved. Retain official LMDB
1.0.3, Heed3 and 4 KiB pages. Do not reopen storage research.

P7 remains independent: accepted practical dependency a289b03 and
docs/blindbase-practical-native-handoff.md, no automatic dependency
change or production migration. Report concrete missing API requirements
through PlyByte issue #7. Frequency-selected opening acceleration remains
a qualified, unadopted experiment.

## Review input, not accepted semantics

CBVault PR #16 at f4a804895a71fc91644a2733f7c9a1e6c17e7ee9 proposes
MaterialQuery in GameDataQuery, generic predicate/Tracker and one native
replay for position/material/terminal conditions. Contributor's measured
near-equivalence is valuable evidence, not an independent oracle. PR
review agent owns independent semantic qualification; P0 must not merge
or extract unqualified material code. Existing shared native experiment
137c59aaf1c69fe0e6e5593af213a2e6a724ce61 remains the starting integration
track, not a second public API. Existing P3 borrowed material/pawn
implementation at 2e88026 and evidence at 9d1a396 are reusable controls,
not a competing public schema.

### Crosswalk for review and later extraction

| Domain | Existing native controls | PR #16 review gate |
|---|---|---|
| Per-side counts | PlyByte reach::Pattern material ranges for each role; exact pawn bitboards; shared matcher material_holds | inclusive counts, minor totals, king-inclusive non-pawn totals, signed difference Black minus White, summed counts and color swap |
| Pawn structure | exact per-color pawn bitboards in PlyByte | doubled, passed, connected, isolated, backward, both polarities; distinguish absence from unsupported/unknown; bishop color/majority, file symmetry and wing coverage |
| Time | shared MoveNumbering and window/persistence; native fragment traversal | PR material mainline first=1, Last/Length; both pages use common numbering; test FEN black-to-move and null moves |
| Composition | metadata Criteria/Filter, existing native fragment and Pattern APIs | PR independent position/material record-level existence; do not silently replace with same-position conjunction |
| Results | shared borrowed OccurrenceRef, native Hit/Scope/Occurrences; source-local IDs | CBVault material currently membership; require real endpoint occurrences and explicit projection before claiming parity |
| Planning | native PlyByte summaries/borrowed moves2; CBVault native decode/MoveSink | extract pure predicates and temporal state only; native pruning must be conservative, not a shared format or replay wrapper |
| Sorting and pagination | PlyByte generation-bound cursor and optional totals; CBVault QueryPagePlan | common stable sort/tie-break, requested count/IDs/occurrences, backend capability and snapshot/consistency differences explicit |

## Concrete qualification cases requested from reviewers

1. Review the ambiguous combinations of Total, Difference and
   Ignore colours, including asymmetric pawn flags. A signed range
   outside its valid mode must have documented semantics or be rejected,
   never silently reinterpreted. Preserve exact setup from a Board.
2. Check pawnless positions, a/h-file boundaries, doubled/tripled,
   connected at different ranks, passed vs rear doubled pawns, backward
   with/without neighbor support, strict majority ties and promoted
   multiple bishops. Backward is a defined native interpretation, not
   demonstrated exact ChessBase parity. Keep Blocked, Not blocked,
   Tablebases unsupported until a defensible independent definition.
3. Separate the record-level conjunction of two existential searches
   (fragment matches at one position, material at a later position) from
   conjunction on one board. For example: 1.e4 d5 2.exd5 Qxd5, fragment
   white pawn e4 and white/black pawn counts 7/7. Independent existence
   succeeds; same-board conjunction fails. Qualify both when supported;
   no silent conflation in a unified contract.
4. Exercise empty initial records, inclusive window boundaries, FEN
   fullmove vs relative numbering, White/Black null moves, promotion and
   underpromotion, en passant, Chess960/custom starts, terminal positions,
   nested variations and record-kind eligibility. Material currently
   searches mainline only; all-variation material semantics must be
   independently specified and tested before claiming support.
5. Compare early hopeless pruning on/off against exhaustive replay for
   every count mode, swaps, promotions and custom starts. Native summaries
   may reject only if no board could match. Branch-local persistence
   cannot cross unrelated branches; restore the correct prefix state.
6. Independent reference counts AND complete membership/endpoint identities
   on public generated fixtures in classic CBH, 2CBH and PlyByte; native
   worker counts 1/4; cancellation and malformed queries, no proprietary
   corpus uploads. Private Mega DB checks remain local. Report pinned
   source revisions, per-feature semantic status, discrepancies,
   unsupported modes, performance and remaining blockers.

## One foundation, after review acceptance

Extend the existing unpublished shared foundation in its established
experimental lineage. First extract independently qualified material
counts/pawn predicates, validation and reusable bitboard primitives;
preserve contributor attribution and MIT provenance. Share temporal
window and branch-local persistence state with the already qualified
fragment implementation. Preserve existing query adapters only as
migration surfaces, not parallel long-term API designs. Keep the
distinction between same-position boolean predicates and record-level
temporal/existential composition explicit. Common record eligibility,
metadata Boolean/missing-value semantics, scope, occurrence projection,
sort/page/count request and consistency guarantees should be reconciled
in that same foundation, not a third public material query family.
Do not decide final enum/field names or freeze APIs before the review.

CBVault retains native decoding/scan/index planning; PlyByte retains
native LMDB/summary/posting/moves2 replay; GigaChess is the only chess
implementation. Shared primitives use static dispatch and borrowed
data, no wrapper database, mandatory owned game materialization or
new physical format. Support capability reporting for unavailable
semantics. Test native outputs independently and paired against original
qualified revisions; retain prior focused convergence gate. No premature
breaking CBVault merge. Potential coordinated PlyByte 0.3.0 and CBVault
0.5.0 require semantic completeness, real P7 application acceptance,
paired performance/footprint/reliability, migration guidance and
separate owner authorization. Version targets are not publication promises.

**Current blocker:** PR #16's independent semantic review has not yet
been delivered to P0. Await the pinned qualified revision and evidence
from its review agent before code extraction. P3 can prepare tests and
map current pruning to the review matrix independently; no changes to
P7's accepted dependency or either production query architecture.
