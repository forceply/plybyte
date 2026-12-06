# PlyByte publication runbook

Status: owner-approved 0.2.0 version alignment, no registry publication authorization.
The practical baseline a289b03 is accepted and preserved. This candidate changes
package versions and release metadata/checks, not the native implementation.
The workflow version is read from the committed workspace manifest. Review
the exact qualified release source before creating the final tag.
Never publish a placeholder version to reserve a name.

## Distribution and installation

The public Rust entry point is plybyte; plybyte-cli installs the plybyte binary.
The Python distribution/import is plybyte (native extension kept private).
The npm package is plybyte and bundles six platform-specific N-API binaries,
selected at runtime, with no install-time download. Each platform's notices
are included. Linux wheels from rehearsal 47584895669 require glibc 2.38+ (manylinux_2_38);
older Linux distributions are not yet supported. The current tag is reported by
the build; the native CLI and npm binary require a compatible glibc. No musl,
32-bit or unsupported architecture claim. Python ABI3 is 3.9+; Node >=22.14.
Rust build requires C compiler, libclang and the qualified Rust toolchain
1.97.1. MSRV below the qualified toolchain is not promised.

After authorization and successful publication, for version V:

    cargo add plybyte@V --features cbvault
    cargo install plybyte-cli --version V --locked
    python -m pip install plybyte==V
    npm install plybyte@preview

Prior to publication install the verified wheel/tarball or CLI zip from the
rehearsal artifact. For Rust, use the pinned Git revision or the supplied
unpacked source archives and local patches described in the validation
report; registry-only resolution cannot be tested until the crates exist.

Python example (run in a fresh directory):

    import json, plybyte
    def call(op, **kw):
        return json.loads(plybyte.preview_execute("games.pb",
                         json.dumps(dict(op=op, **kw))))
    call("create", preset="compact")
    call("import_pgn", pgn='[Result "*"]\n\n1. e4 e5 *\n')
    print(call("verify"))

JavaScript:

    const pb = require("plybyte");
    const call = (op, kw={}) => pb.previewExecuteLossless(
      "games.pb", {op, ...kw});
    call("create", {preset:"compact"});
    console.log(call("verify"));

The final npm package additionally exposes previewExecuteLossless,
parseLossless and stringifyLossless. Integer lexemes outside JavaScript's
safe Number range become BigInt, and BigInt requests are emitted as exact
JSON integers. Unsafe integral Number inputs are rejected. Safe integers
remain Numbers; for arithmetic on IDs normalize explicitly with BigInt(id).
The raw previewExecute string API is retained. Plain JSON.parse is not
lossless for arbitrary native 64-bit IDs, counts or generations.

The Rust API and synchronous language transport are experimental. Keep
native database access on application workers; use canonical JSONL for
lossless backup and transfer, and verified compacted copies for native
backups. No API/ABI/physical format stability guarantee. See
docs/native-developer-preview.md for database configuration and recovery.

## Native dependency and names

Proposed published crate names and topological order:
plybyte-lmdb-sys, plybyte-heed3, plybyte-core, plybyte-index,
plybyte-native, plybyte, plybyte-cli. All are release-version synchronized,
with exact internal dependencies. Heed3 0.22.1 and official LMDB 1.0.3
are retained; the temporary support packages are distribution-only
snapshots, NOT upstream releases or a new storage engine. The build script
selects the same master3 cfg under the new package name; pristine native
C files and upstream licenses are byte-checked. The temporary packaging
bridge should be retired when maintained upstream integration provides
the same qualified official runtime. No adoption of LMDB 1.0.4 until
its independent qualification and owner decision. No shared foundation,
conformance harness or other experimental storage crates are published.

The index implementation remains in the historical source directory but
the published package excludes the alternate persistent feature and its
redb dependency. Other benchmark source remains in the repository.
Registry-shaped Cargo source is staged without modifying the developer
workspace. The release-specific lockfile is committed; every version
change requires a reviewed lock update, stage, package, external archive
installation, and fresh six-platform rehearsal. No arbitrary new registry
dependencies during publication.

## Owner configuration (do not configure or enable until review)

Repository: itshak/plybyte (public). Workflow file for registry OIDC:
release-publish.yml. GitHub Settings -> Environments, create four
environments: crates-io, pypi, npm, github-release. Require owner review
and restrict deployments to approved v* tags; protect release tags
against unapproved changes. Configure an appropriate second reviewer
if preventing self-review. Keep repository variable
PLYBYTE_PUBLICATION_ENABLED unset until explicit authorization; set to
true only for the approved publication session, remove afterward.
Never put registry credentials in chat, commits or general repository
secrets. Manual dispatch workflows must first exist on the default
branch; this work is on the integration branch, not merged.

