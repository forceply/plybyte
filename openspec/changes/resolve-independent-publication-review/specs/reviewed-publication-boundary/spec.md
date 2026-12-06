## ADDED Requirements

### Requirement: Honest public package boundary
The ordinary workspace SHALL produce the public Rust archives without
semantic manifest rewriting and SHALL qualify installed external consumers.

#### Scenario: Clean native consumer
- **WHEN** a consumer installs the final native archives without LLVM or libclang
- **THEN** the normal supported build SHALL resolve and compile without a mandatory bindgen invocation
- **AND** the declared MSRV and native link identity SHALL match actual requirements

### Requirement: One common semantic identity
Both backends SHALL expose the same qualified ChessDB query and evidence
contract and preserve the exact supported membership and witness semantics.

#### Scenario: Unsupported extension
- **WHEN** a new predicate is not supported by a reader
- **THEN** its validation SHALL reject the query before record execution

### Requirement: Independent language release
The Rust/CLI release SHALL NOT publish research language bindings.

#### Scenario: Initial Rust release
- **WHEN** the owner authorizes the qualified Rust/CLI candidate
- **THEN** no Python or npm upload SHALL be triggered
