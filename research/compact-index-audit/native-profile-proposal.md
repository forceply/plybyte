# Native routed profile — proposed adoption contract (HOLD)

Authority: compact-native-index-and-replay and issue #14.
This is a proposal for coordinator and owner review, not a supported
format, public API, migration, or release authorization.

## Profile selection

Keep Compact, Personal, Reference and their present API and physical
behavior. Add an explicit opt-in routed accelerated profile only after
convergence qualification. Working name "Routed"; public naming and API
shape remain owner decisions. Separate options for packed metadata and
compact material bounds; do not silently enable the optional summary.
Reference exact occurrence coverage is not interchangeable with hashed
candidate coverage. Publish distinct capability descriptions and costs.
No automatic selection or upgrade on open. Retain Compact as the
low-write-amplification control and the fallback for users prioritizing
import/edit throughput. Routed cold fingerprints never prove membership.

## Version and compatibility

Keep authoritative logical records, LMDB 1.0.3, Board96 and moves2.
Treat V7 research namespaces and existing research seals as provisional.
A supported descriptor must identify layout revision, fingerprint/hash
algorithm, bucket fanout, selected hot keys, exact first-row coverage,
optional metadata/summary coverage and the authoritative generation.
Version changes cannot reinterpret an earlier seal. Validate descriptor
shape, bounds, key order, and complete supported coverage at admission.
Unknown or malformed accelerators must never cause false exclusions.
Define whether error or safe authoritative replay is required per case;
do not mask authoritative-record corruption. Generation mismatch or
missing optional coverage uses authoritative replay, not empty results.

Old readers/writers require explicit versioned compatibility testing.
Do not infer compatibility merely because experimental keys reside in
meta. Old readers may ignore accelerator coverage; old writers may leave
accelerators stale. Require a generation mismatch to invalidate stale
coverage after every logical write or maintenance path. If that cannot
be established for all supported older writers, reject those writers
with an explicit format/compatibility guard rather than advertise
write compatibility. No unsupported older writer is permitted to
silently maintain an accelerator. Publish the supported-version matrix.

## Explicit build and rebuild

Use the existing prepare_indexed_copy pattern as the lifecycle model:
new destination, capture expected live source snapshot, compact copy,
validate source identity/generation, construct chosen accelerators, verify
all authoritative records and independently reconstruct every accelerator,
compact/reopen candidate, compare live source generation again under
caller publication lock, then adopt only after explicit approval.
Never replace a mapped file. Source remains untouched on error/cancel.
A disposable unpromoted copy may remain; report the path and cleanup
ownership. Do not auto-delete unknown directories or unrelated files.
Scratch budget and directory must be configurable before public adoption;
measure disk availability, RSS and peak allocation; retain current
per-bucket/total limits and surface clear resource errors. Crash
leftovers require explicit ownership-safe cleanup. Rebuild unsupported
research indexes from authoritative records, never reinterpret raw rows.

## Mutation and execution

Maintain all selected coverage and authoritative logical mutations in one
LMDB write transaction, including generation, exact hot rows, merged
cold base/delta, packed metadata, optional bounds and durable receipt.
Flush bounded transient edits before publishing the new seal. No reader
observes intermediate writes. Repeated receipts and conflicting retries
retain existing semantics. Any aborted/map-full/cancelled transaction
commits none. Do not make durable external scratch authoritative.

Standard and prepared query APIs must share a generation-bound admission
path and exact canonical evaluator. The cold stream is sorted, conservative
and bounded; omitted hot keys use exact coverage or replay fallback.
Preserve query scope, variation/occurrence/evidence semantics, metadata
eligibility, move-number windows, terminal and persistence semantics.
No new externally visible query mode or semantic approximation.

## Promotion checklist

Current evidence establishes experimental V7 standard-million storage
1.651x Compact, rich 100K 1.382x, and four representative 100K exact
workloads within 2x Reference. This is not a complete acceptance gate.
Projected 25K 2.082x misses research target, dense nonlearned 25K early
query is slower, and million bulk overhead remains unresolved. Derived
rich/projected repeated-million tests and optional summary qualification
are pending. Coordinator owns convergence and prepared mutation parity.
Before production require same exact candidate, representative
cross-driver Pareto including equivalent official SCID, released-driver
pins, paired timing distributions, durable writes/receipt, full
ChessDB/native conformance, forced collisions, malformed records/index,
snapshot/cursor/cancellation/abort/crash/map-full, maintenance/rebuild,
old-reader and old-writer matrix, cross-platform/MSRV/six archives,
independent review and owner authorization. No release or migration
until accepted. If Pareto has no dominant profile, publish the measured
trade-offs instead of claiming unconditional superiority.
