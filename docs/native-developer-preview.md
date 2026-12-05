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

## Completed physical and consumer qualification (2026-12-05)

Verified complete compacted bytes (MB, decimal), not authoritative-column
estimates. Native sources share the manifest's normalized tree hash, and
native presets share complete logical-record and query hashes.

| Games | CBH | 2CBH | Compact | Personal | Reference |
|---:|---:|---:|---:|---:|---:|
| 25,000 | 9.479 | 45.735 | 10.457 | 27.939 | 104.407 |
| 100,000 annotated | 90.725 | 180.638 | 149.991 | 220.680 | 1083.130 |
| 1,000,000 | 343.830 | 976.653 | 388.518 | 1119.773 | 4633.911 |

CBH and 2CBH companion files are grouped by the registered manifest naming
convention; compare explicit listed files rather than assuming identical
native index coverage. The rich corpus is intentionally annotation-heavy.
Million-game durable fresh import seconds 93.258 / 228.223 / 2984.574
for Compact / Personal / Reference; allocated writable file bytes
388714496 / 1129431040 / 4774572032. Peak RSS includes mapped pages.
No cold-cache claim: the timing loop follows export and compaction.
The 25k staged transition Reference index construction took 7.903 s;
the large-scale staged build still needs measurement.

Actual installed Rust/CLI six-platform workflow 47352222800 passed all
six targets with staged-copy, cancellation and mixed reader/writer tests.
Correctness 47352222892 passed all eight jobs. Installed Python/npm physical
roundtrip 47346489596 passed for 7c2629f; the newer repeat 47352222966
was interrupted in the macOS ARM64 package job. The official native
repeat 47352222953 similarly lost a macOS ARM64 consumer. Do not count
interrupted jobs as successful; no failed assertion observed in these jobs.
Evidence archived under benchmarks/lmdb-qualification/evidence.

## Opening acceleration experiment

On the 25k public corpus, fullmove cutoffs 10/20/30/40 yield 303491 /
750339 / 1091620 / 1293102 distinct early keys, but the same 2806 keys
occur in at least nine games. A deliberately simple four-scope aggregate
cache occupies 7553024 compacted bytes (~302 bytes/game on this corpus).
Selection and complete replay took 1.228 and 0.809 seconds respectively;
store 11–16 ms. Initial-position value read/decode/compare takes ~5 us
with a reused read transaction. The comparable public scan is 107 ms for
first mainline occurrence; do not equate microbenchmarks to end-to-end
application timings. All 12 tested unfiltered exact aggregates and three
filtered checks matched the existing full scan. No selected-key hits
after ply 80 were observed in the ordinary corpus, so a separate
deliberate late-repetition control is required. Cache selection does not
restrict the replay window. Missing keys and arbitrary filters require
fallback. No exact posting coverage or production schema is changed.
This screen uses bincode maps as a conservative feasibility measurement;
compact encoding, realistic filtered aggregates, atomic maintenance,
larger corpus and resource gates remain. Evidence run 47541795331.

### Optional opening cache (native implementation)

The independent accelerator accepts an array of exact starting positions
(including FEN/Chess960 or Board96) and computes all four scope/occurrence
aggregates over complete game trees, not only opening prefixes.

    printf '["Standard"]\n' > starts.json
    plybyte opening-cache games.pb starts.json
    plybyte opening games.pb
    plybyte opening-cache games.pb clear

No preset automatically enables this accelerator. It is maintained in the
authoritative transaction, with an independent generation seal and digest.
If an older writer advances the authoritative generation without updating
the seal, the next reader falls back to replay/postings. Metadata-filtered
queries also use the existing fallback. Cache bytes belong to the meta
table. At most 4096 explicit positions and a bounded aggregate build are
accepted. This is not a permanent format or API freeze.

The independent late-repetition control passed: 9 games, 207 all-mode
initial-position occurrences, 72 selected-key observations beyond ply 80.
Run 47542204430. CBVault PR #15 independently passed all ordered membership
and work-counter checks on both formats; all ten four-worker cases
improved, but single-worker 2CBH opening 30.858 -> 35.317 ms (+14.5%)
and initial 4.737 -> 4.842 ms (+2.2%) regressed. Keep the draft unmerged.
Run 47542204550, archived in the qualification directory.
