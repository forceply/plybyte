## Architecture decisions

Accept the four-layer GigaChess / ChessDB / CBVault and PlyByte / application
boundary. Retain official LMDB 1.0.3, Heed3, 4 KiB, Board96, moves2, native
execution and zero mandatory annotation index. Keep CBVault import optional.

A focused ChessDB 0.2 candidate shall repair extensibility, nominal identity,
capabilities and diagnostics before downstream publication. Reuse GigaChess
move facts, add requested double-check facts and verify a small static
session contract. Do not force a trait into backend-specific operations.
Cursor v2 must have canonical bounded encoding and explicit version-1
handling; TLV is a proposed solution, not an unconditional requirement.
Short circuit annotation payload evaluation only when structural validation,
unknown/error policy and cancellation remain correct.

Audit GameId, snapshot, RecordKind and PartialDate semantic identity before
re-exporting common types. Preserve physical storage/JSON encodings and
differentiate backend identity or generation where needed. Hide benchmark
controls behind an explicit research feature rather than breaking evidence
reproducibility.

Public dependencies should allow compatible patch upgrades while locked
CI and application revisions retain exact tested resolution. Do not claim
patch compatibility without a verified common-type and semantic consumer
gate. Keep coupled sibling packages on exact versions.

Use directly publishable workspace manifests, canonical package names,
accurate MSRV, license and README, pre-generated FFI bindings and an honest
native link identity. Keep the index implementation separate initially
unless evidence justifies folding it into native. Do not reintroduce
alternate engine research.

Separate the Rust + CLI release from the language-binding release.
The existing research wrappers are not a public compatibility promise.
Release only from owner-accepted, fully qualified revisions. Do not
modify immutable registry versions or tags.
