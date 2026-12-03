"""Prepare disposable checked-out integration trees, never an agent worktree."""
import argparse, pathlib, shutil
p=argparse.ArgumentParser();p.add_argument("kind",choices=["p1","p3","combined"]);p.add_argument("checkout",type=pathlib.Path);p.add_argument("--index-checkout",type=pathlib.Path);a=p.parse_args()
root=pathlib.Path(__file__).resolve().parents[3]
# P0's shared projection/PGN semantics are additive. Reuse the exact
# version in the calling checkout, rather than renormalizing native records.
for name in ("plybyte-core","plybyte","plybyte-conformance"):
    src=root/"crates"/name
    dst=a.checkout/"crates"/name
    shutil.rmtree(dst)
    shutil.copytree(src,dst,ignore=shutil.ignore_patterns("target"))
dest=a.checkout/"crates/plybyte-sealed-experiment"
assert not dest.exists()
shutil.copytree(root/"crates/plybyte-sealed-experiment",dest,ignore=shutil.ignore_patterns("target"))
if a.kind in ("p3","combined"):
    if a.kind=="combined":
        assert a.index_checkout
        index=a.checkout/"crates/plybyte-index-lab"
        shutil.copytree(a.index_checkout/"crates/plybyte-index-lab",index,ignore=shutil.ignore_patterns("target"))
        manifest=a.checkout/"Cargo.toml"
        text=manifest.read_text()
        marker='"crates/plybyte-conformance"]'
        assert text.count(marker)==1
        manifest.write_text(text.replace(marker,'"crates/plybyte-conformance", "crates/plybyte-index-lab"]'))
        shutil.copyfile(root/"benchmarks/p2/integration/p1_p3_composed.rs",dest/"examples/p1_p3_composed.rs")
    support=dest/"examples/support"
    support.mkdir()
    shutil.copyfile(root/"benchmarks/p2/integration/p3_cases.rs",support/"p3_cases.rs")
    shutil.copyfile(root/"benchmarks/p2/integration/p3_join.rs",dest/"tests/p3_join.rs")
    shutil.copyfile(root/"benchmarks/p2/integration/p3_composed.rs",dest/"examples/p3_composed.rs")
    with (dest/"Cargo.toml").open("a") as f:
        f.write('\nplybyte-index-lab = { path = "../plybyte-index-lab", features = ["experiments"] }\n')
if a.kind in ("p1","combined"):
    shutil.copyfile(root/"benchmarks/p2/integration/p1_read.rs",dest/"examples/p1_read.rs")
    with (dest/"Cargo.toml").open("a") as f:
        features=', features = ["duckdb-engine"]' if a.kind=="p1" else ''
        f.write('\nplybyte-transactional-experiments = { path = "../../research/transactional-storage"'+features+' }\n')
