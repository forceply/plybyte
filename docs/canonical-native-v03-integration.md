# Canonical native 0.3 integration checkpoint

Development only. Prior qualified native revisions remain immutable.

- P6 direct publication: 2a168361bef014905df1f9fe667d943ee2bd620f.
- ChessDB: 06b34e0605ed675696d503db1a7aa21e497fbc6e.
- GigaChess: registry 0.4.0 pending the final 0.4.1 candidate.
- Optional importer: CBVault d7b132fd6b8c759bcfa88825af9735dde7edb05b,
  still internally using ChessDB 0.1. The default native graph uses 0.2;
  the importer must be migrated before final acceptance.

The current checkpoint uses common GameId, Snapshot, RecordKind and
Eligibility directly. Common serialization matches the existing record kind
ordinals. No format rewrite. The former shared dialog API is removed and
ReadSnapshot implements ChessDB QuerySession with statically dispatched
scoped cancellation. Page and witness capabilities are separate.

The main facade still exposes older native research search types and
entry points; these are an outstanding pre-publication task, not a
compatibility promise. The old metadata-only shared page and borrowed
dialog query adapters are removed. New portable fields: rating pairs, ECO
code and subcode, stored first/last names, reported move count. Analysis
title/author and guiding texts remain unsupported until verified.

Local evidence: full all-target/all-feature compilation on installed Rust,
36 native preview tests (including 3 new canonical session/metadata tests),
44 core/conformance/index/native unit tests. Native preview includes
durability, mutation, variation, annotation, Material, opening, ranking,
cursor and cancellation checks. These are not final cross-platform or
large-corpus performance acceptance. Public correctness CI uses Rust 1.88;
the locally installed newer Clippy additionally reports an existing
manual-is-multiple-of lint in untouched PGN code.

The earlier release candidate and all package tags are untouched. Do not
publish the development Git dependencies or infer cross-backend identity
from successful importer compilation.

## Coordinated dependency and CLI checkpoint

Aligned the optional CBVault importer to fdb778f4fcb5f70c36a2b241f5f21710de17860f,
with the same ChessDB 06b34e0 and GigaChess 12217a72 as the native reader.
Resolved all-feature metadata contains exactly one of each common crate.
The previous correctness workflow failed on one redundant struct field
initializer; corrected it. CLI search, fragment and opening now construct
canonical queries rather than parsing the obsolete query DTO. Added
process-level CLI tests and a compile-time cross-backend session identity
test. Latest CI qualification remains required. Development Git pins
are temporary and cannot be published.
