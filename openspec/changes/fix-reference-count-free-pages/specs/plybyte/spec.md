## ADDED Requirements

### Requirement: Index-independent ordered pagination
ID-ordered metadata and partial-position pages SHALL use the same result and cursor semantics regardless of exact-position index coverage. Without an exact count, the engine SHALL stop decoding matching rows once the requested page and the lookahead match have been established. For an unrestricted count-free ordered scan, the primary-key cursor SHALL also stop after the lookahead match, without a full primary-ID vector. Metadata candidate generation may still enumerate its own index results.

#### Scenario: Reference metadata first page
- WHEN a Reference snapshot receives an unfiltered ID-ordered request for 20 rows without an exact count
- THEN the engine returns the same rows and continuation as the counted request
- AND it decodes at most 21 headers for that request
- AND it does not materialize or sort the entire matching row vector.

#### Scenario: Previously issued metadata cursor
- WHEN a valid prior Reference metadata offset cursor for the same query and snapshot is supplied
- THEN the next page has the same stable order and exact total semantics.
