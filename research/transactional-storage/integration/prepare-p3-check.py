"""Stage the pinned public P2/P3 sources in an ignored scratch crate.

No other worktree is modified. Fetch the pinned revisions first if necessary.
"""
import pathlib, subprocess, sys, json, tarfile, io, shutil
revision = "2a1774a8364d60f316cd5b354a370b9729850015"
p2_revision = "9c5f74f04556c1ffb5dbd421b5f15ca7b4c9193e"
p1 = pathlib.Path(__file__).resolve().parent.parent
repo = p1.parent.parent
dest = pathlib.Path(sys.argv[1]).resolve()
dest.mkdir(parents=True, exist_ok=False)
archive = subprocess.check_output(["git", "-C", str(repo), "archive", revision, "crates/plybyte-index-lab"])
with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
    tar.extractall(dest, filter="data")
p2_archive = subprocess.check_output(["git", "-C", str(repo), "archive", p2_revision, "crates/plybyte-sealed-experiment"])
with tarfile.open(fileobj=io.BytesIO(p2_archive)) as tar:
    tar.extractall(dest, filter="data")
lab = dest / "crates/plybyte-index-lab"
core = repo / "crates/plybyte-core"
conf = repo / "crates/plybyte-conformance"
# Explicit workspace metadata only, no source patch.
manifest = (lab/"Cargo.toml").read_text()
replacements = {
    "version": '"0.1.0"',
    "edition": '"2021"',
    "license": '"MIT"',
    "rust-version": '"1.88"',
    "repository": '"https://github.com/itshak/plybyte"',
}
for key, value in replacements.items():
    manifest = manifest.replace("\n"+key+".workspace = true", "\n"+key+" = "+value)
manifest = manifest.replace('gigachess.workspace = true','gigachess = "=0.3.0"').replace('plybyte-core.workspace = true','plybyte-core = { path = '+json.dumps(str(core))+' }').replace('serde_json.workspace = true','serde_json = "1"').replace('plybyte-conformance.workspace = true','plybyte-conformance = { path = '+json.dumps(str(conf))+' }')
(lab/"Cargo.toml").write_text(manifest)
p2 = dest / "crates/plybyte-sealed-experiment"
p2_manifest=(p2/"Cargo.toml").read_text().replace('"../plybyte-core"',json.dumps(str(core))).replace('"../plybyte-conformance"',json.dumps(str(conf))).replace('"../plybyte"',json.dumps(str(repo/"crates/plybyte")))
(p2/"Cargo.toml").write_text(p2_manifest.replace("[workspace]\n",""))
(dest/"src/bin").mkdir(parents=True)
shutil.copyfile(p1/"integration/p2_seal.rs",dest/"src/bin/p2-seal.rs")
shutil.copyfile(p1/"integration/p3_generation.rs",dest/"src/main.rs")
(dest/"Cargo.toml").write_text(f'''[package]
name="p1-p3-generation-check"
version="0.0.0"
edition="2021"
publish=false
[workspace]
[features]
duckdb-engine=["plybyte-transactional-experiments/duckdb-engine"]
[dependencies]
plybyte-core={{path={json.dumps(str(core))}}}
plybyte-conformance={{path={json.dumps(str(conf))}}}
plybyte-transactional-experiments={{path={json.dumps(str(p1))}}}
plybyte-index-lab={{path="crates/plybyte-index-lab",features=["experiments"]}}
plybyte-sealed-experiment={{path="crates/plybyte-sealed-experiment"}}
''')
shutil.copyfile(p1/"integration/p3-generation.Cargo.lock",dest/"Cargo.lock")
print(revision, p2_revision)
