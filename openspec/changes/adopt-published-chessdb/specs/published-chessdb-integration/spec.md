## ADDED Requirements

### Requirement: Registry common identity
PlyByte SHALL use the published common library and GigaChess, preserving
logical query semantics and nominal type interoperability.

#### Scenario: Compatible native readers
- **WHEN** both readers resolve the same ChessDB query types
- **THEN** shared predicates and exact result evidence SHALL retain their qualified semantics

#### Scenario: Publication
- **WHEN** PlyByte is staged for registry publication
- **THEN** runtime dependencies SHALL resolve exclusively through registry versions
- **AND** the owner SHALL authorize the release explicitly
