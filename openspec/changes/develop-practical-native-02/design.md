## Ownership and checkpoints
P0 owns native application API, import/index construction, distribution,
and baseline retention. P3 owns search/planner and opening-search
optimization; P7 owns application experiments. P6's official Heed3/4KiB
decision is retained. No private application code in public CI.

P7 feedback revision 95b7f2e9: generation mismatch in ordinary pagination
is Conflict rather than StaleCursor; durable progress only available at
completion; public record/variation access materializes; sort and virtual
row navigation gaps; structured resource errors and capability descriptor.
Prioritize observed issues, not wholesale API replacement.

First additive implementation: synchronous per-commit callback outside
native transaction (UI worker dispatches events), transaction-bound
borrowed mainline with owned start descriptor, bounded header visits
and Vec convenience. Preserve order/duplicates, cap 10k request and
1024 retained headers for streaming, sort >=256 only if unsorted.
Threshold is provisional; paired 128/256/512/1024/4096/10000 comparison
against scalar owned headers includes decode/scatter/allocation.
Native runtime and format unchanged. No speedup claim before evidence.

Future: qualify borrowed branch/annotation projection and structured
errors with P7, sorting/counted/uncounted continuation, durable-progress
binding transport. P3 opening coverage and pruning experiments should
provide tested semantics; P0 owns transactional cache lifecycle.
Profile separate exact build phases before attempting append; only
strictly increasing unique keys in fresh tables are candidates.
No sync weakening. Compare actual page counts and latency for
secondary-index compression. Keep common convergence PRs isolated.
