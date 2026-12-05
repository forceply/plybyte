## ADDED Requirements
### Requirement: Practical bounded native access
PlyByte SHALL expose snapshot-bound access and bounded ordered retrieval
while preserving source-local identity, snapshot consistency and cancellation.

#### Scenario: Application requests a batch of headers
- **WHEN** the caller supplies valid game IDs in an arbitrary order
- **THEN** results preserve the requested order and duplicates
- **AND** streaming retrieval has a documented bounded working window.

#### Scenario: Import commits a batch
- **WHEN** a durable insertion batch commits
- **THEN** the progress callback reports the new committed prefix and snapshot
- **AND** cancellation or failure preserves the already committed prefix.

#### Scenario: Application uses a stale page cursor
- **WHEN** a cursor belongs to another snapshot
- **THEN** the native public API reports StaleCursor, not a write conflict.