Crates.io: all seven names returned HTTP 404 at the initial audit,
not a reservation. Initial publish requires a token because Trusted
Publishing normally requires existing owned crates. Create a temporary
crates.io API token with publish-new permission and shortest feasible
expiry, and only necessary publish-update permission if needed. Put it
in the crates-io environment secret CARGO_REGISTRY_TOKEN. Select
cargo_auth=bootstrap only for the authorized first publish. After all
seven are created, configure Trusted Publishing individually under each
crate's settings: GitHub owner itshak, repository plybyte, workflow
release-publish.yml, environment crates-io. Switch cargo_auth=trusted,
remove the secret and revoke the bootstrap token. Do not publish under
the existing upstream names heed3 or lmdb-master3-sys.

PyPI: use a pending Trusted Publisher for project plybyte:
Owner itshak; repository plybyte; workflow release-publish.yml;
environment pypi. No PyPI token needed. First approved publish creates
the project if still available.

npm: proposed single unscoped public package plybyte. If the npm account
cannot configure a publisher until creation, use an explicitly approved
first publish with a short-lived granular publish token in the npm
environment secret NPM_TOKEN (scope and 2FA requirements determined
by the account). Select npm_auth=bootstrap only then. Alternative:
owner performs first authorized interactive publication of the exact
validated tarball. Configure package Trusted Publishing: user itshak,
repository plybyte, workflow release-publish.yml, environment npm;
allow direct publish for the implemented workflow. Newly configured
publisher must be validated promptly (current documented 2-day expiry).
Remove/revoke any bootstrap token after OIDC works. Use preview dist-tag;
do not move latest automatically. npm provenance is automatic for the
trusted public-repository flow.

GitHub Release: built-in GITHUB_TOKEN with contents:write is sufficient.
The approved job creates a draft prerelease with the six CLI zips and
bundle manifest. Owner explicitly reviews before making it public.
No PAT or credentials required for dry-run/rehearsal.

## Rehearsal and publication procedure

1. Review source, proposed names, lockfiles, licensing, native version,
   package/API metadata, and compatibility warnings. Rerun name audit.
2. Prepare exact owner-approved tag vVERSION at the chosen reviewed
   commit (after approval of version/tag; no tag created here).
3. Manually dispatch release-prepare.yml on that tag. The ordinary-push
   rehearsal is also read-only; only successful manual builds may be
   published. Review external archive install, Python wheels, final
   combined npm installation, CLI verification and manifest checksums.
4. Preserve the bundle and evidence in approved storage, independent of
   CI expiration.
5. Only after explicit owner approval, enable the repository variable
   and dispatch release-publish.yml on the same tag, select target,
   enter the successful rehearsal run ID, and type "publish vVERSION".
   Review the environment approval request. Each target is separate;
   no publication on normal pushes or PRs. No credentials in rehearsal.
6. Cargo publishes in dependency order, stopping on any failure. Actual
   registry-only consumer test follows upload. If a partial publish
   occurs, do not blindly rerun or change existing versions: reconcile
   exact published package contents and request owner approval for the
   remaining plan. Published versions are immutable.
7. Check live registry metadata, installation, artifact checksums,
   provenance and documentation. Remove temporary secrets and disable
   the repository variable after the approved operations.

The guard checks tag version, confirmation, source SHA, repository,
manual successful workflow identity, artifact inventory and hashes.
This is defense in depth, not a substitute for GitHub environment
protection and review. Rehearsal validates actual archives via temporary
local dependency patches, not a claim that uncreated registry packages
are installable. Publication authentication and real registry writes
remain intentionally untested.

Official documentation:
- https://blog.rust-lang.org/2025/07/11/crates-io-development-update-2025-07/
- https://github.com/rust-lang/crates-io-auth-action
- https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/
- https://docs.npmjs.com/trusted-publishers/

## Historical rehearsal checkpoint (0.1.0)
All six target builds at 7f2ecfb passed archive installation and wheel
notice checks. The bundle job failed because preinstalled packaging 24.0
could not validate PEP 639 fields in metadata version 2.4. All six
unchanged hash-verified wheels passed strict Twine 6.2.0 with packaging
25.0 in an isolated validation environment. The workflow now uses that
pinned validator. The 0.1.0 practical candidate a289b03 subsequently passed all 14 jobs
in 47594286514. Version-aligned 0.2.0 artifacts require a fresh
six-platform rehearsal; see the version-specific approval record.
