# Coordinated native query implementation checkpoint

Internal 0.2.0 qualification 47600802880 passed 14/14 and 21 files
hash-verified (integration 4ed9b9e, manifest docs/internal-preview-0.2.0.json).
Native baseline a289b03, version-aligned 3b1e802; no publication.

New change coordinate-native-api-maturity builds on 137c59a, preserving
PR14/PR5 lineage and PR15 independent optimization. Shared foundation
revision 4b6b4620c847073fd7451fe39b0e0ab4b89f9c51 (unpublished
chessdb-core-poc) passes shared-contract CI 47604340812 across Linux,
macOS and Windows. New query.rs uses a typed record expression,
typed board expression and explicit existential temporal clause.
Missing comparisons produce Unknown; only Yes selects. Missing/Present
are explicit. Unsupported fields and invalid expressions preflight all
leaves, including short-circuited ones. Needed undecodable values
are errors. Native errors remain distinct from portable contract errors.
No speculative sequence or repertoire DSL.

PlyByte b45196e exposes shared_metadata_page, shared capabilities,
public BorrowedRecords and BorrowedVariations implementations on
ReadSnapshot. Native header-table scan, no body decode, exact count
or bounded top-(limit+1) sorted IDs; ID count-free early stop.
CBVault 7403499 on experiment/p0-native-query-maturity extends PR14
with MetadataSession over the same nominal types, bounded native
header windows and folded name caches; immutable session-local
cursor, no MVCC or external modification detection. Event/site are
distinct. Exact MainlinePlies unsupported on CBVault rather than
silently substituting native stored moves. A nonnegative 2CBH entity
slot absent from decoded cache is undecodable, not proved missing.
Classic absent name follows the existing fixed-layout namebase's
blank/deleted convention. Need independent fixtures for malformed
slots and first-only names, native entity presence fidelity.

New cross-library consumer pins CBVault 7403499 and the same shared
foundation without a wrapper or conversion. A public CI pair imports
the same 25k/rich 100k 2CBH corpus, verifies a strictly ordered
one-to-one source-record map, then compares eleven metadata
queries' full ordered memberships, exact counts and first/next pages.
Record first-page latency samples, not a no-regression claim.
Native metadata plans are initial conservative header-only paths;
currently no generalized secondary-index pushdown or entity-set
Boolean compilation, and count-free later pages still rescan prefixes.
These are concrete optimization follow-ups after semantic gates.
Existing optimized practical paths remain unchanged.

PR16 acceptance agent handoff 0bb4d0e (CBVault
docs/material-search-acceptance.md) identifies corrected geometry and
proposed extraction boundaries, but licensed independent final receipt
is still pending. Do not extract material matcher yet. P3 owns native
pruning; P0 owns shared contracts. Next implement one replay
evaluating compiled existential clauses, real per-clause witnesses,
simultaneous material/fragment conditions, and temporal branch
checkpoints; backend capability preflight until supported. Exact
position identity, full metadata field coverage, terminal conditions,
cross-backend borrowed variations and native planned performance
qualification remain incomplete. P7 dependency unchanged.
