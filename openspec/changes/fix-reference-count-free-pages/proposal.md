# Fix indexed ID-order count-free page planning

## Why
The presence of exact-position postings must not force a metadata-only or partial-position page to materialize all matching rows when the ordered scanner can terminate after the page plus one lookahead match.

## What changes
- Select the existing ordered scanner for ID-ordered queries without an exact position predicate, independently of exact index coverage.
- Explain the page strategy separately from the aggregate strategy.
- Preserve exact-position posting traversal, sorted fallback, metadata intersections, query identity, offset cursors and exact counts.
- Qualify the patch against the accepted practical native revision without changing the application dependency.
