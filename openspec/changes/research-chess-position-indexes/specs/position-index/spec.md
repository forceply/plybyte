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
