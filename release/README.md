# PlyByte native release

The initial 0.3.0 distribution is six Rust crates and six native CLI builds only. Python and npm binding-lab research and earlier rehearsal evidence remain in the repository/history, but are not publication targets.

## Rehearsal

The development workspace is the release source. All runtime dependencies are published on crates.io: `gigachess = 0.6.0`, `chessdb = 0.5.0`, `chessdb-exec = 0.5.0`, `chessdb-conformance = 0.5.0`, and optional `cbvault = 0.9.1`. With the exact `Cargo.lock` committed and zero Git or patch overrides, run the manual **Registry-only native release preparation** workflow (`release-prepare.yml`) on the intended release revision. It packages all six crates directly, builds and tests unpacked archive consumers (including ABI, canonical native, portfolio profile, and research compatibility tests) against Rust 1.88.0, tests the installed native CLI across `compact`, `adaptive`, and `extended`, verifies link-conflict guards, and prepares native CLI ZIPs with full license notices on all six platforms. No publication occurs during rehearsal. The CLI archive is staged privately solely for binary distribution qualification; it is not a seventh registry publication target.

Historical `release/Cargo.lock`, `release/coordinated-*`, plan, and receipt files record earlier unpublished rehearsals only. Do not reuse them as publication inputs; registry-only preparation generates fresh staging artifacts from the intended release revision.

## Approval

Only the manual **Explicitly approved publication** workflow (`release-publish.yml`) can publish. Set `PLYBYTE_PUBLICATION_ENABLED=true` only after owner acceptance; protect the `crates-io` and `github-release` environments with owner approval. Supply the successful registry-only preparation run ID, exact tag, and confirmation. Rust crates are published in dependency order (`plybyte-core`, `plybyte-lmdb-sys`, `plybyte-heed3`, `plybyte-index`, `plybyte-native`, `plybyte`); the separate GitHub target prepares a draft prerelease. No PyPI/npm environments or credentials are required.

All API and storage contracts remain pre-1.0 without a physical-format stability promise. Preserve canonical JSONL backups.

## First-publication authentication

The initial six-crate Rust family (`plybyte-core`, `plybyte-lmdb-sys`, `plybyte-heed3`, `plybyte-index`, `plybyte-native`, and `plybyte`) uses the existing Cargo registry credential (`CARGO_REGISTRY_TOKEN`) in bootstrap mode. Trusted Publishing (OIDC) is configured only after the individual registry packages have been registered on crates.io. Retain the exact tag, qualified bundle, package identity, dependency order, registry download, and consumer checks. The release enablement gate stays closed until native and registry qualification is complete and separate owner approval is granted.
