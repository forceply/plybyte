# Integration roadmap

P0 owns core, facade, conformance, CI, workload definitions and versioned contracts. P1 owns transactional experiments in separate crates (SQLite baseline; redb/LMDB/DuckDB candidates), P2 immutable experiments (packed/Arrow baseline, Vortex/Lance candidates), P3 indexes (adaptive postings, Roaring and other independently measured indexes). Start from the P0 milestone; keep candidate dependencies in separate crates; do not edit core or shared workflows without coordination. Submit core API changes as explicit contract proposals. Features reserved in facade are not advertised capabilities.

Compare storage without indexes or with equivalent indexes, then compare indexes independently. Hard gates: exact conformance, durability, portable read-only semantics, bounded memory and reviewed licensing. Screen smoke 25k; promote viable candidates to standard and scale. Selection ADR only after paired evidence and owner approval. No incumbent format replacement or destructive migration.

Private consumers use pinned public Git revisions or released crates and lockfiles; app adapters map errors/DTOs and source identity without adding runtime authority. Run private integration locally on authorized infrastructure, never public CI. No private dependency in public project. Preserve existing formats until migration/rollback and owner acceptance.

Package family: crates.io plybyte (Rust authority), PyPI plybyte via PyO3/maturin, npm plybyte via NAPI-RS, future read-only WASM subset. Require exact semantic/version parity, explicit unsupported capabilities, cross-platform wheels/binaries, native ABI and cancellation/error mapping; no placeholder publishing. Bindings after stabilization.
