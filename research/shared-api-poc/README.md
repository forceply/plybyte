# Historical shared-query prototype (frozen)

The authoritative implementation is now https://github.com/itshak/chessdb,
published as chessdb 0.1.0. Do not develop new predicates or consume this
prototype as a live dependency. This directory is retained exclusively
for reproducibility of historical experiments and archived benchmark
receipts. Current native manifests use registry ChessDB 0.1.0.

--- Original research documentation ---

# Native shared type proof of concept (unpublished)

This is an isolated experiment, not a wrapper library or a production
dependency. The neutral crate contains actual source-derived CBVault v0.4.0
query definitions, search options, generic membership result and an optional
static trait. prepare.py modifies only two disposable source trees.
CBVault's native query/replay/scan code is not replaced; source-provenance
assertion checks the extracted fragment definitions. The existing P3
compiler consumes the same borrowed PositionQuery and retains scalar
settings/masks instead of cloning board vectors. The cross-library example
checks nominal type and pointer identity, plus exact variation hit equality.

Pinned CBVault: 09326bbcd8232ac766ff0d5530d38267db956930 (tree
ca0b7d7e60680f13d68ad1a01a30d758b287f609); P0 input 5e40acd.
Local before/after builds: Rust 1.97.1 release optimization, LTO disabled,
8 codegen units, same cached CBVault lock dependency versions and hardware.
The generated 25k synthetic collection has four short opening lines; it is
not a representative annotated corpus. The paired rerun uses three rounds,
seven samples/arm/round, six cases, 1 and 4 workers, 756 timed calls.
Original native direct, extracted native direct and extracted static
generic call use identical ordered results and scan/replay counters.
One four-worker queenside and the negative control show slower extracted
direct medians; the first screen also showed four-worker variance. Do not
claim zero runtime regression from this shared server. Static trait
monomorphization and no extra record/query cloning follow from code;
zero measurable overhead across all native workloads still requires CI.
The first screen mislabeled Pc4 (8,500 matches) as rare; the paired screen
uses a distinct Pc4 Pg3 case (250 matches). Both raw reports preserved.

The hosted workflow compares release-profile builds using the verified
public annotated corpus, with original/modified native APIs and optional
static dispatch. The proof concerns shared position predicates and result
shape, not complete metadata queries or full shared database traits.
A real CBVault GameDataQuery owns the shared PositionQuery; the PlyByte
matcher accepts a reference to that exact object. Native LMDB integration,
full query-type convergence and full borrowed record trait compatibility
remain incremental engineering after owner review.
