## ADDED Requirements
### Requirement: Exact borrowed two-name metadata scan
A native ID-ordered query with precisely two OR-ed `White` and `Black` `Contains` predicates with the identical needle SHALL use the canonical compiled text matcher with authoritative borrowed dictionary facts when no supplemental undecodable text may override those facts. It SHALL preserve record-kind eligibility, ordered IDs, exact totals, query-bound cursor and cancellation, and SHALL fail on malformed requested names or header identity.
#### Scenario: Unicode, missing and mixed eligibility
- **WHEN** a matching name contains composed/decomposed accented text, non-Latin text, or one name is missing and the other matches
- **THEN** results SHALL equal canonical owned-header evaluation for all supported eligibility scopes
#### Scenario: Uncertain text or nonmatching shape
- **WHEN** supplemental uncertainty, other predicates, different needles/match modes or non-ID sort is present
- **THEN** canonical evaluation SHALL remain authoritative
