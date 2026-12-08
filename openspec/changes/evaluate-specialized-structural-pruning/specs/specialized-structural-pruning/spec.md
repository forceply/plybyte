## ADDED Requirements

### Requirement: Conservative pruning
Experimental pruning SHALL preserve complete membership and witness semantics.

#### Scenario: Incomplete coverage
- **WHEN** scope exceeds summary coverage
- **THEN** use an exact fallback without excluding valid matches.

### Requirement: Paired performance qualification
A candidate SHALL demonstrate end-to-end benefit without correctness or performance regression.

#### Scenario: Regression found
- **WHEN** matched workloads show slower execution or false negatives
- **THEN** reject adoption and retain the qualified planner.
