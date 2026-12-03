# Storage selection gates (proposed, not measured)

All candidates must pass exact semantic conformance, durable commit and recovery where writable, immutable read-only behavior where sealed, portability, resource bounds, license/provenance and maintainability review. Compare same canonical input and equivalent index configuration. No missing capability may be scored as a zero-duration success.

Screen writable SQLite (control), redb, LMDB, DuckDB; immutable packed/Arrow (control), Vortex, Lance, and read-only transactional projections. Index candidates include exact verified keys, adaptive occurrence postings, Roaring and optional Tantivy. Other candidates require explicit hypotheses. No physical selection is made here.

Proposed weighted geomean latency gates against optimized baseline:
- sealed: >=1.5x, metadata 25%, indexed position 25%, filtered aggregate 25%, random retrieval 15%, startup 10%;
- writable: >=1.25x, durable single edits 30%, mixed reads/writes 25%, batch 20%, multi-filter reads 25%.

Investigate any critical p95 regression above 10% beyond noise. Record total footprint (including sidecars), index build and peak scratch. Proposed sealed footprint <=1.25x baseline and build/peak disk <=1.5x unless an explicit tradeoff is approved. These are candidate decision hypotheses, not released performance guarantees. Separate durable commit from asynchronous acknowledgment. Pair release runs, label process-cold vs OS-cache-cold, retain raw samples and correctness digests. No destructive cache eviction. Independent external competitors must have normalized equivalent semantics and documented unsupported cases.

Select one or two backends only after evidence, migration cost and owner decision in an ADR. Keep unselected experiments independent; no custom WAL without compelling measured need.
