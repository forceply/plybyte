# Experimental Tantivy position candidate
This standalone workspace pins Tantivy 0.22.1, its dependency lock and the shared PlyByte chess contracts. It does not add a dependency to the production workspace.

One document per game contains distinct complete 40-byte semantic position keys as multivalued indexed bytes and its stable 64-bit game ID as a fast field. All variations and terminal positions are indexed. A term query finds candidate documents, reads the game IDs, deduplicates and orders them, then the shared GigaChess candidate replay reconstructs exact occurrences, filters and ordering. Both the physical reopen fixture and the shared exact semantic suite are compared with the independent oracle. A snapshot identity sidecar prevents accidental mismatched-source open; this experimental sidecar is not an atomic generation publication protocol.

Scope: exact-position candidate search and complete verified rows only. No direct next-move posting, metadata pushdown, bounded page retrieval, partial-pattern support, persistent aggregate cache or durable cross-store publication. DocSetCollector materializes all candidates and cannot be cancelled during the native search itself. Cancellation is checked before/after search and during extraction/replay. The example is a comparative screen, not a production adapter.

Reproduce:
```sh
CARGO_TARGET_DIR=target cargo test --manifest-path research/tantivy-position/Cargo.toml --release --locked
CARGO_TARGET_DIR=target cargo build --manifest-path research/tantivy-position/Cargo.toml --release --locked
zstd -dc /path/to/realistic-25000.pgn.zst | target/release/plybyte-tantivy-position-screen /path/to/owned/scratch
```
The input is capped at 25,000 games. Scratch index is removed on normal completion. No proprietary inputs or raw corpus records are published. Dedicated public CI exercises the separate workspace using the shared Rust 1.88 baseline.
