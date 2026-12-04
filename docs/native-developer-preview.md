# Native developer preview (experimental)

PlyByte uses one official LMDB 1.0.3 engine. The preview source is intended
for a pinned Git checkout, not a crates.io release. Build with Rust, a C
compiler and libclang. See vendor/PROVENANCE.md. Use only trusted files
while file-hardening qualification is ongoing.

```sh
cargo install --locked --path crates/plybyte-cli
plybyte contract
plybyte create games.pb personal
plybyte import games.pb collection.pgn
plybyte get games.pb 1
plybyte fragment games.pb Pd4 1 40 25
plybyte opening games.pb
plybyte indexes games.pb reference
plybyte verify games.pb
plybyte export games.pb collection.jsonl
plybyte compact games.pb games-compacted.pb
```

With the default CLI features, import also supports .cbh and .2cbh.
Keep each database file and its LMDB lock sidecar in a writable directory;
never replace a file in use. Compact copies use a new path and should be
verified before publication. Canonical JSONL is the complete logical record
exchange; import assigns new database-local game IDs. PGN export is strict
and rejects native-only metadata or annotations that it cannot represent.

Metadata search via a query file:

```json
{"filter":{"Text":{"field":"EitherPlayer","mode":"Prefix","value":"Carlsen"}},"position":null,"sort":"Id"}
```

```sh
plybyte search games.pb query.json 25
plybyte get games.pb 1 > edit.json
# edit the complete typed record in edit.json, then:
plybyte replace games.pb edit.json
plybyte delete games.pb 2
plybyte reclaim-names games.pb
```

## Rust / experimental application integration

Use the public library with native default features; enable cbvault for
ChessBase import. Applications may keep the handle open and execute short
scoped reads; do not hold snapshots across UI events.

```rust
use plybyte::*;
use std::{path::Path, io::BufReader, fs::File};
fn example() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let cancel = Cancel::default();
    let db = NativeDatabase::create(
        Path::new("games.pb"), IndexOptions::PERSONAL, NativeOptions::default()
    )?;
    db.import_pgn(BufReader::new(File::open("collection.pgn")?), 128, &cancel)?;
    let q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    };
    let first = db.read(&cancel, |s| s.page(&q, &PageRequest {
        limit: 25, after: None, exact_total: true,
    }))?;
    let statistics = db.read(&cancel, |s| s.aggregate(&q))?;
    println!("{:?} {:?}", first.exact_total, statistics);
    db.set_indexes(db.snapshot_id()?, IndexOptions::REFERENCE, &cancel)?;
    db.close();
    Ok(())
}
```

This is a candidate for later BlindBase integration, not a migration.

## Presets and limits

- Compact: game records and dictionary only; queries replay as needed.
- Personal: metadata and advanced-search summaries.
- Reference: all three accelerators, including exact postings and their
  opening aggregate cache.
- Any combination of the three accelerators is valid. Index management
  is atomic; the build may need significant map headroom and a maintenance
  window. Compaction recovers disk space after dropping indexes.
- Batch import commits a bounded number of records at a time. An error
  returns the durable prefix; it does not roll back earlier batches.
- Advanced pages use ID order. Non-ID sorted ordinary queries may
  materialize matching rows. Large queries must fit configured resource
  limits. Cross-process sustained load and symbol coexistence are still
  acceptance gates.
- P0LAB06 is a temporary format marker; older qualification tools must
  not open optional-index files. No stable format or publication promise.

## Qualification boundary

Local official-runtime integration tests passed on the initial public API
and all eight index configurations. Hosted correctness/consumer and
corpus-scale qualification is separate and must pass for the owner to
accept the preview. The existing full-reference benchmark is not a
measurement of the new compact preset.

The experimental CBVault convergence PR #14 and PlyByte PR #5 remain
independent. CBVault PR #15 (5579978) has passed all eight reported checks,
including CI and native corpus benchmark jobs; it remains draft for owner
review. No public adoption, publication or downstream database migration.
