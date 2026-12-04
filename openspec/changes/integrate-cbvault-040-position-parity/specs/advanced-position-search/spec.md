## ADDED Requirements

### Requirement: Canonical fragment and temporal semantics
PlyByte SHALL support the applicable canonical CBVault 0.4.0 position-search
features with independent oracle verification.

#### Scenario: Compound fragments and mirror orientations
- **WHEN** required, alternative and excluded piece or colour-joker constraints are supplied
- **THEN** every required, at least one alternative if supplied, and no excluded constraint holds in one allowed orientation
- **AND** horizontal flips ranks and colours, vertical flips files, both enable the four orientations
- **AND** invalid empty/conflicting Look for boards are rejected, and sacrifice is explicitly unsupported.

#### Scenario: Move window and persistence
- **WHEN** first, last and length are supplied
- **THEN** the bounded inclusive window counts initial and final positions with FEN or relative labels and advances only after Black moves including null moves
- **AND** a qualifying run stays within the window and one branch, can switch enabled mirror orientations, and never inherits unrelated sibling state.

#### Scenario: Playable scope and composition
- **WHEN** games, analysis or both are selected and combined with applicable metadata or final-board predicates
- **THEN** the typed record kind, unknown metadata, canonical fragment and final mainline semantics are preserved
- **AND** deleted records and guiding texts are not silently treated as playable games.

### Requirement: Shared query execution on native snapshots
Writable and sealed profiles SHALL use one logical predicate/replay implementation
and one authoritative native transaction boundary.

#### Scenario: Changed game and conservative summaries
- **WHEN** a game start or tree changes
- **THEN** all affected exact postings, advanced search summaries, metadata and cached aggregates commit atomically with the game
- **AND** an unchanged tree is not rewritten for a text or annotation-only edit
- **AND** pruning cannot discard a valid match; missing or invalid summaries cause explicit correct fallback or error.

#### Scenario: Query scope and cancellation
- **WHEN** a query uses counts, pages, occurrences or applicable opening statistics
- **THEN** the result reflects one pinned generation and stable canonical ordering
- **AND** cancellation never masquerades as a complete count or result
- **AND** the same request is verified after edit, read-only reopen and compaction.

### Requirement: Pinned competitive baseline
The comparison SHALL pin the exact CBVault revision, native fixture hashes,
source-ID mapping, applicable operation semantics and GigaChess version.

#### Scenario: Comparable performance
- **WHEN** the baseline and candidate return IDs, counts or counted pages
- **THEN** independent oracle membership and complete ordered digests agree on equivalent data and scope
- **AND** warm and cold measurements, native query and end-to-end time, build and physical footprint are separately reported
- **AND** features without equivalent CBVault results are reported independently, not assigned invented comparative ratios.
