## ADDED Requirements
### Requirement: Dependency-independent native format import
The public PlyByte storage facade SHALL depend on common typed contracts rather than any CBVault format-specific crate or optional feature. Native conversion SHALL operate directly on typed records without a PGN or serialized intermediate.

#### Scenario: A consumer converts CBH or 2CBH
- **WHEN** a converter consumes the authoritative native source stream through the public typed record sink
- **THEN** ordered records, full represented annotations, source provenance, eligibility, committed-prefix coverage, cancellation and atomic batch semantics SHALL remain equivalent to the prior direct import.

#### Scenario: Independent releases
- **WHEN** another format driver's registry version is not yet compatible with the current chess identity
- **THEN** the PlyByte core registry resolver SHALL remain independent and any standalone converter SHALL retain a coherent actual published dependency graph until it can be requalified.
