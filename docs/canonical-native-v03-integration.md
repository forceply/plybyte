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

## Default public surface

The facade explicitly exports record/storage types rather than all core
research types. Historical query and planner-control methods on
ReadSnapshot require the non-default research feature. Ten canonical
tests are separated from the historical comparison suite; CI runs both,
and direct package rehearsal runs canonical tests before enabling
research. The installed CLI smoke uses the current canonical commands.

This is not complete removal of all internal old execution algorithms:
low-level implementation crate types and historical engines remain to
be consolidated. Existing feature aliases and obsolete low-level public
research modules are outstanding; no compatibility guarantee is implied.
The first CLI/pin CI run passed seven of eight jobs; Windows failed only
during deep GigaChess Git checkout. Shorten Windows Cargo home and
enable Git long paths for this development pin, with exact sources unchanged.

## Coordinated final-agent source alignment

The integration now uses GigaChess d7aa8387acf9ed6e838248e6b3607b377ce652af
(0.4.1), ChessDB 06b34e0605ed675696d503db1a7aa21e497fbc6e (0.2.0),
and CBVault 21f4a07f597e82c32ef9b234709c766d5dda9543 (0.5.0).
The all-feature resolved graph contains exactly one of each package.
The canonical default facade is separately exercised from research-only
oracle/benchmark controls. The independent canonical-api-consumer workspace
reuses the freely redistributable paired annotation and attachment fixture
with the actual new APIs and explicit inventory rejection. Public CI
includes this gate. No registry-only qualification is claimed yet.

## ForcePly registry release

The repository moved to https://github.com/forceply/plybyte. All shipped
upstream dependencies resolve published GigaChess 0.4.1, ChessDB 0.2.0
and CBVault 0.5.0 archives; no development Git overrides remain in the
release workspace. Registry-only correctness passed at 4edbec7. The
separately qualified PGN indicator fix d97f754 is included, and the
ForcePly source must pass fresh correctness and direct-distribution gates.
Historical receipts retain their original identities.
