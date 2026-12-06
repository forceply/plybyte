# P3 native material / advanced temporal handoff to P0

## Decision and exact source

Use the shared nominal MaterialCondition, Material and board-expression
contract maintained by P0, not a second public material grammar or a
parallel record-query executor. P3's experimental native implementation
is available at ade6e0a238a97cfd30ce17883ca49788c5c8937d (branch
research/p3-material-shared). Source commit e892055 replaces the earlier
duplicated evaluator with the exact shared git pin
28b60912021ae6656b916b4e528c73828bbe518c. P0's current convergence branch
experiment/p0-consolidated-convergence was reviewed at
49ef4fa479c58cf36bbf3cc828d6f69a109558b9. P0 owns the merge and pin
advancement. PR 9 is the historical experimental review thread; its
original head ff88ed3 is NOT the current source candidate.

Do not merge PR 9 wholesale, or introduce its flat MaterialQuery adapter,
Plan selector, experimental material_visit_experimental or
combined_material_visit_experimental as a second public contract.
Preserve all accepted 0.2 pagination, variation, opening and native
storage behavior; no schema or LMDB change.

CBVault corrected material reference is
252ea14d50392a7daf08a700238a60d17b584730, not original PR16 head f4a8048.
PR16 is still open as checked for this handoff. Review agent and P0 own
upstream acceptance. Preserve Tulio Vianna (tuliovianna-lab) attribution
and MIT notice. The shared evaluator is the authoritative semantic
primitive, subject to the final upstream acceptance revision.

## Transfer map, not a competing integration branch

| Component | Where in P3 | P0 destination / decision |
|---|---|---|
| Shared material nominal types, compiled exact predicate, validation | e892055, material_experiment/semantics.rs | Already implemented by P0 df37928 / 28b6091; keep one dependency pin |
| Header projection, record scope, native borrowed replay | ff88ed3, unified_api.rs | P0 d32a642 and shared_query_page_measured already cover shared projection and record-kind selection |
| Promotion-safe forward impossibility | a61c110, material_experiment/mod.rs | P0 49ef4fa implements positive forward proof in CompiledBoard and ReplayState; preserve negation and variation restrictions |
| Existing whole-game count/mask bounds | a8ebad8, material_experiment/mod.rs Bounds and may_match | Port necessary-condition proof to shared plan/storage boundary |
| Existing early-window pruning | a8ebad8, advanced/compact.rs sparse_material_possible; native SummaryMode::may_match_material | Port only when window semantics and exact stored early coverage justify it |
| Predicate reuse between material changes, standard first-pair proof | a61c110, material_experiment/mod.rs changes_material, visit_mainline_impl | Port as a shared compiled leaf dependency/transition optimization; do not cache a mixed board expression from a material-only dependency mask |
| Sampled automatic summary selection | a61c110, unified_api.rs material_scan | Reuse native planner concept; provisional sample64, possible>=56 bypass and small metadata set threshold128, retune against shared query |
| Independent versus simultaneous position/material, ending, variation paths | 219adda, material_experiment/events.rs, native material_scan | Use P0's existing RecordAtom::Exists and BoardAtom::Material expression model and ReplayPlan, not another executor |
| Piece identity / distance / sequence proof | 198a55e, material_experiment/temporal.rs | Retain as experimental internal test helpers; no Manoeuvres contract yet |
| Optional pawn feature sidecar | 198a55e, material_experiment/pawn_summary.rs | Do not persist by default; selectivity insufficient for general mandatory adoption |
| Corpus / oracle and mutation examples | material_experiment.rs, material_fixture_oracle.rs, material_combined_bench.rs; benchmarks/lmdb-qualification/material_* | Reuse as qualification controls, adapt to actual shared expression API |

For integration of the storage proof: existing summaries conservatively
overapproximate all visited boards (including branches). A positive
board-expression leaf may be proved impossible; an AND is impossible if
any child is impossible, an OR only if every child is impossible. Do NOT
push a positive-leaf impossibility through NOT as a false record result.
At record scope evaluate conservative three-valued evidence with metadata,
terminal and independent existential clauses; only a definitively false
record may be eliminated. Unknown, missing optional early data, unsupported
summary modes and uncertain correlations must retain replay. No union mask
may prove simultaneous satisfaction or compatible variation paths. A
proved false existential can contribute to a negated record expression
through the shared truth evaluator, not by indiscriminate record skipping.
Keep scope-only material mainline mapping for CBVault compatibility.
The shared expression API may represent additional distinct semantics;
qualify them separately. Preserve terminal checking when required and
checkpoint branch-local state, including any cached predicate validity.

