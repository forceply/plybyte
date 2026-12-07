# Semantic contract v1 (initial integration milestone)

This is a pre-1.0 integration contract; breaking changes require an explicit version bump, migration note and coordinated review.

- Game and entity IDs are source-local u64, never recycled; source identity plus generation scopes snapshots. A successful durable commit advances generation atomically. Existing readers retain their old generation. Deletions do not recycle IDs. The insertion input ID is ignored.
- Move words use GigaChess canonical u16 king-to-rook castling (including Chess960); serialize words little-endian. Board96 uses the upstream versioned encoder, never raw struct memory. Legal setup positions use Board96 or validated FEN. No second move generator.
- Unknown values use None, not zero, and dates may be partial; unfinished is distinct from unknown. Arbitrary Unicode tags, comments, NAGs and ordered alternatives are preserved. A variation replaces its node's move from the preceding board; variation path is pairs of zero-based node index and alternative index. Ply is absolute from setup, root ply 0. Terminal hit has no next move.
- Exact position equivalence compares actual piece placement, side to move, variant, castling rights including rook squares, and legal en-passant availability; clocks do not participate. Hashes are candidates, never equality proof. Partial masks require all required bits and none of forbidden bits; optional turn. Color 0 white/1 black; role 0 pawn, 1 knight, 2 bishop, 3 rook, 4 queen, 5 king. Unknown discriminants are invalid.
- All occurrences versus first per game is explicit; traverse mainline before alternatives in deterministic node/alternative order. Return one row per game, with matching plies and next moves. Opening stats count selected occurrences including terminal bucket; rating sum/count includes each known player rating, no implicit zero. Exact totals cannot be candidate counts or samples.
- Text matching initially uses Unicode lowercase (not locale-sensitive collation, normalization or accent folding). Unknown text/date/Elo does not satisfy a positive predicate. Boolean NOT is ordinary two-valued negation. Sort unknown values last in either direction and tie-break ascending GameId. Cursor is opaque and bound to snapshot AND query; invalid or expired cursors fail, never silently restart. Page limit must be positive.
- Cancellation is typed, never silent partial success; streaming callbacks may have consumed a prefix before cancellation/error. Resource policies bound memory and worker use. Explicit capability discovery; unavailable functionality fails rather than approximates.
- Transactions are atomic, durable only if declared; rollback/drop does not publish writes. Seal publishes validated immutable generations atomically; read-only access never modifies a source. Index generations must match data or use a correct fallback. Import/export and integrity checks report malformed/unsupported data; lossless canonical format encoding beyond logical schema is not frozen yet.

Null move 0xffff is the upstream pass representation, legal only where GigaChess permits it. Other invalid promotion bits are rejected. Oracle variation depth is bounded to 128 levels.

The reference memory adapter is non-durable and test-only. Its CanonicalV1 JSON Lines implementation is a provisional test codec, not a selected disk format or final interchange wire encoding. Physical fault injection must exercise each actual storage candidate.

## Phase II clarifications (no mandatory trait changes)

- Explicit Chess960 flag disambiguates FEN when castling rights alone cannot express the variant. Board96 validation is authoritative. Invalid partial date components and zero known ratings are rejected by the shared validation helper; unknown components remain None.
- PGN reader/writer normalizes UTF-8 tags, comments, NAGs, nested variations, setup and moves using GigaChess. PGN cannot preserve GameId, entity IDs or an unknown result without extensions. Entity IDs and unknown result are explicitly rejected for export; arbitrary source-specific annotations beyond the logical model are not certified. Parsing requires a terminal result and caps tokens, game bytes and variation depth.
- Stream order for shared canonical fixtures and snapshot conformance is ascending GameId. Query result counts count distinct game rows, not occurrences; opening aggregation uses selected occurrences. Optional total may be absent or exact, never approximate.
- Benchmark-only JSONL transport uses sorted positive IDs, deterministic serde field order and BTreeMap tags; full production exchange wire format remains provisional. See benchmarks/integrated-protocol-v1.md.

## Native annotated compatibility projection

The optional CBVault bridge directly constructs logical records from native
mainline and variation words, an original Board96 start, typed metadata and
resolved annotation payloads. NativeRecordReader and stream_playable_records
return explicit coverage rather than using an intermediate PGN. Physical
catalogue counts and committed-prefix receipts remain separate. Text before
and after moves and numeric symbols are projected directly; record-level text
is relocated to initial comments, language labels and symbol roles are not
stored, and unsupported or unresolved native payloads are counted. This is
not a lossless ChessBase codec. See docs/direct-chessbase-conversion.md.
