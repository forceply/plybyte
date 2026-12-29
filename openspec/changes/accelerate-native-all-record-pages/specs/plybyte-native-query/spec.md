## ADDED Requirements
### Requirement: Certified combined-scope counted ID pages
The native shared query implementation SHALL use its existing generation-bound all-game proof (or proven absent record facts) to admit unfiltered ID-ordered `GamesAndAnalysis` counted pages without enumerating every record, while preserving the same exact returned IDs, total and query-bound cursor as canonical evaluation.
#### Scenario: Pure game database
- **WHEN** an unfiltered ID-ordered counted page requests games and analysis on a certified all-game snapshot
- **THEN** native count and bounded ordered page traversal SHALL return the same result and cursor as canonical evaluation
#### Scenario: Uncertified or mixed database
- **WHEN** the generation proof is absent, stale, or cannot establish all records are games and record facts are present
- **THEN** the driver SHALL retain exact canonical evaluation without treating all headers as games
#### Scenario: Cursor and cancellation
- **WHEN** a counted page is resumed, cancelled, or carries an incompatible cursor
- **THEN** the existing query, snapshot, and cancellation checks SHALL retain their semantics, including on count-only requests and sparse IDs
