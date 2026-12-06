## Decisions
Integrate P6's direct-workspace source 2a168361bef014905df1f9fe667d943ee2bd620f.
The production native crate uses ChessDB 0.2 development
06b34e0605ed675696d503db1a7aa21e497fbc6e, GigaChess 0.4.0 temporarily.
GameId, Snapshot, RecordKind and Eligibility are direct re-exports of the
canonical types. Rename the unrelated former Snapshot trait to
StorageSnapshot. Common RecordKind ordinal preserves native bincode
encoding (NonPlayable before Inactive). Keep stored optional-year dates
and stored scores with Unknown separate from validated query facts.

Remove shared dialog adapters and duplicate move-effect structures. Shared
record selection and evidence use the existing qualified native execution
with explicit operation-specific capabilities. The internal QueryCancel
trait is statically dispatched: caller cancellation is combined with the
native lease cancellation before I/O and throughout scan, replay, topology
and annotation evaluation. Do not silently drop one cancellation source.
Annotation payload and topology diagnostics count distinct records.

Native stored ECO can come from a verified stored structured code or a
valid PGN textual ECO; absent subcode remains unknown. Use stored name
parts only. Source-reported full moves and exact plies remain distinct.
Zero Elo is missing. Analysis title/author and guiding-text fields remain
unsupported until the backend can establish correct portable facts.

Remaining: remove old public native Filter/Position/Criteria interfaces
from the facade, migrate CLI and benchmark harnesses, qualify optimized
indexed paths under canonical API. Existing native research implementations
are not new compatibility contracts and must not escape into final default
facade. Optional CBVault import still pins the earlier 0.5 candidate and
therefore pulls ChessDB 0.1 for that temporary importer only; no paired
nominal query interoperability claim. Update to final CBVault and GigaChess
sources in coordination, restore exact downstream CI and require one common
type identity before any release.
