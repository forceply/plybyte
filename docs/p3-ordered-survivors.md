# Bounded ordered survivor retrieval: P3 experiment

P0 06a5090 owns the ordered header interface and transaction-bound mainline
view. This experiment uses the same existing table-level borrowed move
reader, avoiding a second header seek when the search cursor already
provides the identity and ply count. No replacement public API, sorting,
driver, or storage layout is introduced.

The normal automatic planner remains scalar. The hidden qualification
entry point selects scalar/128/512/1024 only for full unpartitioned
scope-only mainline scans with at least 4096 live records, no restricted
metadata candidates, no ending predicate or prefix proof. This provisional
eligibility constraint is not an empirically tuned production threshold.
All other requests fall back to scalar. Count-free pages never use the
experiment. On the eligible path, summary filtering and header projection
queue surviving IDs and ply counts; bounded ordered gets then populate
transaction-borrowed mainline frames, followed by replay in the original
order. Buffers are reused and never escape the pinned transaction. The
last partial batch is drained. Cancellation is checked during gathering
and replay. A read/visitor error aborts the query; previously delivered
results are not silently treated as a completed search.

Local regression: 4101 authored games, two deleted IDs and one reclassified
analysis record. Seven query shapes x first/all x three batch sizes
compared with scalar ordered membership and occurrence digests, identical
body counts and replayed positions/moves. Initial query exercises multiple
batches and partial tail. Metadata/variation fallbacks and cancellation
during result delivery verified. Passed in 8.57 seconds. Initial test
compile failed on ambiguous glob import; fixed. Local scoped strict
Clippy passed with only inherited manual_is_multiple_of lint allowed.

Hosted 25k and 1M comparisons use a single compacted Personal file per
tier, actual automatic planner and canonical matcher; seven shapes x two
occurrence modes, four rotated arms. Every arm's complete ordered digest
and work counts must equal scalar before measurement. Full uninstrumented
query latency (including transaction acquisition and visitor) is measured,
with separate instrumented stage and batch diagnostics. Report process RSS
and file footprint; no independent storage build per arm. The benchmark
does not infer that P6's random-key sorted-get gains apply to an already
ordered scan. Adopt no batch threshold until actual median and observed
tail improvements justify it. The earlier hotpath qualification continues
on its unchanged branch; this experiment is independently reviewable on
top of that candidate, not yet production accepted. Broader opening-cache
coverage remains P0-owned. Variation header decoding and filtered opening
aggregation remain separate optimization opportunities.
