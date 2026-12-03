# Qualify and optimize LMDB chess storage

## Why
Consolidation experiments favor a single LMDB foundation, but the existing
heed build is not an official LMDB release. Cross-platform physical interchange,
durability, size and maintenance must be established before selecting a format.

## Scope
Compare official 0.9 and 1.0, exact native provenance, typed bindings and raw
control, binary exchange, native page sizes, chess record/posting layouts,
sealed lifecycle, compression, query and transactional indexing, fault and
resource tests, distribution feasibility and licensing. Reuse GigaChess,
CBVault canonical fixtures and P0/P1/P2/P3 evidence. No second transaction
manager; no production API/extension freeze or migration. Do not redistribute
transient lock files or private data.

## Verification
Public hosted CI with pinned source and fixtures. Raw results and independent
semantic parity required. Cross-platform jobs record failed opens, process
terminations and incomplete cells explicitly. No conclusion based solely on
a green job or synthetic microbenchmark. See benchmarks/lmdb-qualification.
