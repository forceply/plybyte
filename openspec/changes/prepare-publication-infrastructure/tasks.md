## Tasks
- [x] Audit package names and dependency order.
- [x] Generate registry-shaped Cargo archives in a local no-upload rehearsal.
- [x] Implement six-platform package preparation, local archive consumption, and manually gated publication workflows.
- [x] Document trusted publishing, bootstrap credentials, licensing and experimental compatibility.
- [x] Complete six-platform rehearsal, including external archive installation, final npm tarball installation and wheel metadata validation (8e3c8ee, run 47586877584, all 13 jobs passed; final consolidated candidate a289b03 passed run 47594286514, all 14 jobs including lossless integer contract).
- [ ] Obtain owner approval of names, version, support packaging and release configuration.
- [ ] After separate authorization only, publish and verify registry-only installation.

## Release decision update (2026-12-06)

- [x] Align internal practical preview packages to 0.2.0, preserve accepted a289b03, recheck all seven crate names and both language package names (3b1e802; all HTTP 404).
- [x] Complete version-aligned rehearsal 47600802880 (14/14) and preserve exact manifest/artifacts (docs/internal-preview-0.2.0.json).
- [ ] Public publication **deferred by owner** pending coordinated native API maturity, application acceptance and explicit authorization. Do not enable publication or create public release/tag.

See docs/coordinated-native-03-handoff.md. Existing publication infrastructure and configuration guidance are retained for later owner review.
