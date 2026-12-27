## ADDED Requirements

### Requirement: Clean-slate .pbyte format identity and qualified profiles
PlyByte SHALL expose one unambiguous 0.3.0 `.pbyte` database format (`PBYTE030`, `FORMAT_REVISION = 1`, `INDEX_VERSION = 1`) and three canonical public profiles (`Compact`, `Balanced` default, and `Extended`) over one logical transactional record and query contract, with no backward compatibility to unpublished experimental formats or legacy profile names.

#### Scenario: Indexed and compact access
- **WHEN** identical logical records are stored in `Compact`, `Balanced`, and `Extended` `.pbyte` databases
- **THEN** queries, counts, opening statistics, occurrence witnesses, and canonical JSONL export SHALL match exactly
- **AND** any uncovered position or invalidated accelerator seal SHALL use exact fallback or return a typed failure.

#### Scenario: Format admission and clean-slate rejection
- **WHEN** a caller supplies a non-`.pbyte` filename, a corrupted file, an unpublished experimental `P0LAB05`–`P0LAB09` file, a missing format descriptor, or an unknown/future format revision, profile code, flags, or index version
- **THEN** PlyByte SHALL fail explicitly with a typed error (`Error::Invalid` or `Error::Unsupported`)
- **AND** SHALL NOT silently upgrade, coerce, or fall back to a legacy schema decoder.

#### Scenario: Mutation, profile transition, and lock-free compacted distribution
- **WHEN** a transaction mutates records or a profile change/rebuild/copy is executed, interrupted, or cancelled
- **THEN** snapshot consistency, logical identity, durable recovery, and index completeness SHALL be preserved
- **AND** a compacted `.pbyte` copy SHALL reopen cleanly without copying a live lock file.

#### Scenario: Extended occurrence acceleration
- **WHEN** the user selects `StorageProfile::Extended` (`ProfileOptions::EXTENDED`)
- **THEN** the compact-span complete-occurrence accelerator (`density32`, `span 16,384`) SHALL be transactionally maintained and independently verifiable
- **AND** uncovered positions SHALL retain exact fallback without a full singleton occurrence index
- **AND** legacy `Full` SHALL remain an isolated non-default `research` comparison control rather than a public profile.

### Requirement: Independent registry ecosystem integration
The native engine SHALL use a single published `ChessDB 0.5.0` and `GigaChess 0.6.0` identity, with optional direct `CBVault 0.9.1` native interchange and zero Git or patch runtime overrides.

#### Scenario: Release-qualified import and export
- **WHEN** a supported CBH, 2CBH, PGN, or canonical logical JSONL stream is exchanged
- **THEN** supported metadata, annotations, variation trees, ordering, and errors SHALL preserve the declared contract
- **AND** losses or unsupported capabilities SHALL be surfaced explicitly.

### Requirement: Evidence-bound native release
PlyByte SHALL qualify the exact clean-slate release candidate revision for correctness, durability, capacity, performance, and registry package integrity before publication.

#### Scenario: Public release candidate
- **WHEN** the release qualification runs on the exact candidate revision
- **THEN** six-platform correctness, six-platform registry-only release rehearsal, external unpacked consumers, exact archive hashes, 100K/1M durability, and targeted paired 1M profile benchmarks SHALL pass
- **AND** all performance claims SHALL identify workload, baseline, profile, source, and measured limitations
- **AND** no merge, tag, release-gate activation, live site update, or package publication SHALL occur without separate owner authorization.
