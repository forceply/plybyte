# Shared annotation and move-event development checkpoint

Development only, not a new dependency authorization. The accepted isolated
application remains PlyByte a3cc8ac / common a822640; P7 receipt ea7439be.
See the acceptance ledger at d029fda on experiment/p0-consolidated-convergence.
The existing application CBVault bridge remains 0.4.0. No production migration.

## Contract and native adapters

- Shared contract 7a17b0c2ed5bfcd860c067a5c512c775532321ec:
  `native_query::annotation` and `native_query::events`.
- PlyByte adapter 8e03a47e1beda14170d3d5dc49bbffcf13d412d0.
- CBVault adapter 84fa1103a61888af556b607dea2b2db86d89801a;
  implementation pin accf5b0, followed by a fixture-only borrow correction.
- `RecordAtom::Annotation(Predicate)` belongs to the existing record
  Boolean expression; it is not a separate query model or board atom.
  Annotation scope and record eligibility are distinct.
- Borrowed visitor: CBVault session `visit_annotations` and PlyByte snapshot
  `visit_shared_annotations`. Demand selects text and/or symbol payloads;
  transient callback borrows cannot escape native source lifetime.
- PlyByte borrows the current annotation column, validates attachment paths
  against variation topology with bounded descriptors; no physical schema
  change. CBVault resolves classic wide pointers and 2CBH frames, preserving
  native stored move indices and original type codes.
- Text predicates: folded prefix/contains/exact and explicit Unicode word
  boundary mode. Individual comments are independent; never concatenate
  comments, metadata or adjacent records. This is a documented definition,
  not a claim about proprietary whole-word behavior.
- Scope capabilities: PlyByte Any/Initial/MainlineMove/VariationMove;
  CBVault Any/Record, with unresolved stored move indices for move evidence.
  Do not map unresolved CBVault stored indices to guessed branch paths.
- PlyByte currently exposes stored text and symbols only. CBVault exposes
  known native kinds, but the existence of a kind is not an interpretation
  of its content or medal bits. Unknown kinds remain opaque. Complete
  absence, unresolved facts, cancellation and malformed records differ.
- **Coverage boundary:** PlyByte imported annotations are a logical PGN
  projection, not proof of the full native source's annotation inventory.
  Search of stored logical comments/NAGs is not original-source search.
  In particular, a negative logical predicate does not assert original
  ChessBase absence. Embedded directives must not masquerade as qualified
  structured kinds or original comment text. Resolve provenance, coverage,
  and normalization before promising cross-format equivalence.

## Future pages

Move-event and sequence-witness shapes are extension contracts only; no
Attacks, Manoeuvres, Tactical, Strategy or Repertoire execution is enabled.
Keep GigaChess-derived geometry and SEE in GigaChess, domain definitions in
the shared query foundation, and native replay/pruning in each backend.
Sequence witness validation rejects repeated moves, sibling mixing and
replaced parent moves; actual matching and independent oracles are open.
Medals require logical identities and format-specific verified decoding.
Repertoire requires separately authorized source and snapshot identity.
Explicit variant identity, including castling-free Chess960, remains open.

## Qualification and coordination

Shared contracts passed local 41/41, strict Clippy and cross-platform
workflow 47655153992 (3/3). The earlier CBVault adapter passed 47653972957;
the updated fixture build in 47655438072 failed on a moved PathBuf, fixed
by 84fa110. Updated CBVault 47656024172 and PlyByte 47655934349 have not
completed at the checkpoint. Do not infer acceptance from prior revision
receipts.

Outstanding: completed exact-revision native CI; paired synthetic and
public-corpus membership/count/evidence and performance; coverage and
provenance semantics aligned with P3; capability catalogue for P7; stable
canonical annotation attachment mapping for CBVault; independent regression
checks of filtered ranked-only explorer workloads versus df341fb. Keep
ordinary metadata/Material paths and the already accepted dependency intact.
Do not authorize contributor or application dependency changes merely
because the common types compile. No new release tag or registry publish.
