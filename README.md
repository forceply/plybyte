# PlyByte

PlyByte is an independent Rust chess database engine under development. Its goal is one semantic API for durable writable databases and highly optimized immutable reference collections. Physical formats are deliberately undecided.

## Status

Pre-release foundation, contract v1. No production storage backend, performance claim or published package yet. GigaChess 0.3.0 is the sole chess computation dependency.

- `plybyte-core`: logical model and backend contracts
- `plybyte`: public facade
- `plybyte-conformance`: slow reference and shared test infrastructure
- `plybyte-cli`: development CLI

See [contract](docs/contract-v1.md), [workloads](benchmarks/workloads.json), [integration roadmap](docs/integration.md) and [provenance](PROVENANCE.md).
