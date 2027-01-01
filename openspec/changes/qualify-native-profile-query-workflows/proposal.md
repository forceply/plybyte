# Qualify native profile query workflows and accelerate either-player selection

## Why

PlyBridge's verified same-corpus comparison on 100,000 authored games and 50,000 Lichess games exposed expensive exact either-player, combined player/position and material queries on PlyByte 0.4.0. The tested PlyBridge output is explicitly **Compact**, not the default Balanced profile: no packed metadata/hybrid index is built. These are useful application-level measurements, not evidence that indexed PlyByte loses the same workload. First isolate the profile/build/storage trade-off. Then investigate a confirmed planner gap: the common typed `Any(White Exact X, Black Exact X)` expression has neither the existing scalar exact-text posting route nor the existing borrowed two-name Contains route.

## What changes

- Establish reproducible same-corpus, same ChessDB contract measurements for Compact, Balanced, Extended and separately material-bound profiles; preserve build, storage, reopen, resource and correctness receipts.
- Introduce an independent feature-gated experiment for a same-term either-colour exact-name union over the existing generation-bound packed metadata posting shards when the production profile actually has them; compare canonical replay independently.
- Evaluate a bounded necessary-candidate union only for a positive required player OR inside an AND (e.g. exact position); avoid false exclusion, unsupported facts, and changed error semantics.
- Investigate year, exact position, material and explorer separately, using diagnostics/paired controls and profile cost. No default profile, public API, storage format, dependency, query semantics or publication changes are authorized by this proposal.

## Exit

Promote an optimization only after same-result whole membership, exact pages/cursors, aggregate, mutation/reopen, cancellation, corruption/uncertainty and resource qualification, with reproducible paired benefit and no material regressions in broad unchanged guard. Report profile costs and non-admitted cases, including failures. Apply dependency-owned changes upstream under ADR-006, rather than duplicate them here.
