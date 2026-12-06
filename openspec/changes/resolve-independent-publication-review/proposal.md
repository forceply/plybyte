## Why
An independent architecture review of the exact published GigaChess and
ChessDB and the CBVault/PlyByte release candidates identified six groups
of issues that should be addressed before the first downstream releases.
The established LMDB and chess-core direction is not reopened.

## What Changes
- Consolidate an extensible common API, native identities and capabilities.
- Make the ordinary native Rust workspace directly publishable.
- Correct semantic, capability and diagnostic defects and qualify both
  backends against independent fixtures.
- Defer public Python/npm distributions until a production-quality
  versioned binding surface is qualified.
- Preserve all accepted source pins, benchmark evidence and owner approval gates.

## Capabilities
### New Capabilities
- `reviewed-publication-boundary`: honest public APIs, direct package archives
  and coordinated qualification.

### Modified Capabilities
None until the individual implementation changes are qualified.

## Impact
The previous release candidates remain frozen. A new experimental lineage
is required before any publication. Published versions remain immutable.
