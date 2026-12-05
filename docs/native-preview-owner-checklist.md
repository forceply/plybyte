# PlyByte 0.1.0 owner evaluation checklist

Candidate: f3b60721e205c79c06a03563a09ba67d297d1cfd.
Download only matching-platform artifacts from native-preview-candidate.json.
All six native Rust/CLI consumers and all 19 language package/interchange
jobs passed. The final package SHA256 hashes and independent roundtrip
verification are recorded. No registry upload or public release.

## Test before acceptance

- [ ] Install CLI, wheel or npm tarball from the matching artifact.
- [ ] Verify artifact SHA256 against the manifest.
- [ ] Create a disposable Compact database and import an annotated PGN.
- [ ] Retrieve a game and annotations, run metadata and advanced searches.
- [ ] Compare opening exploration with and without selected opening cache.
- [ ] Add, edit and delete games; close and reopen, verify database.
- [ ] Export canonical JSONL and import into a new database.
- [ ] Build Personal and Reference indexes in a disposable copy.
- [ ] Test cancellation, partial import failure and stale generation behavior.
- [ ] Verify compact backup and restore to a fresh path.
- [ ] Evaluate native dependency from a dedicated BlindBase worktree.
- [ ] Review known limitations and choose scope of any public preview.
- [ ] Explicitly authorize publication separately, if desired.

See native-developer-preview.md for commands, native-preview-performance.md
for measurements, and blindbase-preview-handoff.md for the pinned Rust
dependency and application integration details. The opening-only measurements passed; the fixture-only correction is not a change to package code.

No stable format identifier, no production database migration, no
shared foundation publication, no CBVault PR merge. PR #15 independent
optimization remains a draft; the single-worker 2CBH opening-fragment
regression remains an owner-review caveat. P3/P6 experimental changes
are not part of this candidate.
