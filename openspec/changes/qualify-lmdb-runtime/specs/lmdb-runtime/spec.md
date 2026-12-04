## ADDED Requirements

### Requirement: Official native source provenance
Experimental native builds SHALL use exact identified upstream source and
verified hashes. Reliability corrections SHALL remain separable and removable.

#### Scenario: Patch application
- **WHEN** a patch series is applied to a disposable source tree
- **THEN** the original source hashes and individual patch applicability are checked
- **AND** an unmodified control remains available for identical tests.

### Requirement: Native interoperability and integrity
An adoption candidate SHALL preserve supported official-release data-file,
lock-file, API and ABI compatibility, exact data, durability and snapshot
semantics. The integrity configuration SHALL be explicit.

#### Scenario: Checksummed compact copy
- **WHEN** a correctly configured checksummed source is compacted
- **THEN** the compacted image retains the checksum configuration and verifies under an equivalent official consumer.

#### Scenario: Mixed readers and writers
- **WHEN** a reader holds a snapshot and another compatible process commits an edit
- **THEN** the old reader retains its snapshot and a new reader sees the committed edit.

### Requirement: Driver safety and evidence
The specialized driver SHALL keep borrowed data within valid native transaction
lifetimes and SHALL NOT expose native pointers through its safe public API.
Adoption SHALL require workload-relevant gains or materially improved
functionality without weakened durability, compatibility or correctness.

#### Scenario: Uncommitted write
- **WHEN** a write transaction is dropped without commit
- **THEN** its changes are rolled back.
