# Parallel agent handoff

Start from the published foundation branch, not empty main. Initial contract milestone 2d27f9e; follow the latest compatible foundation head for shared tests. No breaking changes to contract v1 without coordinated documentation and version decision.

- P1: implement a durable transactional control and candidates in isolated crates; call assert_transaction_lifecycle on fresh disposable databases and assert_recovery after process-kill/disk-full fault injection. Preserve old snapshots, reject stale cursors and keep indexes consistent.
- P2: implement immutable publication and verification; test atomic publication, read-only rejection, malformed/truncated inputs and retained old-generation readers. Do not use mutable mmap files unsafely.
- P3: implement independently measurable indexes with verified exact position identities. Test repeated positions, collisions, next moves, no-next bucket, variation scope, ordering and counts.
- P0: maintain core, public facade, conformance and shared CI. Use separate candidate crates/branches; coordinate feature wiring and integration PRs after correctness. The memory reference adapter is deliberately slow and non-durable; tests against it validate the conformance harness, not physical recovery.

No candidate is a production selection. The initial native bridge is an explicit mainline projection; do not treat it as lossless annotated-game ingestion. Full annotation/variation decoding and canonical exchange encoding need a coordinated follow-up.

Phase II: use the shared canonical normalization, common query suite and independent workload plan described in benchmarks/integrated-protocol-v1.md. P1 supplies read-only views of transactional engines for P2; P2 owns columnar/packed experiments and P3 supplies index adapters. Preliminary screens use different corpora; do not combine their performance numbers.
