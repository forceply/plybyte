## ADDED Requirements

### Requirement: Backend-independent read contract
The shared contract SHALL represent logical annotated records, metadata and position queries, occurrences, stable pagination, exact totals and opening aggregates independent of native storage.

#### Scenario: Interchangeable readers
- **WHEN** CBVault and PlyByte expose equivalent logical records
- **THEN** supported common queries return equivalent ordered results and occurrence identities
- **AND** unavailable information and unsupported predicates are explicit rather than guessed.

### Requirement: Honest read consistency and writable extension
A backend SHALL expose its actual consistency guarantees and offer writable transactions only when supported.

#### Scenario: Read-only external database
- **WHEN** an application opens a ChessBase collection
- **THEN** the adapter does not promise native MVCC or durable atomic writes
- **AND** cursor continuation requires the appropriate source consistency guarantee.

#### Scenario: Durable native write
- **WHEN** a supported writer commits against the expected generation
- **THEN** all authoritative records and enabled indexes become visible atomically
- **AND** rollback or failure cannot expose partial changes.

### Requirement: Automatic search acceleration
Normal queries SHALL be independent of summary codecs, index presence and replay strategies.

#### Scenario: Optional index absent
- **WHEN** an optional accelerator is absent or not valid for the queried generation
- **THEN** an exact supported fallback is used
- **AND** diagnostics distinguish absent, invalid and utilized acceleration without changing results.

### Requirement: Independent conformance and comparable benchmarking
Common workloads SHALL verify canonical logical corpus identities and equivalent result requirements before comparing performance.

#### Scenario: Indexed versus unindexed
- **WHEN** an indexed and unindexed profile are compared
- **THEN** both match the independent semantic oracle
- **AND** authoritative storage, index overhead and actual automatic execution times are reported separately.

### Requirement: Neutral dependency and compatibility
The common logical contract SHALL depend on GigaChess but not either database implementation.

#### Scenario: Incremental adoption
- **WHEN** CBVault or PlyByte adopts the shared contract
- **THEN** existing public entry points remain compatible through adapters or re-exports where practical
- **AND** neither database depends on the other's native storage engine.


### Requirement: Native type identity without facade
Both libraries SHALL directly use and re-export common nominal query and
result types; neither SHALL require an application-facing wrapper,
implicit record conversion, duplicated query object, or dynamic dispatch.

#### Scenario: Shared borrowed predicate
- **WHEN** an application builds a supported common query
- **THEN** the native search entry points accept that same nominal type
- **AND** shared types add no query-vector cloning or game decoding solely for compatibility
- **AND** existing native hot paths and storage strategies remain independent.

#### Scenario: Native performance regression gate
- **WHEN** a mature native API is changed to re-export the shared types
- **THEN** original and changed native searches are compared on equivalent verified workloads
- **AND** ordered result and replay identities agree
- **AND** performance losses are investigated before release adoption.

### Requirement: Deliberate coordinated adoption
Experimental convergence SHALL remain isolated from normal CBVault
development and release packages until practical maturity, performance,
independent conformance, migration and explicit owner approval.

#### Scenario: Experiment passes qualification
- **WHEN** experimental tests and performance gates pass
- **THEN** the draft remains unmerged until the readiness criteria are satisfied
- **AND** neither elapsed time nor a PlyByte version number authorizes adoption.

#### Scenario: Normal native development advances
- **WHEN** an existing production branch changes
- **THEN** the experimental branch is synchronized through controlled changes
- **AND** current development compatibility and reproducibly pinned performance are recorded separately.
