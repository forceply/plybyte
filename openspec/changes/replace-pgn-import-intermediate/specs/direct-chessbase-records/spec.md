## ADDED Requirements

### Requirement: Direct logical native import
A playable ChessBase record SHALL be constructed from native facts without intermediate PGN.

#### Scenario: Nested annotation
- **WHEN** a native annotation has a resolved alternative path
- **THEN** the logical record SHALL attach it to the same native move

#### Scenario: Unsupported payload
- **WHEN** the logical schema cannot represent a native item
- **THEN** the coverage receipt SHALL count that omission

#### Scenario: Cancelled import
- **WHEN** an import stops after committing a prefix
- **THEN** its failure receipt SHALL account only for the committed prefix
