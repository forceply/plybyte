# Direct ChessBase logical conversion (development)

Issue #11 replaces the PGN serialization/parsing intermediate with one
cancellable native move-tree traversal, original initial Board, resolved
native metadata and a second selective annotation-topology pass. The old
annotated PGN projection function is removed. Explicit PGN output remains
the shared serializer's responsibility.

CBVault 0.5.1 candidate e2106f6355895f8d6dea5d75c926db8a87d226f1 is required;
GigaChess 0.4.1 and ChessDB 0.2.0 are unchanged. NativeRecord carries a
PlayableRecord plus NativeCoverage. NativeCatalogue counts all physical
slots by kind. Selection remains explicit; guiding text and inactive
records cannot become playable games. ChessBaseImportReport reports
coverage for the durable committed prefix even on a later failure.

Preserve direct move words, canonical branch paths, before/after text,
numeric NAGs, source slot and game IDs, stored name components, native
result/ECO codes, and the actual decoded start board. Record-level text
is explicitly projected to initial comments. NAG roles and language
labels are not represented in the stored logical schema. Unsupported
items and unresolved attachments are counted; metadata coverage is always
marked incomplete, not a lossless claim. Unknown native payloads remain
available through CBVault's raw visitor. No physical storage-format change.

Bounds: at most 1,000,000 retained move words and annotation items per
record, 16 MiB variation path accounting and 64 MiB retained annotation
allocation accounting; native decoders apply their own framing limits.
These are limits on retained logical material, not a universal process RSS
guarantee. Source must remain immutable throughout inspection/import.
No source writes. No silent success after cancellation or malformed input.

Qualification: independent synthetic classic and modern fixtures verify
nested/sibling move identity, attachment order, unsupported graphics,
unresolved indices, committed-prefix cancellation, unchanged source files,
custom starts and null moves. All new cross-platform and registry
rehearsals must succeed before publication. Real-corpus performance,
Chess960/underpromotion corpus coverage and native metadata completeness
remain explicit acceptance items.
