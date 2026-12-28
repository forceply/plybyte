# PlyByte native release

The initial 0.3.0 distribution is six Rust crates (`plybyte-core`, `plybyte-lmdb-sys`, `plybyte-heed3`, `plybyte-index`, `plybyte-native`, `plybyte`) and six native CLI builds (Linux, macOS, Windows on x64 and ARM64). Python and npm bindings are deferred and are not publication targets.

## Rehearsal

The development workspace is the release source. All runtime dependencies are published on crates.io: `gigachess = 0.6.0`, `chessdb = 0.5.0`, `chessdb-exec = 0.5.0`, `chessdb-conformance = 0.5.0`, PgnVault core and driver `=0.3.0`, and optional `cbvault = 0.9.1`. With the exact `Cargo.lock` committed and zero Git or patch overrides, run the manual **Registry-only native release preparation** workflow (`release-prepare.yml`) on the intended release revision. It packages all six crates directly, builds and tests unpacked archive consumers (ABI, canonical native, clean-slate `.pbyte` portfolio profile, and research compatibility tests) against Rust 1.89.0, tests the installed native CLI across `compact`, `balanced`, and `extended`, verifies `pg_mdb` symbol isolation, `links = "pg_mdb"` conflict guards, `links = "lmdb"` coexistence, dual-LMDB (`1.0.3` + `0.9.70`) coexistence in both link orders, and default-feature clean-API compile-fail checks, and prepares native CLI ZIPs with full license notices on all six platforms. No publication occurs during rehearsal.

## Approval and first-publication authentication

Only the manual **Explicitly approved publication** workflow (`release-publish.yml`) can publish after separate owner authorization (`PLYBYTE_PUBLICATION_ENABLED=true`, exact tag, successful `release-prepare.yml` run ID, and confirmation string). Rust crates publish in dependency order (`plybyte-core`, `plybyte-lmdb-sys`, `plybyte-heed3`, `plybyte-index`, `plybyte-native`, `plybyte`) using `CARGO_REGISTRY_TOKEN` in bootstrap mode; Trusted Publishing (OIDC) is configured only after initial crate registration.

The 0.3.x API and format revision 1 are the patch compatibility baseline. Future minor revisions may change the physical layout with explicit migration or refusal. Preserve canonical JSONL backups.
