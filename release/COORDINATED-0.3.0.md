> Historical coordinated rehearsal record. Superseded for the initial Rust/CLI release by the direct workspace procedure in [README.md](README.md). Language packages are not approved release targets.

# Coordinated release train — published common dependency

GigaChess 0.4.0 and ChessDB 0.1.0 are now published. The new exact
candidate pins and eleven unpublished archive order are in
coordinated-0.3.0-plan.json. Earlier thirteen-package rehearsal evidence
below is historical; do not publish either dependency again.

CBVault 0.5.0 candidate d7b132f uses registry ChessDB/GigaChess.
PlyByte 0.3.0 candidate 07f495c uses the same registry identities and an
interim CBVault Git pin, pending authorized CBVault registry release.
The eleven-package stage now uses registry ChessDB and GigaChess,
and the normalized manifests and local archive/license audits passed.
Six-platform archive/language requalification is required for these pins.

Before the final PlyByte publication rehearsal, replace both runtime
CBVault Git pins with =0.5.0 and regenerate all affected locks. A final
seven-crate PlyByte stage must resolve CBVault, ChessDB and GigaChess
from crates.io, not from local patches. Verify the fresh package consumer,
all six CLI bundles, wheels and npm installs on that final identity.
After CBVault publishes, run scripts/stage-registry-release.py with a fresh
output directory and --generate-locks to produce the final reviewed
release/Cargo.lock and release/registry-language-Cargo.lock. The final
release-prepare workflow now selects that registry-only stage for 0.3.0.
It refuses unpublished prerequisites and Git runtime dependencies.
The existing guarded publication workflow requires a matching tag,
successful manual release-prepare run, explicit confirmation and
PLYBYTE_PUBLICATION_ENABLED. Keep it disabled until the final verified
seven-crate bundle and explicit owner authorization.

API policy: docs/public-api-evolution.md. Existing query types stay
compatible; future typed capabilities are additive and qualified, not
claimed implemented. No need to wait for unfinished contributor pages.

--- Historical rehearsal notes (pre-publication common crate) ---

# Coordinated first public PlyByte preview and native library release train

**No publication authorization.** The package versions below are proposed
for the owner-reviewed release train. The source pins, package order and
pre-publication lock are recorded in coordinated-0.3.0-plan.json and
coordinated-Cargo.lock. Do not publish an intermediate superseded version
solely to claim a registry name.

## Order and exact distribution names

1. GigaChess Rust: gigachess 0.4.0, from the independently qualified
   version-aligned package stage ad4d70b. The portable consumer source
   b1859ee has identical runtime/tests. Rehearse the actual versioned
   archive, then release independently after explicit approval.
2. Shared native types: chessdb-core 0.1.0 (new public crate, not
   chessdb-core-poc). Preserve internal Rust dependency aliases where
   needed, with one nominal library identity. Pin gigachess =0.4.0.
   Ship the documented explicit inventory, query/cursor, annotation and
   bounded event contracts, not claims of future search classifiers.
3. CBVault 0.5.0: cbvault-format, cbvault-chess, cbvault, cbvault-cli.
   In that order, with exact shared and GigaChess versions.
4. PlyByte 0.3.0: plybyte-lmdb-sys, plybyte-heed3, plybyte-core,
   plybyte-index, plybyte-native, plybyte, plybyte-cli. Exact internal
   versions, official LMDB 1.0.3 and 4 KiB, no engine change. Public
   facade is plybyte, CLI installs plybyte. Temporary support packages
   are implementation details. The pre-1.0 API and format remain
   experimental; canonical JSONL backup/verified compaction advised.
5. PlyByte Python distribution/import plybyte 0.3.0, npm plybyte
   0.3.0 with preview dist-tag, and verified six-target native CLI
   release artifacts. Existing language wrappers are a provisional JSON
   transport, not equivalent exposure of every typed Rust predicate.
   Re-stage the version and dependency graph and requalify installed
   wheels/add-ons and actual CLI bundle. Python ABI3 3.9+ and Node >=22.14
   are existing preview requirements; recheck actual platform tags,
   glibc and symbol/runtime support rather than assuming old receipts.

Do not publish experimental conformance, fixtures, sealed/transactional
research, alternate engine backends, benchmark crates or upstream vendor
names. No need to synchronize GigaChess JS/Swift or Gigaboard versions
merely for a Rust-only API addition.

## Completed staging

The public registry API returned 200 for gigachess 0.3.1 and the four
CBVault 0.4.0 crates, 404 for chessdb-core and all seven proposed PlyByte
Cargo names, and 404 for plybyte on PyPI and npm. These are observations
from 2026-12-06, not reservation or proof of ownership; recheck each exact
version/name immediately before upload.

