# Public native query compatibility

The canonical common library is the published [ChessDB](https://github.com/itshak/chessdb)
crate. Pin chessdb 0.1.0 and gigachess 0.4.0 for the 0.3.0 preview.
See [the shared search extension policy](https://github.com/itshak/chessdb/blob/92cba1388f4c5f1b94a3c05b7eab4b7b56cccbbf/docs/search-extension-policy.md)
for the reviewed contributor roadmap and additive compatibility rules.

The public re-export plybyte::native_query remains supported, with the
same types as chessdb::query and the CBVault native contracts re-export.
Existing queries, their capability checks, attributed witnesses, snapshot
and cursor semantics are preserved. The historical research crate is not
an active dependency. New pages extend the common typed model; neither
backend creates its own new predicate language. Unsupported facts do not
become negative matches. New typed predicates must have a capability gate,
canonical cursor binding and independent native oracle in both consumers.
Do not add required public fields or trait methods. See the shared policy
for exhaustive type boundaries and new opt-in evidence interfaces.

The initial preview does not promise full future search page coverage,
stable native storage formats, or a frozen complete language API.
No further common API redesign is needed for current qualified features.
A new compatible ChessDB version may be needed for new logical predicates.
