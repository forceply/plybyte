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

### Requirement: Separate optimized search paths
The public logical planner SHALL preserve direct exact-state postings, arbitrary
fragment/material patterns, and temporal branch-local patterns as distinct
execution routes sharing GigaChess semantics.

#### Scenario: Exact query performance
- **WHEN** a caller asks for exact state identity without temporal constraints
- **THEN** the planner uses the exact-state index rather than the general fragment matcher
- **AND** matching identity includes variant, turn, castling rights and legal en-passant state.

### Requirement: Marginal summary qualification
Additional advanced-search acceleration SHALL be selected from measured
incremental bytes per game, pruning, import time and durable mutation costs.

#### Scenario: Summary ablation
- **WHEN** the same verified games are imported with no advanced summaries or with proposed conservative summaries
- **THEN** compacted physical bytes and native structural overhead are measured separately from the existing singleton index
- **AND** piece-square, material, pawn, terminal-state and move-range or block summary alternatives are screened without requiring a persistent index for every predicate
- **AND** each prune decision is checked against independent exact membership and occurrence evidence.

### Requirement: Three-arm competitive qualification
CBVault 0.4.0 native search, PlyByte direct moves2 replay without summaries and
PlyByte optimized summary-based replay SHALL be measured as distinct arms.

#### Scenario: Equivalent comparisons
- **WHEN** the three arms return equivalent ordered memberships and counted pages
- **THEN** identical corpus, worker count, semantics, scope and result requirements are used
- **AND** build time, replay work, pruning, cold and warm timings, output materialization and persistent marginal bytes are separately reported
- **AND** slower workloads are investigated instead of excluding them from the competitive assessment.

### Requirement: Consistent GigaChess dependency
All production-bound components SHALL use a single compatible GigaChess
revision and independently verify null-move fullmove progression, Board96,
moves2, custom starts and variant replay after dependency upgrades.

#### Scenario: Released CBVault baseline
- **WHEN** CBVault 0.4.0 is published
- **THEN** release tree identity, crate checksums, embedded VCS revisions and packaged source files are verified against the immutable preparation revision
- **AND** previously measured historical corpus identities are retained unchanged.
