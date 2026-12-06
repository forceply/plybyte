# Consolidated shared native convergence (experimental only)

Reconcile the existing 667611c shared-type experiment with a289b03,
the current independent practical native implementation. The six merge
conflicts preserve native P3 touch pruning, exact predicate accounting,
all public receipt/variation APIs, and official LMDB/Heed dependencies.
Use the exact existing shared foundation pin and CBVault experiment pin;
retain both benchmark CLI modes. Resolve independent lockfiles without
upgrading the qualified production workspace dependency graph.

Expose the existing portable native query directly on ReadSnapshot only
in this experimental branch. Its regression compares complete occurrence
identities against the ordinary native fragment API. Keep the experimental
drafts separate from practical 0.2, and require paired qualification
against the actual consolidated source rather than an obsolete planner.
No API/format freeze, publication, CBVault breaking merge or adoption.

## Focused regression closure

The completed 47595553619 comparison showed an apparent 1.641x
slowdown for a 0-result analysis-only counted page at four workers,
yet all query counters were zero. Its full-ID sibling was faster;
the absolute median difference was 135 us, with a 1.36 ms outlier.
That is worker startup/measurement overhead, not evidence of a
slower shared matcher. The shared experiment now exposes the
already-proved empty game-only scope condition before starting
parallel workers; cancellation, predicate validation, exact ID-range
occurrence digests and sealed generation checks remain. Typed
fact-bearing databases always take the ordinary path.

The focused paired screen repeats eight previously slow/control cases
21 times for each full/count page, retaining individual samples,
independent occurrence identities and identical replay counters.
This is not a new storage research phase or a change to the accepted
practical source. Nonempty regressions must be judged from repeatable
absolute and relative costs, not isolated timing outliers. Full
previous matrix and compatibility evidence remain authoritative;
no broad adoption while regressions are unresolved.
