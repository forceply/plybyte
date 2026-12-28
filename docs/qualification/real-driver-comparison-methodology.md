# Real-corpus driver comparison protocol

This is a public benchmark protocol, **not an existing performance result**.
Use the exact release candidate and its registry-locked dependencies. Results
must be generated and audited before making any performance claim.

## Workloads

- **Native family**: independently verified public CC0 Lichess + original
  annotation fixture, 25,000 and 100,000 rich samples plus 1,000,000 standard records from
  `benchmarks/upstream/native-manifest.json`. Read the actual CBH and 2CBH
  families with CBVault 0.9.1. Convert the identical 2CBH into each native
  PlyByte storage profile. Report create/import, profile preparation,
  verified reopen, source/derived stored bytes, complete owned record decode,
  metadata, exact-position and combined counted pages, and exact opening continuation
  counts with ranked first pages. Prepared-opening membership construction, first aggregate call, retained bytes and warmed repeats are separate. Successful PlyByte prepared statistics may be memoized in a bounded snapshot-owned cache; warmed timing is not first-query latency. Cache hits still validate snapshot and cancellation, and memory-constrained handles fall back to authoritative statistics. PlyByte reports compacted distribution bytes separately from live storage. No claim that PlyByte supports all
  proprietary annotations or that CBVault supports edits.
- **Portable orthodox intersection**: derive a legal, standard-start,
  mainline-only PGN from the public source using the explicit projection
  receipt and independent python-chess legality and membership oracle.
  Keep original/included/excluded sizes and exact hash. Compare bounded
  PgnVault Game streaming and file writing; PgnVault resident and disk-indexed
  queries; ScidVault 0.3.0 fresh SI4 export/open and native queries; all three
  PlyByte profiles via the exact same source PGN. Separately measure index
  creation, open, full record decode and canonical PGN writing/flush/fsync.
  The source is a derived portable subset, not raw ChessBase or rich
  annotated parity. Preserve the full source and all projection receipts.
- **Official SCID and En Croissant**: use the existing
  `external-native-bench.yml` realistic suites on the same projection and
  pin actual comparator versions; do not confuse a native backend benchmark
  with end-to-end GUI responsiveness. Additional Brett/RuruChess arms use
  only separately licensed comparator code. Their limited common operations
  are not the same as the richer ChessDB query contract.
- **PGN exact annotated round-trip**: existing
  `shared-pgn-qualification.yml` handles full logical Game SHA-256 parity,
  121K/1M public and rich synthetic input. Do not replace it with the
  mainline intersection used here.

Each comparable query produces an exact count and the same ordered first 25
record ordinals. Complete zero-sampling SHA-256 includes every record's
starting Board96 and every mainline move word, with source-local identity
mapped to ordinal. Opening rows compare exact total, continuation counts and
ordered first 25 ordinals (not all annotations or every other metadata
aggregate). Independent Python oracle checks orthodox all/root/e4 and
WhiteElo>=2500 and Elo-plus-e4 membership/count pages; cross-driver native group is
differential, not an independent implementation of the binary decoder.
For portable PGN outputs an independent python-chess reparse must match
every legal UCI mainline and record count, including multiple games (record
framing), and the rating predicate. A parity failure disqualifies the
entire group for published comparisons. Do not silently filter failed records
or change the derivation threshold to get faster measurements.

## Measurement interpretation

Each arm runs in a separate process; open time is fresh-handle open/ingest,
not disk-cold performance (OS page cache uncontrolled). Catalogue enumeration
precedes the first-query measurement. Record decode, import, export, profile
build and reopen durations are single observations, not statistically
qualified general speedup claims. Warm query median and p95 use 15 same-arm
repeats, exact repeat output validation, and recorded environment. Prepared vs ordinary full aggregate equality is also verified within every arm. Compare preparation plus first aggregate separately from memoized repeat latency. Process
peak RSS includes build/open/catalogue and full decode; it is not steady
state resident memory. Do not compare two different runs/runners directly.
File bytes include actual source families/sidecar; the dual-family fixture's
classic .ini is assigned to the classic family and counted once. Numeric
source IDs, separate LMDB lock/ownership sidecars and OS cache are not
interchange contracts. PGN output bytes may differ due canonical formatting;
compare validated semantics, not byte size alone. Durable PlyByte mutations
remain qualified by the existing 100K/1M production durability suite; only
compare equivalent mutation work when a competitor supports it. Do not use
read-only competitor lack of mutation as a performance win.

Proprietary ChessBase GUI timings in a Windows VM, if collected with
permission, are a separate user-experience experiment (same public subset,
same hardware, no private Mega source/contents in published evidence).
They cannot represent native-library parity or throughput.

## Release publication

First run and independently inspect the exact hosted matrix and raw files.
Publish both wins and adverse cells, memory and storage costs, import and
build differences, query coverage, exact corpus and package revisions, and
the constraints of mainline-only comparisons. No universal fastest claim.

## Focused prepared-cache replay

The research-only `prepared_cache_probe` binary compares the default prepared
handle against an identical exact-budget handle without room for caching.
Use the SHA-256-pinned 100K Lichess corpus from the shared qualification and a
new disposable database path, with the same Rust 1.89 release/LTO settings.
The probe uses eight alternating pairs, 15 warmed observations per arm,
complete ordinary/prepared equality, and retained-byte accounting. The first
aggregate is measured before repeat measurements; no cached result is used
for initial query claims.
