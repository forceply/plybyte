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
  limits. Cross-process workloads passed on Linux. Native dynamic export
  isolation passed on all six targets; actual old-runtime coexistence
  passed in Python on Linux/macOS and Node on Linux.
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
staged 100k/1M qualification is recorded below.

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

## Windows live access boundary (0.2 candidate)

Windows x86-64 and ARM64 failed all four independent process runtime
combinations in 47590251345, including official 1.0.3 with itself.
This is not established as a 1.0.4-specific regression. Until the cause
is independently resolved, the public native API requires one owner
handle per Windows database path, for reads and writes alike. Share the
handle inside the application, including tandem GUI/MCP ownership.
Competing public opens return Busy before opening LMDB. Ownership uses
an exclusive Windows open of the persistent sibling .plybyte-owner
sidecar; no new database or LMDB lock-file format. Keep the sidecar and
directory writable; the OS releases ownership after normal close or
process death. Never delete or rename an active sidecar or mapped file.
Do not access the same physical database by hard links, alternate
network/share names, older binaries, raw LMDB or lab interfaces that do
not enforce the public admission boundary. This is an experimental
containment measure, not a native concurrency fix. Independent Linux
and macOS processes are unaffected; the existing local resource limits
still apply. Sequential Windows interchange remains distinct from live
multiprocess access. See NativeCapabilities.independent_process_sharing.

## Developer-preview acceptance evidence

The current engineering baseline uses the official unmodified LMDB
1.0.3 and GigaChess 0.3.1. Six-platform installed Rust and CLI,
correctness/lint, official native interchange, and all 19 installed
Python/npm interchange jobs passed at 29d715a (47558289350,
47558289303, 47558289296, 47558289311). No published package or stable
format promise. The binary manifest records the precise tested source.

Both corrected sustained multiprocess workloads passed (47558289284):
96 commits each; median/p95 commit 5.877/11.907 ms (25k) and
2.503/5.778 ms (100k). Four concurrent query processes and a held
reader verified unchanged old-generation data, stale-writer rejection,
cancellation, aggregate equality, and final verification. These are
mixed-workload commit times, not individual uncontented edit results.
Retained growth includes native copy-on-write pages. Cross-process
global application-level admission, arbitrary external writers and
unbounded readers are not guaranteed; use short snapshots and a
single application write coordinator.

Compact import + private staged Reference indexing completed in
150.099 s (100k) and 1063.601 s (1M), with matching complete logical
hashes and representative query hashes (47557131717). The previous
fresh Reference times were 390.94 and 2984.574 s on separate hosted
runs: 2.60x and 2.81x respectively, not controlled paired speedups.
Do not replace a mapped file. Publication requires the application
to compare the live source generation under its coordination lock.

Actual wheel/npm export tables on every target contain only the
language module entry point. Native symbol coexistence tested with
official 0.9.37 globally loaded in Python on Linux and macOS, and
Node on Linux. No simultaneous old DLL load claimed on Windows;
macOS Node injection not asserted. This is not a guarantee about
arbitrary other packages. The source distribution preserves original
native license files; supplemental dependency notices are pinned in
vendor/dependency-notices/manifest.json with file SHA-256 hashes.
For archive-only winapi architecture crates the matching upstream
release tree and original archive copyright are retained, without
claiming exact VCS identity. All 13 archived dependency inventories
have complete notice coverage after supplementation. This is a
technical inventory, not legal certification.

## Python and JavaScript preview transport

Install the wheel or npm tarball from the matching platform artifact.
These are experimental application-facing synchronous JSON bindings
named plybyte-chess-probe, not an additional database engine. They
open the same physical files and call the native Rust API. Python:

    import json
    import plybyte_chess_probe as pb

    def call(path, op, **kw):
        return json.loads(pb.preview_execute(path, json.dumps({"op": op, **kw})))

    call("games.pb", "create", preset="personal")
    call("games.pb", "import_file", source="collection.pgn")
    page = {"limit": 25, "after": None, "exact_total": True}
    result = call("games.pb", "fragment", look="Pe4", exclude="Pd4",
                  first=1, last=20, numbering="relative", variations=True,
                  page=page)
    print(result["exact_total"])

JavaScript:

    const pb = require("plybyte-chess-probe");
    const call = (path, op, kw = {}) =>
      JSON.parse(pb.previewExecute(path, JSON.stringify({op, ...kw})));
    const stats = call("games.pb", "stats");
    console.log(stats.records);

