# Experimental coordinated native adoption handoff

Historical checkpoint: superseded for final isolated adoption evaluation by
[the fully qualified final candidate](coordinated-native-final-candidate.md).
The practical production baseline remains unchanged.

## Immutable candidate pins

- PlyByte: `0b248323c33f8c3ff938f0d5a8266e5fa826579c`.
- Common contracts: `48acb3c89a836d45ad837a50d68ad615d3a78baa`.
- CBVault: `c583219cf18f1baded31db904da9099889ac8fac`.
- Independent corrected/optimized material reference: CBVault `252ea14`.
- Qualified practical 0.2.0 implementation: `a289b03` (unchanged).
- Application additive explorer candidate: `a8017b2` (unchanged).

This is an experimental API candidate, not a production migration or
publication. Pins are exact source revisions; evidence-only commits do not
advance the candidate. Retain official LMDB 1.0.3, 4 KiB, Heed3, Board96,
moves2. Do not replace P7's dependency automatically.

## Native application contract

Use `plybyte::native_query` nominal types. Build an expression using
`Query::new(Expr<RecordAtom>)` and explicit eligibility and sort builders.
Use `ReadSnapshot::shared_query_page` for stable ID pages, and
`shared_record_witnesses` for explicit attributed evidence. Separate record
existentials and same-board Boolean expressions have different semantics.
Use `PageRequest::new(1..=1000)`, optional `with_total()`, and `after(cursor)`.
Cursors bind snapshot, query, sort and (for explorer) full target identity;
reject stale or mismatched cursors. CBVault sessions require immutable native
source files; do not equate their session identity to LMDB MVCC.

For explorer, call `ReadSnapshot::shared_opening_page(&query, &target, &request)`
with `ExactPosition::from_board(&board)`. Use metadata-only Boolean query
expressions, `Projection::Ids`, and explicit `Eligibility::Games` for playable
games. On PlyByte add `MetadataAtom::Number { field: NumberField::MainlinePlies,
min: Some(1), max: None }` when the application requires nonempty mainlines.
CBVault's adapter explicitly refuses exact mainline plies rather than
approximating a capped native move count. Empty-game exclusion must not be
silently omitted when migrating across engines.

ExplorerPage has exact aggregate `total`, continuation buckets
`BTreeMap<Option<u16>, ExplorerStats>`, bounded ranked `rows` and `page`.
Each row carries source-local ID, first mainline record-relative ply and
optional next moves2 word; None means terminal, not null move. Per-color
rating sums/counts exclude missing/zero ratings. Counts distinguish
White/Black wins, draws, both-lost, unfinished, and unscored. The strongest
sort uses twice the exact mean of available positive ratings, highest
individual rating then ascending ID; dates compare known year/month/day,
unknown components zero, completely missing dates last. All ranking ties
use ascending ID. Black/white rating and year sorts remain available.
Apply rating/year filters with explicit AND/OR, not hidden UI defaults.

The typed explorer searches the entire mainline (no legacy search-ply
cutoff). Full identity includes Chess960, active castling rook identities and
legal en passant. Do not equate this with a Polyglot-key filter or promise
legacy variant/ply-limit parity without an application comparison. Preserve
source IDs and map them explicitly; no database migration needed for the
experimental reader. If a future application request needs different
eligibility, identity or a bounded window, require an explicit contract and
capability rather than reinterpret the existing explorer.

The native index uses reversible exact keys; selective full-directory
postings provide first mainline hits. Missing directories are not empty
results: singleton-only keys and broad roots use native replay. Provisional
75% cutoff requires paired qualification. Existing Reference coverage
permits postings, Personal/Compact retain fallback. No mandatory new index.

## Current evidence and approval gates

- Shared material extraction and native correctness: 47614322116 (paired
  smoke/rich), 47614322123 (million). Independent PR16 corrected acceptance
  recorded by reviewer 17cf289; optimized licensed equivalence/performance
  remains independently owned.
- Integrated summary plus cache: 47616472795 passed both tiers (38 query
  workloads each) including full cached/uncached witness parity. Selected
  million 47616511655 passed at f14212d.
- Rank/rows: 47616871075 and 47617265796 passed both tiers; CBVault 47616805639
  passed all six jobs. Local PlyByte native preview 31/31 at 82b7de7.
- Indexed explorer at 0b24832: 47617705404 smoke passed; rich pending at
  time of this checkpoint. Same-snapshot smoke e4 date 17.616 vs 82.457 ms,
  e4 either 12.872 vs 46.338 ms, e4 both/year 11.051 vs 28.156 ms;
  e4 Nf6 0.578 vs 136.087 ms. Root stays replay. These are native timings.
- Final source qualification: correctness 47617705816 passed 8/8, paired
  47617705877 passed both tiers, convergence 47617705990 passed 5/5.
  Scale 47617705847 and indexed explorer 47617705404 remain independent
  gates. Tantivy 47617705880 and Reference page 47617705830 passed.
  P7 received the exact adoption handoff in issue #7 comment 7453068596.
- P3 47614099308 smoke/rich/standard passed; 3.41M still running at
  checkpoint. P3 flat material grammar, optional pawn sidecar and future
  temporal prototypes remain separate.

No broad publication gate is implied. The independently accepted practical
preview and application additive candidate remain available without taking
the breaking convergence. P7 should qualify the exact pin on the same
immutable application corpus and snapshots, compare all aggregate and row
digests, cursor behavior, source bytes, root and selective/deep latency,
then report acceptance or precise gaps. Do not upload private data to
public CI or change production pins.
