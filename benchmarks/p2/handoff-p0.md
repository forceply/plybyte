# P2 integration handoff (research only)

Recommended candidate for next integrated qualification: native read-only
LMDB, with independent persisted P3 index and compact metadata projection.
Retain native typed SQLite and optimized SQLite+idx controls; compact
native stores before final footprint measurement. No production selection.

Verified:
- All seven storage candidates screened; 1M native, 3.41M real physical
  and metadata, 10M repeated capacity (5.054 GB packed, 5.7 MiB peak
  process RSS), 100K native annotated compatibility, Windows v2 reader.
- P1/P3 fixed-index comparison passed all smoke full/timed digests.
  LMDB retrieval gains are attributable to storage; aggregate gains
  are attributable to independent indexes, not LMDB game payloads.
- CBVault direct mainline and OCGDB normalized exchange passed.
- Unix v2 lease, publication, recovery, isolated ENOSPC, compaction,
  explicit reclaim. Windows durable writer is unsupported, not silently
  approximated.
- Bounded top-k metadata sidecar is exact but slower for some deep
  queries; full-sort path remains a measured alternative. Vortex
  compact 3.41M metadata is attractive; earlier SQL text baseline
  was weaker, new prefix range baseline is stronger.

Outstanding gates: combined 1.5x weighted comparison against optimized
equivalent baseline including actual persistent index bytes and startup,
native Vortex Rust path, total memory/scratch at real scale, direct
Scid/AIX/BBRB tests, Windows publication, native raw annotation fidelity.
Optional v3 Zstd annotations passed the 100K rich benchmark, 9.44x
smaller with median/p95 latency +26%/+8%. Compacted indexed LMDB
remains above the footprint gate at rich (1.32x typed SQLite). Typed
SQLite wins the selective complex metadata case ~70x. Split LMDB + typed SQLite header-only projection passed at both tiers.
Rich split random game 4.68x faster, complex ID-first page essentially
identical to native SQLite, combined footprint 1.326x. A lean variant
removes redundant header payload and unused duplicate index, retaining
the same typed SQL predicates and independently verifying all metadata
fields. Lean CI passed both tiers, rich footprint 0.940x typed SQLite,
random retrieval 4.56x, combined metadata 2.00x, near-parity selective
complex query; startup slower by 32%. Direct bulk construction removes
the temporary redundant surrogate build; CI passed 25K/100K at
2.03x/2.91x construction speed, identical footprint and digests. P0 owns
co-located persisted position indexes and mixed-profile final selection.
P0's independent persistent index studies are authoritative for that
axis; do not sum isolated best ratios or rank incomplete workload arms.

See decision-shortlist.md, evidence/README.md, integration/README.md
and openspec tasks for exact provenance and reproducibility. Do not
merge to main or migrate private consumers before owner approval.


## Latest consolidation guidance

P0 dd64b0d unified LMDB mixed-profile results favor prioritizing
a single authoritative engine. Keep lean SQL as a measured rebuildable
metadata alternative only if selective-query requirements justify it.
No production split publisher should be committed before that decision.
Scale Vortex remains attractive (33.58 MB vs SQLite 789.29 MB metadata,
complex 6.61 vs 135.23 ms), but SQLite wins corrected prefix text
(11.55 vs 33.16 ms) and player-site (2.18 vs 9.34 ms).
See direct-rich and scale-metadata-topk evidence. The independent
native scale job passed; the overall workflow had a cancelled macOS job.

Native Vortex 0.95.0 has an upstream Rust 1.95 MSRV, above the
shared core's 1.88 floor. A standalone research executable under
benchmarks/p2/native-vortex is submitted for CI-only compilation.
It tests native predicate pushdown and bounded exact rank against
the same immutable metadata files and independent oracle as the
Python comparison; no native writer or full reference-store claim.
No change to the core toolchain or production dependencies.
