# Coordinated native annotation and chess-event candidate

Experimental source pins. Not a release tag, production migration, or
registry publication. The original qualified a3cc8ac / a822640 / 9a11eed
foundation and P7 isolated acceptance ea7439be remain intact.

## Exact candidate

| Component | Revision |
|---|---|
| PlyByte native | `07503cd44cb1e180d9be60b4be2f623a12f6568d` |
| Shared native contracts | `0d36b3067bfe9f429ba80cf29b4bb76607020c51` |
| CBVault native and importer bridge | `53cf6a942b778adf5f63550f8d44f273883e3869` |
| GigaChess consumer source | `b1859ee7d03b0cc9b3e422fac6e1b2c2aa929ff4` |
| Independently qualified GigaChess implementation | `0a4f6a461cea802c2d94444778c90dada3414506` |
| Independent optimized legacy Material comparator | `252ea14d50392a7daf08a700238a60d17b584730` |

Use branch experiment/p0-annotation-convergence in both database repos
as the coordination lineage, not a moving branch HEAD dependency. P3's
ef3c5a2 and CBVault d5ec071 are ancestors, preserving source attribution and
qualification history. All active workspaces/consumers lock one
chessdb-core-poc and one GigaChess Git identity. The separately pinned
legacy Material comparator deliberately retains its independent registry
GigaChess 0.3.1 source; do not pass Boards across that comparator boundary.

Windows Cargo failed to check out archived 225-character relative benchmark
paths from the full GigaChess tree. b1859ee is a consumer-only child of
0a4f6a4; only benchmarks/competitive/results is omitted from that tree.
Original benchmark evidence, branches and commits are retained. Source,
tests, fixtures, build scripts, manifests, licenses and documentation are
byte-identical; longest remaining relative path 121 characters. This
consumer ref is not the unpublished 0.4.0 staging package. Do not merge its
archive exclusions into the maintainer branch as a cleanup.

## Native query and coverage

The shared `RecordAtom::Annotation(Predicate)` composes with metadata,
Material, exact positions and other existing typed Boolean expressions.
Record eligibility (Games, Analysis, etc.) is separate from attachment
scope. The existing ReplayPlan owns Boolean truth and witness semantics.
No independent annotation query grammar.

Call the selected reader's actual capability object before presenting UI:

- CBVault `session.capabilities()`.
- PlyByte `snapshot.shared_metadata_capabilities()`.
- The shared `Capabilities::annotation(&predicate)` checks the precise
  criterion/scope; `annotation_inventory()` states the searched inventory.
- `supports_annotation_inventory(&predicate, inventory)` checks both.
- `Query::with_annotation_inventory(inventory)` requires that exact
  inventory at compilation before accessing records, including empty
  databases. Wrong inventory returns Unsupported. Unspecified or a
  requirement without an annotation predicate is invalid. Omitting the
  requirement searches the selected reader's advertised inventory.
- Portable query cursor bindings include an explicit inventory requirement.
  A cursor for an explicitly required inventory cannot be reused with an
  implicit or different inventory. Previous implicit bindings are unchanged.

| Reader | Inventory | Supported scopes | Supported criteria |
|---|---|---|---|
| CBVault | NativeSource | Any, Record, MainlineMove, VariationMove | Any, text exact/prefix/contains/whole word, symbol, verified native kind presence |
| PlyByte | StoredLogical | Any, Initial, MainlineMove, VariationMove | Any, stored text exact/prefix/contains/whole word, stored symbol, text/symbol kind presence |

CBVault supports recognized kind presence for text, symbols, colored squares
and arrows, training, multimedia, pawn structures, piece paths, critical
positions, medals, clock and evaluation. Recognition is not semantic
interpretation of a payload or a medal identity. Unknown native kinds stay
opaque; the distinct native initial-position marker is unqualified, so
Initial is unsupported. Do not alias record or before-first-move to Initial.
PlyByte does not support Record scope or original native structured-kind
search. Its stored annotations can contain text produced by PGN export,
including embedded directives; these are stored text, not a reconstructed
native inventory.

Missing/zero annotation reference in a complete valid inventory is a
definite absence; unknown kind or unresolved branch fact may be Unknown.
Malformed referenced data is an error when needed, not absence. Negation
uses the shared three-valued evaluator; a negative predicate cannot turn
Unknown into Yes. Exact totals count definite matches. Cancellation and
resource limits propagate. No negative stored result asserts that the
original ChessBase source lacked an annotation.

Example, using the nominal common re-export in either reader:

