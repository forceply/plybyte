# P2 integration laboratory

Pinned P1 commit 726f0d198cf707511268f61cd1d84df10f720090 and P3 commit
0e34a094e417fde066b8ac1cc6f868f3722d2d82. CI prepares disposable checkouts;
it does not modify either agent's branch/worktree. P1's codec, tables and Store
read/write logic are reused. The small read-only extension is a proposal for
P1 review, not a production adapter. SQLite, DuckDB and LMDB request native
read-only opens; lock files may be touched by native engines. redb 2.6 has
read transactions but no native read-only open and is explicitly not a
read-only-format candidate at that revision. The wrapper rejects writes.
P1 benchmarks use identical CBVault mainline projections, matching unindexed
metadata scans, ordering, exact counts and page contents, and paired release
runs. They are not equivalent to optimized indexed SQLite/BBRB and cannot
satisfy the final 1.5x selection gate. P3's position/aggregate query is checked
against the P0 oracle, including pinned generations and stale index rejection.
