## Why
The independent architecture review and owner decision require one current
native public API before 1.0, not a growing compatibility surface.
Integrate the qualified directly publishable workspace with ChessDB 0.2.

## What Changes
- Adopt common nominal game, snapshot, record kind and eligibility identities.
- Remove the obsolete common dialog query adapter and duplicate metadata page.
- Implement the static QuerySession contract with scoped cancellation.
- Support canonical rating relations, ECO intervals, stored name components
  and reported move count; preserve missing/unknown semantics.
- Consolidate remaining native public search routes and research controls.
- Requalify exact final upstream sources and direct package distribution.

## Capabilities
### New Capabilities
- `canonical-native-query-api`: canonical typed native session and identities.

### Modified Capabilities
None until coordinated final acceptance.

## Impact
Breaking experimental 0.3 API; no backward-compatibility shims. No change
to the accepted physical storage layout or LMDB selection. No publication.
