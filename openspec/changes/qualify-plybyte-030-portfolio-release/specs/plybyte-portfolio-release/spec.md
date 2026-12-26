## ADDED Requirements

### Requirement: Qualified profile interoperability
PlyByte SHALL expose only physically and operationally differentiated, qualified storage profiles over one logical transactional record and query contract.

#### Scenario: Indexed and compact access
- **WHEN** identical logical records are imported into Compact, Adaptive and an admitted Extended Adaptive profile
- **THEN** queries, counts, occurrence evidence and canonical export SHALL match exactly
- **AND** an uncovered or invalidated index SHALL use exact fallback or return a typed failure.

#### Scenario: Mutation and profile transition
- **WHEN** a transaction mutates records or a supported profile conversion is interrupted or resumed
- **THEN** snapshot consistency, logical identity, durable recovery and safe index completeness SHALL be preserved
- **AND** unsupported physical versions SHALL be rejected rather than silently reinterpreted.

#### Scenario: Extended Adaptive acceleration
- **WHEN** the user explicitly selects Extended Adaptive
- **THEN** the optional compact occurrence coverage SHALL be transactionally valid and independently verifiable
- **AND** uncovered positions SHALL retain exact fallback without a full singleton occurrence index
- **AND** legacy Full SHALL remain a measured comparison control rather than an advertised release profile.

### Requirement: Independent registry ecosystem integration
The native engine SHALL use a single published ChessDB and GigaChess identity, with optional direct CBVault native interchange and independently qualified shared PGN processing.

#### Scenario: Release-qualified import and export
- **WHEN** a supported CBH, 2CBH, PGN or canonical logical stream is exchanged
- **THEN** supported metadata, annotations, variation trees, ordering and errors SHALL preserve the declared contract
- **AND** losses or unsupported capabilities SHALL be surfaced explicitly.

### Requirement: Evidence-bound native release
PlyByte SHALL qualify the exact release revision for correctness, durability, capacity, performance and registry package integrity before publication.

#### Scenario: Public release candidate
- **WHEN** the release qualification runs
- **THEN** six-platform builds, external consumers, exact archive hashes and current registry-only dependencies SHALL pass
- **AND** all performance claims SHALL identify workload, baseline, profile, source and measured limitations
- **AND** no merge, tag or package publication SHALL occur without separate owner authorization.
