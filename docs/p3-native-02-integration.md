# P3 native 0.2 integration candidate

Base P0 7f2ecfb (including 06a5090 ordered headers, import progress and
transaction-bound mainline views). P0's own worktree was not modified.
This source-only candidate replaces the fragmented review path in PR 6;
the earlier research branches, exact commits and evidence remain available.

- e2dd916 integrates the qualified source/test delta from aa93b79 to
  3248f12: bounded count-free paging, cursor ID seek, borrowed exact opening
  aggregation, conservative Reference planner, scope-only record projection,
  sparse summary direct filtering, temporal/touch-mask replay and variation
  specialization. Both P0's additive exported MainlineView and P3's
  FragmentDiagnostics retained; both independent native test additions
  retained. No experimental batch API or workflow changes included.
- 90edbc2 integrates b5fb3be opening metadata projection separately.
  Prior 25k paired benchmark 47584085046 smoke passed all 240 independent
  opening statistics comparisons. Compact 40/40 >=1.1x improvement;
  Personal 20/40; Reference 12/40; no >=1.1x regressions. 100k pending
  at preparation time. Keep this commit independently reviewable.

Sources and exact qualification: research/p3-qualified-evidence,
docs/p3-search-hotpath-handoff.md, and evidence directories for runs
47573639965 (25k/100k/1M practical), 47580529904 (scope projection and
isolated summary ablation), 47582467271 (hotpath smoke/rich, million
pending), 47583596538 (variation smoke/rich), 47583035950 (ordered batch
smoke; scalar retained, million pending) and 47584085046 (opening
projection). The source candidate contains no new schema, storage engine,
driver, cache implementation or dependency changes.

FRAGPAGE2 deliberately invalidates preview FRAGPAGE1 cursors. Count-free
requests must explicitly omit exact totals; counted semantics unchanged.
Public bindings and application integration remain P0's responsibility.
New combined native qualification is required before merge. Earlier
cross-platform results qualify individual revisions, not this integration.
The remaining hosted million hotpath, batch and rich opening jobs are
preserved, not restarted. Do not infer 3.41M results or universal
CBVault superiority. No automatic batch selection is proposed.
