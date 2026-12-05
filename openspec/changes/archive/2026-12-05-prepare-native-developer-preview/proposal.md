# Prepare the independent native developer preview

## Why
Qualification supports the single official LMDB 1.0.x architecture.
Deliver a usable native database without waiting for experimental public
CBVault convergence. Keep historical storage experiments out of the
default production dependency graph.

## Scope
Promote qualified native storage, record codec, query planner and editing
implementation incrementally into a native package. Expose Rust creation,
opening, borrowed and owned reads, transactions, import/export,
exact/advanced search, aggregation, cancellation and verification.
Use the same authoritative implementation in CLI/Python/JS. Retain
experimental format ID; no stable publication or downstream migration.
