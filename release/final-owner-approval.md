# Final publication approval checklist

Owner accepted development checkpoints df0364b and a289b03. This is
NOT authorization to publish. The actual qualified bundle's version is
0.1.0 for every crate, wheel and npm package, not 0.2.0. Recommend
0.2.0 for the first practical public preview, subject to owner approval.
Changing that version requires synchronized manifests/release lock,
a new exact source pin and a new manual six-platform tag rehearsal.
Do not publish the current 0.1.0 archive merely to reserve names.

## Exact package inventory, from verified .crate archives

| Dependency order | Rehearsed version | Internal dependencies (exact =0.1.0) | License |
|---|---|---|---|
| plybyte-lmdb-sys | 0.1.0 | None | Apache-2.0 AND OLDAP-2.8 |
| plybyte-heed3 | 0.1.0 | plybyte-lmdb-sys | MIT |
| plybyte-core | 0.1.0 | None | MIT |
| plybyte-index | 0.1.0 | plybyte-core, plybyte-heed3 | MIT |
| plybyte-native | 0.1.0 | plybyte-core, plybyte-heed3, plybyte-index, plybyte-lmdb-sys | MIT |
| plybyte | 0.1.0 | plybyte-core, plybyte-native | MIT |
| plybyte-cli | 0.1.0 | plybyte | MIT |

All seven names were unclaimed at the December 5 registry audit;
this is not a reservation. Recheck every name and intended version
before approval. No chessdb-core-poc, plybyte-conformance,
plybyte-index-lab, sealed/alternative engines or probe packages.
The published index crate is plybyte-index, with historical source
and library alias preserved. Distribution-only support snapshots
use Heed3 0.22.1 and official LMDB 1.0.3; not upstream releases.
Rust 1.97 minimum metadata, qualified toolchain 1.97.1; C compiler
and libclang required. License/provenance notices must accompany
all native binaries.

Python project/import plybyte, six cp39-abi3 wheels, Python 3.9+;
Linux requires glibc 2.38+. npm unscoped plybyte, one tarball
bundling six native platform binaries, Node >=22.14.0, preview tag,
BigInt-capable lossless helpers; no install-time fetch. GitHub draft
prerelease: six CLI archives for Linux x64/arm64, macOS x64/arm64,
Windows x64/arm64, plus checksum manifest. No musl/32-bit promise.

## Approval and registry configuration

- [x] Source a289b03 passed 8/8 correctness, 6/6 native external consumers,
  14/14 publication rehearsal; 21 distribution files backed up and verified.
- [ ] Owner approves public package names, version (proposed 0.2.0),
  distribution-only support crates, exact source and compatibility notices.
- [ ] Recheck registry availability and version; review all licenses and
  version-aligned lock. No unapproved credential or registry operations.
- [ ] Place manually dispatchable workflows on default branch by approved
  integration; protect v* tags. Release file release-publish.yml.
- [ ] GitHub Settings -> Environments: crates-io, pypi, npm, github-release.
  Configure required reviewers (second reviewer if self-review disabled)
  and tag-only deployment policy; keep PLYBYTE_PUBLICATION_ENABLED unset.
- [ ] crates.io first publish: short-lived owner-created token with
  publish-new permission and necessary update permissions only; store in
  crates-io environment secret CARGO_REGISTRY_TOKEN. Bootstrap mode only
  for explicitly approved first creation. Configure Trusted Publishing
  for EACH of the seven crates after creation: GitHub owner itshak,
  repo plybyte, workflow release-publish.yml, environment crates-io.
  Switch to trusted mode and remove/revoke bootstrap token.
- [ ] PyPI pending Trusted Publisher: project plybyte, owner itshak,
  repo plybyte, workflow release-publish.yml, environment pypi.
  No PyPI token required.
- [ ] npm Trusted Publisher: package plybyte, owner itshak, repo plybyte,
  workflow release-publish.yml, environment npm, direct publish allowed.
  If initial creation requires bootstrap, explicitly approve short-lived
  granular token as npm environment secret NPM_TOKEN, then revoke after
  trusted publishing works. Verify actual account requirements and
  publisher expiration at time of setup. Publish to preview, not latest.
- [ ] GitHub Release uses built-in GITHUB_TOKEN with contents:write in
  github-release environment; draft prerelease only until owner approves.
- [ ] Create approved vVERSION tag at reviewed version-aligned commit.
  Manually dispatch release-prepare.yml at that tag, verify all six
  external Rust installs, wheel metadata/notices, npm installed probes,
  CLI and manifest. Preserve evidence and archive.
- [ ] Obtain explicit publication authorization; only then enable
  PLYBYTE_PUBLICATION_ENABLED=true and dispatch release-publish.yml on
  SAME tag, target one registry, manual successful run ID, confirmation
  "publish vVERSION", chosen auth mode, environment review.
- [ ] Publish crates in listed order, stopping on failure; actual
  registry-only install is required afterward. Never blindly repeat
  immutable partially published versions. Verify registry metadata,
  external installation, provenance, runtime version and checksums.
- [ ] Remove temporary credentials and disable publication variable.
  Owner separately approves making draft GitHub release public.

No secret values in chat or source. All API/ABI and native physical
format promises remain experimental. No production BlindBase migration.
Frequency-selected cache/shared foundation are not in this bundle.
See release/README.md for commands and official registry documentation.
