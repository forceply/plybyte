# Owner setup — PlyByte 0.2.0

Do not authorize any publishing job, create a public release, or enable
the publication variable merely to configure accounts. No credential
values belong in chat or Git. Repository itshak/plybyte; workflow
release-publish.yml; intended version 0.2.0. Registry audit is a name
availability observation, not a reservation.

## GitHub (prepare environments before credentials)

1. Open https://github.com/itshak/plybyte/settings/environments
2. Create four environments named exactly crates-io, pypi, npm and
   github-release. For each, configure required reviewers (itshak,
   and a second reviewer if self-review is prohibited). Under
   deployment branches and tags choose Selected branches and tags;
   add a **Tag** rule v0.2.0 (or approved future v* tag policy);
   do not add a branch rule. Save. Restrict administrator bypass where
   appropriate. See https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments
3. At https://github.com/itshak/plybyte/settings/rules create or review
   a tag ruleset protecting v* from unauthorized creation, update
   and deletion. Ensure the owner can create the first approved tag.
4. Open https://github.com/itshak/plybyte/settings/variables/actions
   and leave PLYBYTE_PUBLICATION_ENABLED absent or false until the
   separate authorization. Do not enable it during rehearsal.
5. Manual dispatch requires workflow files on the default branch.
   The current main is the empty initial commit. Review and approve
   fast-forwarding main to the qualified release candidate before the
   final tag dispatch. Review repository About description and topics;
   suggested description: Native Rust chess database engine with durable
   editing, advanced position search and Python/Node bindings.
   Suggested topics: chess, chess-database, rust, lmdb, python, nodejs,
   chess-engine, chess-search. The candidate contains the MIT LICENSE
   and updated README; GitHub license detection depends on default branch.
   Settings: https://github.com/itshak/plybyte/settings

## crates.io (first release only)

1. Sign in with your GitHub account at https://crates.io/ and verify
   the email under https://crates.io/settings/profile .
2. Create a short-lived API token at https://crates.io/settings/tokens
   (New Token). Select publish-new permission, restrict scope to
   the seven approved crate names where the UI supports it, and choose
   the shortest expiry covering the approved release. Do not grant
   broad unrelated rights. The first crate release requires an API
   token; trusted publisher configurations require an existing crate.
3. In GitHub's crates-io environment add secret CARGO_REGISTRY_TOKEN.
   Do not set a general repository token. No token is needed for
   rehearsal. Use cargo_auth=bootstrap only after authorization.
4. After first successful publishing, open Settings for each crate:
   - https://crates.io/crates/plybyte-lmdb-sys/settings
   - https://crates.io/crates/plybyte-heed3/settings
   - https://crates.io/crates/plybyte-core/settings
   - https://crates.io/crates/plybyte-index/settings
   - https://crates.io/crates/plybyte-native/settings
   - https://crates.io/crates/plybyte/settings
   - https://crates.io/crates/plybyte-cli/settings

   Add GitHub trusted publisher owner itshak, repository plybyte,
   workflow release-publish.yml, environment crates-io. Future approved
   releases use cargo_auth=trusted. Revoke the bootstrap token and
   remove the secret after success; consider require trusted publishing
   only after verifying the setup.
   Official guidance: https://blog.rust-lang.org/2025/07/11/crates-io-development-update-2025-07/
   https://github.com/rust-lang/crates-io-auth-action

## PyPI (no bootstrap token)

1. Sign in, confirm email and account 2FA at https://pypi.org/manage/account/
2. Open https://pypi.org/manage/account/publishing/
3. Add a pending GitHub publisher using project name plybyte,
   owner itshak, repository plybyte, workflow release-publish.yml,
   environment pypi. Save. This does not reserve the name.
4. The approved workflow creates the project via OIDC; no PyPI API
   token needed. Official instructions:
   https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/

## npm (first release bootstrap if necessary)

1. Sign in to https://www.npmjs.com/ and enable strong account 2FA.
   Profile settings: https://www.npmjs.com/settings
2. For an uncreated package, configure a publisher if the account UI
   supports it. Otherwise, only after explicit publication approval,
   use the existing bootstrap option with a short-lived granular
   publish token covering the intended public package (or owner
   interactive first publication of the exact validated tarball).
   Access tokens are under https://www.npmjs.com/settings/<your-npm-username>/tokens .
   Replace the placeholder with the actual npm username, which need
   not equal the GitHub username. If using bootstrap, place the token
   in GitHub environment npm as NPM_TOKEN; remove/revoke afterward.
   Token publication rules are changing; check current npm docs.
3. Once package exists, visit https://www.npmjs.com/package/plybyte/access
   or open package Settings/Trusted publishing in the npm UI.
   Add owner itshak, repository plybyte, workflow release-publish.yml,
   environment npm; allow direct npm publish. Validate within npm's
   documented 2-day first-use window, so configure close to approval.
   Use npm_auth=trusted for future publication. Preview dist-tag,
   not latest. Official: https://docs.npmjs.com/trusted-publishers/
   https://docs.npmjs.com/about-access-tokens/

## GitHub Release and execution (only after separate approval)

The github-release job uses built-in GITHUB_TOKEN, contents:write,
and creates only a draft prerelease; no PAT. No registry token is
required for the rehearsals. After reviewing the exact source,
fast-forward approved main and create v0.2.0 at the reviewed candidate.
Run https://github.com/itshak/plybyte/actions/workflows/release-prepare.yml
on v0.2.0 manually, verify all 14 jobs and the artifact manifest,
then preserve the bundle. Only explicit authorization permits setting
PLYBYTE_PUBLICATION_ENABLED=true and running
https://github.com/itshak/plybyte/actions/workflows/release-publish.yml
with tag v0.2.0, successful manual rehearsal run ID, confirmation
publish v0.2.0, selected target cargo/pypi/npm/github, and the correct
auth mode. Approve each environment job independently. Cargo order:
plybyte-lmdb-sys, plybyte-heed3, plybyte-core, plybyte-index,
plybyte-native, plybyte, plybyte-cli. Stop on any failure. Validate
registry-only installs after publication; remove temporary secrets
and disable the variable. Review the draft release before making it public.
