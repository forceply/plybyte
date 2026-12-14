## ADDED Requirements

### Requirement: Preserve native representations and contract
The research SHALL retain Board96, moves2, LMDB and ChessDB logical semantics.
Any alternate accelerator SHALL be transactionally bound to the authoritative
snapshot, and absent/unsupported accelerator coverage SHALL use exact fallback.

#### Scenario: Incomplete or colliding index
- WHEN a cold position is not indexed or a compressed candidate signature collides
- THEN the result SHALL be determined by exact replay or equivalent full-key verification
- AND the implementation SHALL NOT omit any eligible occurrence.

### Requirement: Attribute every avoidable replay cost
The research SHALL compare matched replay sinks and quantify native access,
move transition, validation, predicate evaluation and early termination separately.

#### Scenario: Trusted candidate
- WHEN a trusted replay experiment is requested
- THEN it SHALL use a verified exact start and snapshot-bound legal stream
- AND report certification cost and checked-transition parity separately
- AND SHALL NOT change the ordinary untrusted production decoder.

### Requirement: Measure storage and latency together
The research SHALL measure actual physical and compacted file sizes, build
and mutation costs and paired query latency on matched corpora.

#### Scenario: Space-speed trade-off
- WHEN an index candidate is smaller but slower in some workloads
- THEN the report SHALL present the measured Pareto trade-off with coverage
- AND SHALL retain exact current baseline evidence and rejection reasons.

### Requirement: Independent integration gate
No candidate SHALL enter a shipping crate without full correctness,
durability, cancellation, compatibility and performance evidence and
independent engineering acceptance.

#### Scenario: Promote a research candidate
- WHEN an accelerator is proposed for integration
- THEN the exact candidate SHALL pass the full independent acceptance gate
- AND the owner SHALL approve its format and downstream implications.
