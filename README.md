# PlyByte

PlyByte is an independent Rust chess database engine under development. Its goal is one semantic API for durable writable databases and highly optimized immutable reference collections. Physical formats are deliberately undecided.

## Status

Pre-release foundation, contract v1. No production storage backend, performance claim or published package yet. GigaChess 0.3.0 is the sole chess computation dependency.

- `plybyte-core`: logical model and backend contracts
- `plybyte`: public facade
- `plybyte-conformance`: slow reference and shared test infrastructure
- `plybyte-cli`: development CLI

See [contract](docs/contract-v1.md), [workloads](benchmarks/workloads.json), [integration roadmap](docs/integration.md) and [provenance](PROVENANCE.md).

The conformance crate includes an ephemeral non-durable memory adapter and lifecycle checks. The optional `cbvault` feature exposes a borrowed direct moves2 mainline projection with optional Polyglot keys, not a lossless annotated-game importer. See [agent handoff](docs/parallel-handoff.md) and [proposed selection gates](docs/selection-gates.md).

Phase II adds bounded annotated PGN interchange and a shared canonical corpus/read workload generator. See [integrated benchmark protocol](benchmarks/integrated-protocol-v1.md).
