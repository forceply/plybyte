<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/plybyte/8ddcddbf103b74228021ad164eac1a8b102064ff/assets/logo.png" width="220" alt="PlyByte logo — compact binary chess encoding" />
</p>

# plybyte

Public native chess database facade for transactional editing, immutable reference use and exact/advanced search. Optional cbvault feature enables ChessBase import. Use the native CLI for data-management tasks. Keep canonical JSONL backups.

Experimental 0.3 API and physical database format: no pre-1.0 compatibility promise. See the [repository](https://github.com/forceply/plybyte) for usage and qualification evidence.

## Native typed queries

Use `plybyte::query` (the canonical ChessDB types) and
`query::QuerySession` on a scoped `ReadSnapshot`. Construct `Query` and
`PageRequest`, request exact counts only when needed, and collect attributed
record witnesses separately. The default facade has no former Filter,
PositionQuery, advanced dialog vocabulary, or replay-control methods.
The explicit non-default research feature enables the historical oracle
and benchmark interfaces only for qualification; they are not consumer
APIs or a backward-compatibility promise.
