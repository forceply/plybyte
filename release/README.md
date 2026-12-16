# PlyByte native release

The initial 0.3.0 distribution is six Rust crates and six native CLI builds only. Python and npm binding-lab research and earlier rehearsal evidence remain in the repository/history, but are not publication targets.

## Rehearsal

The development workspace is the release source. Run the Strict staged upstream archive qualification workflow only when upstream dependencies are unpublished. All current dependencies are published: GigaChess 0.6.0, ChessDB 0.5.0 and CBVault 0.7.0. With the exact lock committed and no source overrides, run the manual Registry-only native release preparation workflow on the intended release revision. It packages directly, installs archive consumers, checks native ABI, tests transactional recovery and prepares native CLI ZIPs on all six platforms. No publication occurs during rehearsal. The CLI archive is staged privately solely for binary distribution qualification; it is not a seventh registry publication target.

Historical `release/Cargo.lock`, `release/coordinated-*`, plan and receipt files record earlier unpublished rehearsals only. Do not reuse them as publication inputs; registry-only preparation generates fresh staging artifacts from the intended release revision.

## Approval

Only the manual Explicitly approved publication workflow can publish. Set PLYBYTE_PUBLICATION_ENABLED=true only after owner acceptance; protect the crates-io and github-release environments with owner approval. Configure crates.io Trusted Publishing for each crate against this repository, workflow release-publish.yml and crates-io environment; for initial namespace bootstrap only, use the temporary environment secret CARGO_REGISTRY_TOKEN. Supply the successful registry-only preparation run ID, exact tag and confirmation. Rust crates are published in dependency order; the separate GitHub target prepares a draft prerelease. No PyPI/npm environments or credentials are required.

All API and storage contracts remain experimental before 1.0. Preserve canonical JSONL backups.

## First-publication authentication

The initial six-crate Rust family (plybyte-lmdb-sys, plybyte-heed3,
plybyte-core, plybyte-index, plybyte-native and plybyte)
uses the existing Cargo registry credential in the bootstrap mode.
Trusted Publishing is only appropriate after the individual registry
packages have been registered and their publisher configured. No
additional manual environment approval is expected under the owner's
publication policy. Retain the exact tag, qualified bundle, package
identity, dependency order, registry download and consumer checks.
The release enablement gate stays closed until native and registry
qualification is complete. Historical release instructions referring
to OIDC as the default are superseded by this section.
