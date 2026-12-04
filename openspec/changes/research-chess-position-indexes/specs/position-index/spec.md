## ADDED Requirements

### Requirement: Exact indexed semantics
The experimental index SHALL match the independent replay oracle on verified exact and partial queries, distinct game counts, ordered occurrences, terminal moves, filters, sorting and pagination.

#### Scenario: Repeated position
- **WHEN** a position occurs multiple times in a game or in alternatives
- **THEN** all occurrences or first occurrence per game are returned as requested, and total game count remains distinct.

#### Scenario: Snapshot mismatch
- **WHEN** a source generation differs from the index generation
- **THEN** the index rejects it rather than silently presenting stale data.

### Requirement: Paired evidence
Candidate representations SHALL preserve raw latency and build measurements and disclose estimated versus measured storage and memory. Production selection requires realistic shared workloads, exact conformance, persistence and update qualification.

#### Scenario: Common-position aggregation
- **WHEN** exact opening aggregates are precomputed for the bound snapshot and matching query semantics
- **THEN** they may be returned without replay; unsupported filters must take a correct fallback.

### Requirement: Canonical advanced fragment research
The experimental matcher SHALL obey CBVault ADR-009: coherent Look for/Or/Exclude orientations, colour jokers, strict inclusive First/Last, FEN or relative numbering, and branch-local persistence over the union of enabled mirrors. It SHALL not mimic ChessBase's expanded-window defects.

#### Scenario: Variation endpoint
- **WHEN** a streak continues across a variation branch
- **THEN** the alternative inherits the pre-move state without counting its root twice
- **AND** occurrence endpoints preserve absolute ply, path and next move.

#### Scenario: Conservative candidate rejection
- **WHEN** an optional reachability summary or inverted bitmap rejects a record
- **THEN** no exact canonical match is possible
- **AND** every accepted candidate still undergoes exact replay.

#### Scenario: Explicit record capability
- **WHEN** a metadata predicate or record scope is unsupported by an adapter
- **THEN** the request fails explicitly rather than inventing metadata or treating a non-playable record as a game.

Production contract and atomic integration are coordinated through P0's integrate-cbvault-040-position-parity change; see docs/p3-cbvault-040-query-alignment.md.
