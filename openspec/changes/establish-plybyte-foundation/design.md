## Design
The core owns semantic types and traits, facade reexports them, conformance owns slow replay and fixture verification. Candidate crates are independently feature-gated; no SQL in the public API. See docs/contract-v1.md and benchmarks/workloads.json. Public fixtures must be hash-pinned and rights-reviewed. Pair measurements within a runner; never claim unsupported results.
