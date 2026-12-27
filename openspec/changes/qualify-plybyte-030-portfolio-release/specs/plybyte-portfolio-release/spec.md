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

### Requirement: Native LMDB symbol isolation and coexistence
PlyByte SHALL isolate all externally visible symbols from its bundled official LMDB 1.0.3 engine with the `pg_` prefix (`links = "pg_mdb"`) and SHALL coexist safely with independent LMDB implementations in the same native process.

#### Scenario: Dual-LMDB coexistence and symbol audit
- **WHEN** an external Rust consumer links both PlyByte (`plybyte-lmdb-sys`, LMDB `1.0.3`) and an independent LMDB `0.9.70` implementation (`lmdb-master-sys`) in either dependency order, or declares a sibling `links = "lmdb"` crate
- **THEN** Cargo resolution and native linking SHALL succeed cleanly
- **AND** PlyByte SHALL report `(1, 0, 3)` while the independent implementation reports `(0, 9, 70)`
- **AND** each engine SHALL create, write, read, close, and reopen its own database without modifying the other's file
- **AND** symbol inspection of the compiled `pg_mdb` archive and installed CLI binary SHALL find zero unprefixed LMDB exports.

### Requirement: Clean default public API surface
PlyByte SHALL expose only the canonical `.pbyte` `Compact`, `Balanced`, and `Extended` contract under default features, without leaking internal modules, legacy labs, or index-management types.

#### Scenario: External default-feature consumer and compile-fail audit
- **WHEN** an external consumer depends on `plybyte`, `plybyte-native`, and `plybyte-lmdb-sys` with default features
- **THEN** canonical `.pbyte` profile operations SHALL compile and pass
- **AND** references to `unified_api`, `runtime_guard`, `sequence_support`, `database`, `UnifiedLab`, `SummaryMode`, `IndexOptions`, `FragmentDiagnostics`, `advanced`, `research`, legacy profile/method names, and unprefixed `plybyte_lmdb_sys::mdb_version` SHALL fail to compile
- **AND** default-feature generated rustdoc SHALL contain none of those internal or legacy items.
