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
