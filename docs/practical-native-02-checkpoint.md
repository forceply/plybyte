# Practical native 0.2.x checkpoint

The 0.1.0 source and archives remain the accepted baseline. Official
LMDB 1.0.3 and Heed3 unchanged; the 1.0.4 experiment is separate.

## Ordered headers (06a5090, run 47581863174)
Both corpora preserve exact result ordering, duplicates and logical
values. Public owned-header gains are modest (1–4% at larger sizes);
256 sorting is roughly 3% slower. Adopt a conservative 1024 threshold
within a bounded 1024-header streaming window, still requiring
qualification. The raw P6 gain is not an end-to-end speedup claim.
Raw paired samples: benchmarks/lmdb-qualification/evidence/header-batches-47581863174.

## Borrowed variation and capability API
ReadSnapshot::visit_variations visits alternative move-word slices
in preorder. The transient path is a sequence of move/alternative
index pairs matching the existing Hit variation identity. Words are
transaction-bound; annotations remain owned. The native API checks
cancellation and structural decode bounds. No public raw pointers or
unsafe borrowed data across language/GUI boundaries.

NativeDatabase::capabilities reports actual snapshot, format revision,
read/write mode, enabled indexes, opening-cache coverage, runtime and
local configured admission/map limits. Advanced search support does
not require persistent summaries. Limits are per handle, not global
available capacity; no online map resize or borrowed annotation promise.

These additions are intended for P7's application evaluation; no
private application source or data in public CI. Synchronous per-commit
progress can be dispatched on application workers. Language transport
parity and asynchronous progress remain outstanding. No publication.