Supported operations: create, snapshot, stats, import_pgn, import_file,
record, page, fragment, opening, explain, insert, replace, delete,
commit, indexes, rebuild_indexes, reclaim_names, opening_cache,
prepare_indexed_copy, compact, verify, export, export_file. Import_file
accepts PGN, JSONL and both ChessBase formats. Export_file is streamed
and refuses existing destinations; canonical JSONL is the lossless
playable-record exchange. The in-memory transport has a 32 MiB limit.
Use expected snapshot IDs for edits/transactions and keep returned
generation-bound page cursors unchanged. Index presets or explicit
metadata/exact_positions/advanced_search boolean flags are accepted.
Advanced fragment fields are look/or/exclude, mirror (h/v), first,
last, length, numbering (fen/relative), variations, records
(games/analysis/all), ending (mate/check/stalemate), filter, occurrences
and page. Material/pawn pattern and richer typed metadata are available
in Rust; this transport is not the final full shared typed API.
Use deadline_ms or cancelled for cooperative request cancellation.
Defaults use native 16 GiB address-space bound (not file preallocation);
map_bytes may be set explicitly. The raw JSON transport requires a
lossless parser for large integer fields; ordinary JSON.parse rounds
integers outside the safe Number range. The final npm package exposes
previewExecuteLossless (BigInt outside the safe range), with matching
lossless parse/stringify helpers and explicit unsafe-number rejection.
This package surface requires its own installed-tarball qualification.
Native Rust u64 IDs remain source-local. Native calls are synchronous;
a GUI should dispatch them on a worker rather than block the UI thread.
No stable language API, crates.io publishing, or production migration
is authorized. The latest expanded transport tests must pass before
replacing the previous verified binary candidate.

## Installation and recovery checklist

Use the per-platform artifacts and checksums in native-preview-candidate.json.
A versioned CI artifact is not a public release; a GitHub login may be
required and artifacts expire. Unpack the CLI and put its bin directory
on PATH (on Unix ensure the file is executable). For external Rust
use the exact Git revision and commit the consumer lockfile; see
blindbase-preview-handoff.md. To build from the pinned checkout:

    cargo +1.97.1 install --locked --path crates/plybyte-cli

For the matching language artifacts:

    python -m venv .venv
    # Activate the environment for your platform.
    python -m pip install --no-deps /path/to/the-platform-wheel.whl
    npm install --ignore-scripts /path/to/the-platform-tarball.tgz

Python wheels use ABI3 Python 3.9+; Node native packages are platform
specific. Use the synchronous transport examples above. Do not copy
the native binary across architectures.

Backups: use a new path with plybyte compact source.pb backup.pb and
plybyte verify backup.pb; record generation, file SHA256, library
revision and format identifier. Keep an independent canonical JSONL
export for upgrades. Keep the database and lock sidecar accessible to
LMDB while open; do not copy a live mapped data file with a generic
file copier. Restore only to a fresh path, verify read-only, compare
logical export, and switch the application pointer only with writers
coordinated and handles closed. Never overwrite a mapped database
or blindly reuse its lock sidecar. For map-full or disk-full errors
stop new writes, preserve the file, verify the last committed generation,
then reopen with appropriate map headroom or recover to a verified copy.
No online resize, arbitrary power-loss, or damaged-file recovery promise.
Use trusted disposable copies. P0LAB06 remains experimental; preserve
logical export instead of assuming physical backward compatibility.

Performance evidence: native-preview-performance.md and its JSON.

## Verified candidate f3b6072

The final installed Rust/CLI matrix 47563513390, language matrix
47563513373 (19 jobs, 72 independently cross-checked physical return
roundtrips), correctness 47563513409, official runtime 47563513321
and benchmark laboratory 47563513366 all passed. Python and npm
artifacts use the committed binding lockfile. Each platform imported
and verified 25k CBH and 25k 2CBH records, exercised streamed PGN/JSONL,
mutation batches, advanced fragment queries, index maintenance and
resource rejection. All 12 package/CLI dependency inventories have
zero unresolved notices. Windows byte-preservation correction retained
exact upstream notice hashes. Download per-platform artifacts in
native-preview-candidate.json. Actual package names remain
plybyte-chess-probe, intentionally provisional.

The opening-only footprint screen failed in fixture generation, not
database search or storage: fast replay did not produce a fully cached
Board96 for serialization. The benchmark-only fix is 60611f4, with
ordinary legal board play and Board96 roundtrip validation. Production
library and bindings are unchanged from f3b6072. The corrected run
47573602910 passed all three tiers. Engineering qualification is complete for the preview scope; owner evaluation and approval remain separate.
