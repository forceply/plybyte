## ADDED Requirements

### Requirement: Typed query domains
The shared model SHALL distinguish record Boolean predicates from
board Boolean predicates and temporal existence. A record conjunction
of independent existence clauses SHALL NOT imply a simultaneous board.
Negation of existence SHALL NOT imply existence of a negated board.
Future sequence and cross-database operators require explicit semantics
and capability checks; no speculative manoeuvre language.

### Requirement: Missing and unsupported information
A missing comparison SHALL produce Unknown; Boolean evaluation uses
strong Kleene logic and selects Yes only. Missing/Present test actual
absence/presence. Unsupported capabilities SHALL be rejected before
I/O even beneath short-circuiting. Needed undecodable information is
an explicit error. Invalid bounds and excessive expression depth/size
are rejected before compilation.

### Requirement: Temporal occurrence identity
Inclusive counted move windows SHALL label the initial board and move
just played according to explicit numbering. Persistence uses branch
prefix state; unrelated siblings cannot extend one another. Positive
witnesses identify an existential clause and endpoint/path plus start
ply. Negative existence has no positive witness. Backends SHALL reject
unsupported occurrence projection rather than fabricate a board.

### Requirement: Native execution and pagination
Compile once; backend-native planning and storage remain independent.
Borrow native headers, moves and variation lines within a snapshot;
do not mandate owned games. Ordered pages have deterministic ID ties,
missing sort keys last, optional exact total and a cursor bound to
snapshot and full query identity. Cancellation, unsupported, invalid,
undecodable and stale cursor are distinct. Exact totals include all
eligible matches, not just records after the cursor.

### Requirement: Release and evidence
PR16 semantics and attribution must be independently accepted before
material extraction. Reconcile into this foundation; preserve existing
role counts and exact pawn masks. Qualify native plans, complete
identities, counts, pages and opening statistics on pinned baselines.
New annotation, medal, sequence and repertoire semantics need actual
requirements, not a release-blocking speculative implementation.