stage-coordinated-release.py extracts only exact qualified public source
objects and stages all thirteen packages in one workspace. GigaChess
package/runtime equivalence is checked. The existing native packaging
helper is reused for official LMDB support and renamed index crate.
Runtime dependencies are versioned sibling packages (no Git runtime
dependency), removed as local paths in normalized archives. The graph
and lock ensure one common and chess-core identity. The local source
resolution and cargo package --workspace --locked --no-verify passed
all 13, and the normalized Cargo.toml/license/readme checks passed all
13; archive checksums are in coordinated-local-archive-audit.json.
The actual external archive consumer and both CLI installs are checked
by check-coordinated-archives.py and coordinated-release-preflight.yml.
Local path patches are used solely for unpublished archive source,
not falsely described as a registry-only install.

Rehearsal is read-only with respect to registries. No package upload
or tag creation is performed by the preflight workflow. The first two
runs found harness defects (incorrect std::io::Cursor alias import,
and CBVault top-level --help exits 2). Both corrected on the isolated
preflight branch; use the final workflow receipt before accepting.
The earlier 0.2 release workflow and lock cannot publish the coordinated
0.3 dependency tree. The corresponding 0.3 Python/N-API source stage and committed lock are
now implemented; normal/build dependency notice inventory completed
156 packages with 98 unique license texts and zero missing local texts.
The six-platform wheel/add-on, strict PyPI metadata, assembled npm install
and 64-bit lossless ID gates are separate [workflow 47680775371](https://github.com/forceply/plybyte/actions/runs/47680775371).
Use actual completed results; staged dependencies alone do not imply binary
qualification.

## Release gates and owner action

Library publication does not depend on physical BlindBase accessibility
acceptance or all future ChessBase search pages. Require exact source
qualification, successful archive installation, correct versioned
manifests/locks, verified licenses and artifacts, explicit authorization
and final registry-only consumer smoke after each dependency wave.
The new owner/frozen benchmark already passed isolated native acceptance
on the Git pins; release-package identity is verified separately.

Do not create tags until the release owner has approved that exact version
and commit. GigaChess's historical tag workflow and CBVault's historical
tag/main version-bump workflow can publish automatically; protect or
replace those triggers with reviewed explicit publication controls before
advancing main or tags. The existing PlyByte release-publish.yml is
guarded but is a superseded seven-crate workflow; do not dispatch it
for this train without a reviewed new graph/bundle.

Prefer GitHub OIDC Trusted Publishing and environment reviewer approval.
Configure each existing Cargo crate for its publishing repository/workflow;
for first-time crate names use a narrowly scoped temporary
CARGO_REGISTRY_TOKEN only if initial Trusted Publishing cannot be set up,
then revoke after bootstrap. Configure PyPI Trusted Publisher for plybyte
and npm trusted publishing when supported, with temporary bootstrap
credentials only if required for initial package ownership. Do not paste
tokens in chat, logs, manifests or shell history. For GitHub Release
artifacts use a scoped repository token with contents:write only in the
approved job. Keep publication switch disabled until explicit approval.

After each upload verify the registry index/version and independent
fresh consumer (no patches/Git dependencies); then advance dependents
in graph order. Never silently retry or skip ambiguous publish errors.
No unrelated feature research or BlindBase production migration needed.


## Isolated application receipt

The newly pinned BlindBase owner passed 304 unit tests, 17 ChessBase
integration tests, strict Clippy, all original frozen 100k Reference
result/cursor oracles against both accepted owners, and a repeat of five
alternating split-output runs. Either-player rows improved 678.61 to
157.63 ms, both-player rows 536.80 to 128.40 ms. All 100k generated
classic/2CBH common records and both native imported readbacks agreed;
four explorer digests and source hashes matched. Exact local private
acceptance checkpoint 71ee1067 on
experiment/p0-coordinated-annotation-adoption. Original a3cc8ac
application and fallback unchanged. Root repeat overhead 1.6–3.4%,
some e4 statistics/count/next measurements ~10–12% slower; no universal
performance claim. The newly pinned desktop cargo check also passed on aiserver. Physical
accessibility and consolidated packaged application acceptance remain separate.
No new GUI annotation capability enabled.

## Completed Rust archive rehearsal

[Workflow 47680244047](https://github.com/forceply/plybyte/actions/runs/47680244047) passed all six platforms (Linux, Windows and macOS, each x64 and ARM64). All thirteen normalized archives, external consumer identity/operation checks, and both CLI installations passed. Exact per-platform receipts are under coordinated-receipts/47680244047. This is an unpublished archive rehearsal; registry-only resolution is a post-publication gate. No tags or registry uploads were made.
