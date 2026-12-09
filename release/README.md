# PlyByte native release

The initial 0.3.0 distribution is seven Rust crates and six native CLI builds only. Python and npm binding-lab research and earlier rehearsal evidence remain in the repository/history, but are not publication targets.

## Rehearsal

The development workspace is the release source. Run the Coordinated direct native qualification workflow for temporary unpublished upstream dependencies. After P0 integrates the final published ChessDB 0.3.0, GigaChess 0.4.2 and CBVault 0.6.0 versions and commits the exact lock without source overrides, run the manual Registry-only native release preparation workflow on the intended release revision. It packages directly, installs archive consumers, checks native ABI, tests transactional recovery and prepares native CLI ZIPs on all six platforms. No publication occurs during rehearsal.

## Approval

Only the manual Explicitly approved publication workflow can publish. Set PLYBYTE_PUBLICATION_ENABLED=true only after owner acceptance; protect the crates-io and github-release environments with owner approval. Configure crates.io Trusted Publishing for each crate against this repository, workflow release-publish.yml and crates-io environment; for initial namespace bootstrap only, use the temporary environment secret CARGO_REGISTRY_TOKEN. Supply the successful registry-only preparation run ID, exact tag and confirmation. Rust crates are published in dependency order; the separate GitHub target prepares a draft prerelease. No PyPI/npm environments or credentials are required.

All API and storage contracts remain experimental before 1.0. Preserve canonical JSONL backups.
