# P2 integration laboratory

The latest native read/compaction comparison pins P1
5b5448a5a3adcc73186a58b0a4ff7714a76f72e7. The fixed-index and original
composition experiments pin P1 6dd1d03191881359d72089db5f0df29641976177
and P3 40e6d2a6077513fbcd7c03656173a6cb360c7d3c. Actual revisions are
recorded in CI environment.txt; earlier evidence retains original pins.
CI prepares disposable checkouts, not agent worktrees. No duplicate
engine implementation. Dependencies are inserted explicitly under
dev-dependencies and the generated TOML is checked before Cargo builds.

The native P1 read-only adapter rejects writes; SQLite, DuckDB and LMDB
request native read-only opens. Native lock files may change; redb 2.6
has no native read-only open. Compaction uses P1 native backup/reclaim
on exclusive fresh scratch databases. Actual closed footprint and
retained scratch footprint are distinct; all logical records and timed
result digests must agree before ranking. Typed SQLite SQL predicates
are verified against every matching source ID, and common ordering
is reapplied when necessary. The SQL native path currently returns
all matched IDs, not a bounded native SQL page API; the benchmark
includes that limitation. Index-only composition and fixed-index
storage experiments verify independent P0 full and timed digests.
No complete 1.5x gate claim; see decision-shortlist.md.

Runs 47207031688 and 47208057613 failed at build: a new example table
at the end of Cargo.toml swallowed dependency declarations appended
by prepare.py. Fixed by inserting into dev-dependencies and checking
with Python tomllib and cargo metadata. Existing successful evidence
from 47205831947 is unaffected. The new compaction/native SQL run
must pass fresh CI before use.
