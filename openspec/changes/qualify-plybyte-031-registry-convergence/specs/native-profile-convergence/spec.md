## ADDED Requirements
### Requirement: Extended profile shared observation sketch
The system SHALL preserve the existing production Extended profile's selection threshold, cap, encoding, exact verification, and transaction atomicity when reuse of an equivalent observation sketch is admitted.

#### Scenario: Shared sketch construction
- **WHEN** an eligible Extended profile is constructed over an unchanged immutable record view
- **THEN** the sketch SHALL observe identical all-variation position occurrences and its second pass SHALL retain exact verification
- **AND** selected keys, seal, logical content, public query and edit semantics SHALL match the unfused path.

#### Scenario: Smaller corpus or cancellation
- **WHEN** the existing policy does not admit sketch reuse or construction is cancelled
- **THEN** the existing exact small-corpus path or atomic cancellation SHALL remain authoritative.

### Requirement: Single published chess identity and native PGN authority
The system SHALL adopt only verified published ecosystem dependencies with a single nominal GigaChess identity, preserving all supported features and using PgnVault for PGN grammar and emission.

#### Scenario: A prerequisite release is pending
- **WHEN** a dependency constrains the prior exact GigaChess or PgnVault version
- **THEN** publication and registry migration SHALL remain blocked rather than introducing a patch, duplicate identity, Git pin or silently disabled feature.
