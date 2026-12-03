## ADDED Requirements

### Requirement: Shared semantic contract
Writable and immutable backends SHALL implement the same logical read semantics.

#### Scenario: Same snapshot content
- **WHEN** equivalent records are queried with the same filters and occurrence policy
- **THEN** game identities, matching plies, moves, annotations, ordering and exact statistics agree.

### Requirement: Atomic snapshot publication
Writable commits and sealed publication SHALL expose a complete consistent generation or fail without partial publication.

#### Scenario: Interrupted publication
- **WHEN** publication fails
- **THEN** the previous generation remains readable and exact queries remain consistent.
