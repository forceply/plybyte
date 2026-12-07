## Why
PlyBridge M2 is blocked by the annotated PGN round trip in the native importer.

## What Changes
Build canonical playable records directly from native moves, original board, metadata and resolved annotation facts. Return coverage and physical catalogue accounting, including committed prefix receipts. Remove the obsolete PGN-based adapter.

## Capabilities
### New Capabilities
- `direct-chessbase-records`: direct native playable projection with explicit coverage.

### Modified Capabilities
None.

## Impact
Breaking unreleased 0.3 API; CBVault 0.5.1 required; no physical format change.
