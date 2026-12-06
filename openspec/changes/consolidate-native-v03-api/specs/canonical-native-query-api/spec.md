## ADDED Requirements

### Requirement: Common native identity
PlyByte SHALL use the canonical common source-local identity and snapshot
contract while preserving stored record encodings.

#### Scenario: Existing native record facts
- **WHEN** a stored record kind is decoded using the canonical type
- **THEN** its encoded ordinal SHALL retain the same logical meaning

### Requirement: Scoped native query session
The native read session SHALL implement the shared query session contract
and SHALL distinguish page and single-record evidence capabilities.

#### Scenario: Cancellation during replay
- **WHEN** either caller cancellation or resource-policy cancellation occurs
- **THEN** native scan, annotation and replay SHALL observe cancellation
- **AND** no successful partial result SHALL be returned as complete

#### Scenario: Missing metadata
- **WHEN** a rating is unknown or an ECO subcode is not preserved
- **THEN** a needed predicate SHALL retain the common unknown semantics

### Requirement: No duplicate public search language
The final public facade SHALL expose the canonical typed query model
instead of obsolete native dialog query adapters or compatibility wrappers.

#### Scenario: Final coordinated release
- **WHEN** the release is qualified
- **THEN** all active common native dependencies SHALL resolve one ChessDB
  and GigaChess identity
- **AND** obsolete query entry points SHALL NOT be exposed for compatibility
