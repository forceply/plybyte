# Transactional experiments
This independent, unpublished Cargo workspace is a physical storage laboratory.
It uses the public PlyByte Game contract and GigaChess 0.3.0. No private
application code or database is present.

## Reproduce
From this directory, build the default engines with cargo build --release --locked.
For DuckDB, enable duckdb-engine and set DUCKDB_LIB_DIR, DUCKDB_INCLUDE_DIR and
LD_LIBRARY_PATH to the official 1.4.2 library, or use duckdb-bundled on a host
with adequate build space. The public workflow pins the Linux archive SHA-256.
The benchmark accepts a verified PGN fixture on stdin, a game count, a comma
separated engine list, and a fresh scratch directory. It deletes its own
database after each engine. Input is a **mainline projection**, not a complete
annotated PGN importer; nested annotations are tested with original edits.

Example:
```sh
cargo build --release --locked
zstdcat realistic-25000.pgn.zst | target/release/plybyte-transactional-experiments \
  25000 sqlite-full,sqlite-optimized,redb,lmdb /path/to/fresh-scratch
target/release/lifecycle redb /path/to/fresh-lifecycle.redb
target/release/recovery redb /path/to/fresh-recovery.redb
```

Raw samples and query fingerprints are emitted as JSONL. The initial result
uses a whole-game bincode v1 representation; PBX2 has an independently readable
header, packed little-endian u16 mainline, and sparse annotations. These are
different experiments, not a directly paired speed comparison. No physical
format is stable. The semantic adapter serializes access to one owner and
materializes snapshots for shared correctness; native reader performance is
not measured by that adapter. Its ID reservation is separately durable and
not timed by the physical harness. Query scans are not indexed, and the
historical NORMAL profile must never enter a durable ranking. No power-loss
claim follows from killing a process.

## Candidate licenses and platform status
- SQLite upstream public domain; rusqlite MIT, bundled SQLite.
- DuckDB upstream MIT; duckdb Rust crate MIT, C/C++ shared-library linkage.
- redb MIT OR Apache-2.0, pure Rust.
- LMDB OpenLDAP Public License 2.8; heed MIT OR Apache-2.0, native C library.
- GigaChess MIT, bincode MIT, SHA-2 MIT OR Apache-2.0.
Versions are locked; audit all transitive licenses and target support before
production adoption. Linux x86_64 is the initial execution target; actual
Windows/macOS and ARM builds and runtime durability remain unverified.

## Research decision and repeatability

See [DECISION.md](DECISION.md) for the completed mandatory engine screen,
measured no-go on replacing durable SQLite, cross-agent results and explicit
qualification gates. Use paired-write.py to reproduce five alternating
fresh-process/fresh-database comparisons with an identical verified compressed
PGN fixture. The native SQLite typed-column control is sqlite-native+idx;
the shared-key baseline remains sqlite-optimized+idx. The new concurrent
and index_recovery binaries qualify native read-generation consistency and
atomic game/posting recovery, independently of the single-client trace.
The transactional-platforms workflow executes engine controls on additional
native targets; it is not a declaration that those tests already passed.

### Integration follow-up (v3)

- Annotated canonical and PGN controls: `target/release/annotated_check ENGINE NEW_DB`.
- Atomic generation delta control: `target/release/delta_check ENGINE NEW_DB`.
- Full annotated corpus: `target/release/annotated_corpus NEW_DIR ENGINE,... COUNT MAINLINE_PLIES ALL_PLIES < input.pgn`.
- Concurrent corpus workload: `P1_CONCURRENT_ONLY=1 target/release/plybyte-transactional-experiments COUNT ENGINE,... NEW_DIR < input.pgn`.
- Canonical JSONL input: add `P1_CANONICAL_INPUT=1`; IDs must be increasing.
- Composed controls: fetch the exact P2/P3 commits declared in
  integration/prepare-p3-check.py, run that script with a fresh scratch
  directory, build its Cargo.toml with --release --locked and run
  p1-p3-generation-check and p2-seal for each engine against fresh paths.
  Native DuckDB additionally uses --features duckdb-engine and the pinned
  platform library. The composed crate changes dependency manifests only;
  the P2/P3 implementation source is unchanged.
