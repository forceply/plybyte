## ADDED Requirements

### Requirement: Snapshot-scoped projected record headers
A native read snapshot SHALL offer stable ID-order, cancellable visitation of record ID, record kind, mainline length, partial date, ratings and result without materializing owned records or decoding full annotation trees. It SHALL propagate visitor errors and cancellation, preserve missing facts, and permit full header retrieval by ID within the same snapshot.

### Requirement: Prepared exact mainline occurrence
A prepared exact predicate SHALL use the existing native exact position identity and return the first record-relative mainline ply and optional continuation. A terminal hit SHALL be distinct from no match. The snapshot-bound entry SHALL honor linked cancellation and SHALL not decode annotations or variations. Callers retain eligibility and ranking policy.
