## ADDED Requirements

### Requirement: Explicit native provenance
Qualification SHALL identify exact native C source, release, compile options, runtime version, data and lock formats.

#### Scenario: Binding and release differ
- **WHEN** the bundled binding reports a different native source or format
- **THEN** the experiment reports it separately and verifies interoperability rather than assuming equivalence.

### Requirement: Binary interchange qualification
A candidate SHALL prove physical file interchange for target platforms or document a measured portable fallback.

#### Scenario: Producer and consumer use different platforms
- **WHEN** a closed fixture is copied without its transient lock file
- **THEN** the consumer verifies complete logical records and exact postings, attempts a transactional edit, and returns the modified file for producer verification, or records a bounded failure.

### Requirement: Durable chess specialization
Chess layout optimizations SHALL preserve complete logical records and native transactional consistency.

#### Scenario: Header and annotation edit
- **WHEN** a game is updated with unchanged mainline moves
- **THEN** the unchanged move representation and exact position memberships remain identical and the complete committed game is recoverable.

### Requirement: Evidence-gated selection
No production generation, format or binding SHALL be selected until required semantics, durability, portability, performance and maintenance gates pass.

#### Scenario: Experimental configuration fails
- **WHEN** any required correctness or portability test fails or is missing
- **THEN** evidence remains visible and the affected gate is not marked complete.
