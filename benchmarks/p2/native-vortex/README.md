# Native Vortex feasibility screen

This is an isolated, non-publishable Rust executable, not a production
backend. Vortex 0.95.0 requires Rust 1.95 (upstream tag 0.95.0);
PlyByte core retains its Rust 1.88 floor. CI uses the already adopted
experimental toolchain 1.97.1 and builds this dependency tree only
on hosted runners. The exact generated Cargo.lock is an artifact.

Input: the very same Vortex and indexed SQLite metadata files and
independent packed-source result counts/page hashes produced by
metadata_screen.py on an approved native 2CBH corpus tier.

Native Vortex scans bind typed predicates, push numeric/equality/OR
conditions to the engine, project only ID, rank and residual text,
and use a bounded exact top-k heap plus count-all semantics.
Native SQLite uses the same indexed schema, bound parameters and
Unicode prefix range; it obtains exact total and ordered page.
Five alternating warm-process pairs; verify every timed output
against the original independent Python oracle. The timing includes
native result materialization, not game payload hydration.
No process-cold, native writer, complete reference storage or
production gate claim.

Run after the existing metadata_screen.py creates the files:

    cargo +1.97.1 run --release --manifest-path benchmarks/p2/native-vortex/Cargo.toml -- /path/to/metadata /path/to/report.json

API provenance (Apache-2.0 Vortex, independently authored adapter):
- https://github.com/vortex-data/vortex/blob/0.95.0/Cargo.toml
- https://github.com/vortex-data/vortex/blob/0.95.0/vortex/src/lib.rs
- https://github.com/vortex-data/vortex/blob/0.95.0/vortex-expr/src/exprs.rs
- https://github.com/vortex-data/vortex/blob/0.95.0/vortex-layout/src/scan/scan_builder.rs
- https://github.com/vortex-data/vortex/blob/0.95.0/vortex-arrow/src/executor/mod.rs

The first hosted compile/qualification is pending; do not rank this
candidate until successful execution and exact oracle parity.
