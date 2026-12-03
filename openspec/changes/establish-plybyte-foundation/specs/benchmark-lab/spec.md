## ADDED Requirements

### Requirement: Reproducible comparative evidence
The benchmark harness SHALL identify revisions, corpus hashes, workload, environment, raw samples and verified results.

#### Scenario: Paired comparison
- **WHEN** two engines are measured
- **THEN** both run equivalent workloads on the same runner with alternating order and exact correctness validation before comparison.

#### Scenario: Unsupported workload
- **WHEN** a backend lacks a capability
- **THEN** the record reports unsupported rather than a zero-duration success.