```rust
use plybyte::native_query as q;
use q::annotation::{Criterion, Inventory, Predicate, Scope};
let predicate = Predicate {
    scope: Scope::MainlineMove,
    criterion: Criterion::WholeWord("sacrifice".into()),
};
let query = q::Query::new(q::Expr::atom(q::RecordAtom::Annotation(predicate)))
    .with_annotation_inventory(Inventory::StoredLogical);
let request = q::PageRequest::new(50)?.with_total();
let page = snapshot.shared_query_page(&query, &request)?;
```

For CBVault import the same nominal type through
`cbvault::query::native_expression::contracts`, use NativeSource and call
`session.page(&query, &request, cancel)`. Do not translate the existing
query into a second application-side matcher. For richer logic combine
with existing metadata/Exists clauses. Board occurrence projection still
returns attributed positive board witnesses, not annotation evidence.

## Borrowed annotation evidence and navigation

PlyByte `snapshot.visit_shared_annotations(id, Demand::ALL, visitor)`;
CBVault `session.visit_resolved_annotations(id, Demand::ALL, &mut scratch,
visitor, cancel)`. CBVault `visit_annotations` is the raw borrowed
unresolved-index view, not a canonical path claim. Payload demand permits
kind/presence readers to avoid expanding text and symbol contents. Callbacks
borrow transient native buffers; copy selected UI facts only. Native
provenance retains format/code/source offset where available. PlyByte's
logical projection does not invent native provenance. Evidence paths are
alternating variation anchor/ordinal pairs; record-relative ply counts
the record's actual moves (including nulls), not FEN fullmove numbers.
Before/after placement identifies annotation attachment, not an additional
board match. Unresolved native indices must remain unresolved and cannot
be used to navigate to a guessed sibling. Raw visitors are not eligibility
queries; select records through typed query first.

P3's native fanout and pre-replay decision hooks share a borrowed scan for
bounded compiled leaves; conservative rejection never approximates results.
Metadata screening for filtered ranked pages uses existing numeric indexes
and exact verification. No new index, schema or compulsory on-disk storage.

## Variant, move events and future contributor work

Use the qualified GigaChess explicit `Variant` and
`fen::parse_fen_with_variant`, not inference from a castling-free FEN.
CBVault's native setup uses the stored variant and carries
`GameRef::start_chess960` through both sequential and parallel conversion.
PlyByte passes that flag to its Board96 construction. Existing Board96
variant byte and moves2 remain unchanged; old native databases are not
migrated. If historical imported data lost variant identity, authoritative
source reimport may be needed; no silent inference/repair from FEN or a
Polyglot hash. Exact-position comparison includes variant and legal EP.

Use `gigachess::move_event::MoveEvent::from_validated` only on an already
validated move stream, or `legal` for checked input. It supplies actual
capture square and piece, promotion, actual castle endpoints and nulls.
The experimental P3 sequence helper now consumes it rather than deriving
effects independently from occupancy differences. Shared sequence witness
validation and bounded ordered/unordered kernels are ready for further
development, not executable Manoeuvres, Tactical or Strategy predicates.

Geometry attacks differ from legal moves; SEE is target-local exchange
analysis, not a proof of tactical correctness. Apply cheap metadata,
summary, occupancy and geometry filters before threshold SEE; exact SEE
only when needed. GigaChess contains no proprietary database classifiers.
The contributor can implement new native criteria with explicit semantics
and independent ID/occurrence oracles. Individual medal identities,
proprietary search-box classification, executable manoeuvres, strategy and
repertoire are not enabled by these contracts. Do not duplicate decoding,
query semantics or GigaChess computation. See CBVault native annotation
foundation doc and GigaChess native geometry/SEE doc at the qualified pins.

## Acceptance protocol

Original milestone and application baseline remain accepted. Candidate
adoption requires the new exact public platform, paired Material/metadata,
annotation corpus and generated cross-backend, explorer, Reference page
and selected million-game gates. Existing source hashes and durability
guarantees must remain unchanged. Evidence-only commits do not change the
source pins. Do not re-run accepted independent licensed PR16 or P3 3.41M
solely because of an additive annotation contract. P7's frozen application
comparison (either-player rows/rows-counted/next) is separate from the
public synthetic regression fix. Compare same immutable source, same
authenticated output semantics, sort, page size, cursor, worker configuration
and exact count mode. Do not claim end-to-end parity from native benchmarks.

