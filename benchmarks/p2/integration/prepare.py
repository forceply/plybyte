"""Prepare disposable checked-out integration trees, never an agent worktree."""
import argparse, pathlib, shutil
p=argparse.ArgumentParser();p.add_argument("kind",choices=["p1","p3"]);p.add_argument("checkout",type=pathlib.Path);a=p.parse_args()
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
if a.kind=="p3":
    shutil.copyfile(root/"benchmarks/p2/integration/p3_join.rs",dest/"tests/p3_join.rs")
    shutil.copyfile(root/"benchmarks/p2/integration/p3_composed.rs",dest/"examples/p3_composed.rs")
    with (dest/"Cargo.toml").open("a") as f:
        f.write('\nplybyte-index-lab = { path = "../plybyte-index-lab", features = ["experiments"] }\n')
else:
    p1=a.checkout/"research/transactional-storage"
    shutil.copyfile(root/"benchmarks/p2/integration/p1_read.rs",dest/"examples/p1_read.rs")
    shutil.copyfile(root/"benchmarks/p2/integration/p2_readonly.rs",p1/"src/p2_readonly.rs")
    f=p1/"src/lib.rs";s=f.read_text()
    marker="    impl Lmdb {"
    assert s.count(marker)==1
    s=s.replace(marker,marker+'''
        pub fn open_readonly(path: &Path) -> Result<Self> {
            // SAFETY: caller owns the disposable database, writer has closed;
            // no truncation or replacement while any reader is alive.
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(usize::try_from(8u64 * 1024 * 1024 * 1024).unwrap_or(512 * 1024 * 1024))
                    .max_dbs(2)
                    .flags(heed::EnvFlags::READ_ONLY)
                    .open(path)?
            };
            let t = env.read_txn()?;
            let db = env.open_database(&t, Some("games"))?.ok_or("missing games database")?;
            t.commit()?;
            Ok(Self { env, db })
        }
''')
    f.write_text(s+'\npub mod p2_readonly;\n')
    with (dest/"Cargo.toml").open("a") as f:
        f.write('\nplybyte-transactional-experiments = { path = "../../research/transactional-storage", features = ["duckdb-engine"] }\n')