The provisional P3 combined benchmarks use all-occurrence endpoints,
ordinary game eligibility, independent existential membership, and a
separate simultaneous witness list not used for membership. Do not
mistake this test-only combined adapter for the shared public API.

## Qualified evidence

- 47604604130: initial material, 25k / rich 100k / 1M, eight matching
  CBVault membership digests per tier; complete native first/all
  occurrence parity across four arms. 1M rook 1.759 vs CBVault 6.522 s;
  pawn 1.037 vs 6.666 s; backward pawn ending 1.149 vs 7.006 s.
- 47605486024 and 47605486117: transition six-arm smoke/rich and 204
  independent full query/scope/occurrence vectors; rich native auto
  rook 169.43 ms vs CBVault 489.39; pawn 107.59 vs 498.87; broad passed,
  symmetry and early still slower. Existing summaries only.
- 47606101262 and 47606101323: combined source 219adda strict 8/8 and
  independent full occurrence/combined fixture qualified.
- 47614099105: repaired final source b654513 strict 8/8. 47614099308:
  completed smoke/rich combined, sidecar and durable mutation. Rich
  rook+Nf3 fused auto 207.911 ms vs separate auto 517.075, exact ordered
  endpoint digest. Metadata-selective rich tests only 2 candidate
  records and do not establish broad annotation-rich performance.
- 47614678170: shared semantic pin 28b6091 independent occurrence
  oracle PASS, 204 vectors, six arms, plus pinned shared material
  unit tests and native combined fixture. Exact receipt retained.
  Local adapter tests 13/13 and full native fixture pass.
- 47614099308 standard/scale and shared candidate strict 47614678123 /
  matched smoke 47614678225 were still active at the handoff checkpoint.
  Check exact run conclusion and artifact report.complete before
  acceptance. Do not interpret a queued or partial run as passed.

Full report, benchmark commands, qualification history and limitations:
docs/p3-native-material-experiment.md. Original evidence under
benchmarks/lmdb-qualification/evidence/p3-material*. The large original
million artifact retains its original member digests, while large raw
CBVault JSON remains on Actions (14-day artifact retention); retain
future aggregate reports and receipts before expiry.

## Acceptance checklist for P0

1. Keep one shared compiled board evaluator and one authoritative
   shared ReplayPlan; align the exact dependency across all packages.
   Recheck the final independently accepted CBVault reference.
2. Transfer only the native acceleration pieces not already integrated.
   Keep physical format unchanged. Apply proof/transition optimization
   conservatively under AND, OR, NOT, custom/FEN starts and branches.
3. Run normal cross-platform gates and independent fixture oracle on
   the actual consolidated revision. Add direct shared public-API tests
   for independent/simultaneous expressions, negative existential
   queries, differing windows, persistence, analysis, promotion,
   Chess960, EP, null and complete ordered occurrence identities.
4. Compare existing shared execution vs the optimized shared execution
   on identical files and verify full witnesses, counts and pages.
   Preserve count-free continuation, metadata ordering, opening
   statistics/cache and all earlier qualified native paths.
5. Record completed 1M / 3.41M results or explicit failure/limitation.
   Measure current combined shared implementation; do not relabel
   original P3 isolated timing as integrated shared-query latency.
6. Do not adopt additional material postings or a mandatory pawn index:
   optional 4-byte logical mask was only an in-memory proof experiment.
   It eliminates 78.9% for rich negative connected but zero for negative
   isolated; actual persisted footprint, mutation cost and end-to-end
   query speedup remain unqualified. Existing summary and mutation
   costs were measured, not incremental sidecar maintenance.
7. Keep ordered event, branch state, piece tracking, bounded history
   and conservative sequence pruning experimental until P0 and CBVault
   contributor agree the public temporal contract. No complete
   manoeuvre language or release claim.

The implementation and evidence are ready for engineering handoff.
This is not unconditional production acceptance: remaining hosted
runs, exact P0 integration and upstream contract/release decisions are
owned by P0. No release, merge, or changes to another agent worktree
performed.