Before another BlindBase adoption, use one exact candidate pin in an isolated
worktree; if importing the new CBVault session, align all direct CBVault
and GigaChess dependencies with these Git identities (not the previous
registry 0.4.0 instance). Preserve P7 accepted ea7439be and fallback 4902e4cd.
No private hosted CI. Physical VoiceOver/JAWS requires the designated test
environment; no routine development on owner's Mac. Consolidated application
release certification and explicit owner approval remain separate.


## Qualification receipts and remaining gates

The first combined source and then 1aacbae passed the public annotation,
Material, indexed explorer, ranked explorer and metadata-pair suites.
1aacbae passed all eight platform/feature jobs and all four reference
pagination jobs. The experimental official-LMDB convergence harness exposed
a missing numeric-range helper in its separate metadata adapter; this was a
compile-time failure, not a mismatched database result. 07503cd extracts the
byte-identical helper into one shared source file and includes it in both
native and transactional experimental adapters. The corrected convergence run passed 5/5 and corrected platform run
passed 8/8. Earlier results are retained with their
actual source hashes, not relabeled as tests of 07503cd.

| Gate | Run |
|---|---|
| Shared contracts (3 platforms) | [47675178869](https://github.com/forceply/plybyte/actions/runs/47675178869) |
| CBVault correctness (6 jobs) | [47675215628](https://github.com/itshak/cbvault/actions/runs/47675215628) |
| CBVault annotation (2 tiers) | [47675215656](https://github.com/itshak/cbvault/actions/runs/47675215656) |
| Original integrated correctness (8 jobs) | [47675445990](https://github.com/forceply/plybyte/actions/runs/47675445990) |
| Native annotation (2 tiers) | [47675448632](https://github.com/forceply/plybyte/actions/runs/47675448632) |
| Metadata paired (2 tiers; generated cross-backend fixture) | [47675445374](https://github.com/forceply/plybyte/actions/runs/47675445374) |
| Ranked explorer (3 fixtures) | [47675451900](https://github.com/forceply/plybyte/actions/runs/47675451900) |
| Indexed explorer (2 tiers) | [47675454846](https://github.com/forceply/plybyte/actions/runs/47675454846) |
| Equivalent Material (2 tiers) | [47675458060](https://github.com/forceply/plybyte/actions/runs/47675458060) |
| Reference page (4 jobs) | [47675467657](https://github.com/forceply/plybyte/actions/runs/47675467657) |
| Tantivy | [47675356098](https://github.com/forceply/plybyte/actions/runs/47675356098) |
| Million-game selected | [47675461634](https://github.com/forceply/plybyte/actions/runs/47675461634) |
| Corrected platform | [47676369043](https://github.com/forceply/plybyte/actions/runs/47676369043) |
| Corrected convergence | [47676384825](https://github.com/forceply/plybyte/actions/runs/47676384825) |

Equivalent Material at 1aacbae: all twelve workload/tier median ratios
were 0.801–0.983 (shared versus legacy, identical membership), i.e.
1.7–19.9% less time. On the public 100k Reference ranked fixture the
either-player rows median improved from 9.579 ms at a3cc8ac to 6.761 ms;
both-player rows improved from 9.207 to 3.924 ms. On the 100k Personal
fixture either-player rows improved from 27.803 to 16.850 ms; both-player
rows improved from 22.193 to 2.723 ms. Exact output identity was checked.
The 25k unfiltered e4 rows median fluctuated from 3.261 ms at a3cc8ac
and 3.526 ms control to 4.647 ms optimized; retain this result, not a
claim of uniform acceleration. A repeat ranked run on 07503cd is [47676727520](https://github.com/forceply/plybyte/actions/runs/47676727520). These are public native timings, not the authenticated
BlindBase frozen-fixture benchmark. The latter remains a distinct
consumer gate.

The selected million-game run completed all eight requested query cases.
The corrected convergence harness passed one-worker and four-worker native
comparisons, independent oracle, CBVault pairing and both compatibility jobs.
CBVault annotation qualification recorded 96 rows per tier; source inventory
differences are retained (e.g. 662 additional modern any-annotation matches
on smoke), not normalized to artificial cross-format parity.

Repeat ranked result at 07503cd: completed success.
- paired (25000, reference): completed success.
- paired (100000, personal): completed success.
- paired (100000, reference): completed success.
On the 25k repeat, e4 unfiltered rows were 2.749/2.801/2.966 ms
(accepted/control/optimized), and on 100k Reference either-player rows
were 11.986/11.973/7.079 ms, both-player 11.303/11.513/3.517 ms.
The original large smoke timing spike did not repeat; modest overhead
remains. No production or private application dependency advancement.
