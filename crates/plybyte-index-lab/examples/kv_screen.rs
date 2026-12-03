//! Direct posting lookup only. No production database or transaction manager.
use heed::{types::Bytes, EnvOpenOptions};
use plybyte_core::*;
use plybyte_index_lab::*;
use redb::{Database, TableDefinition};
use std::{
    fs,
    hint::black_box,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
type AnyResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TABLE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("postings");
const MANIFEST: &[u8] = b"p3-snapshot";
fn manifest(id: SnapshotId) -> Vec<u8> {
    let mut b = id.source.to_vec();
    b.extend(id.generation.to_le_bytes());
    b
}
struct Scratch(PathBuf);
impl Scratch {
    fn new(root: &Path) -> AnyResult<Self> {
        let p = root.join(format!(
            "p3-kv-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&p)?;
        Ok(Self(p))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn measure(mut f: impl FnMut() -> AnyResult<Vec<Hit>>, expected: &[Hit]) -> AnyResult<Vec<u64>> {
    assert_eq!(f()?, expected);
    let mut times = vec![];
    for _ in 0..30 {
        let t = Instant::now();
        let actual = f()?;
        times.push(t.elapsed().as_nanos() as u64);
        assert_eq!(black_box(actual), expected);
    }
    Ok(times)
}
fn run(n: usize, root: &Path) -> AnyResult<serde_json::Value> {
    let scratch = Scratch::new(root)?;
    let id = SnapshotId {
        source: [2; 16],
        generation: 1,
    };
    let c = Cancel::default();
    let games: Vec<_> = (0..n)
        .map(|i| {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId(i as u64 + 1);
            g
        })
        .collect();
    let idx = Index::build(id, games.iter().cloned(), Mode::Adaptive, &c)?;
    let start = Start::Standard;
    let missing = Start::Fen {
        fen: "4k3/8/8/8/8/8/8/4K3 w - - 0 1".into(),
        chess960: false,
    };
    let key = Index::exact_key(&start)?;
    let missing = Index::exact_key(&missing)?;
    let q = PositionQuery {
        position: Position::Exact(start),
        scope: Scope::AllVariations,
        occurrences: Occurrences::All,
    };
    let expected: Vec<_> = games
        .iter()
        .flat_map(|g| plybyte_conformance::position_hits(g, &q, &c).unwrap())
        .collect();
    let token = manifest(id);
    let path = scratch.0.join("postings.redb");
    let t = Instant::now();
    let redb = Database::create(&path)?;
    let tx = redb.begin_write()?;
    {
        let mut table = tx.open_table(TABLE)?;
        table.insert(MANIFEST, token.as_slice())?;
        idx.visit_packed(&c, |k, v| {
            table
                .insert(k.as_slice(), v)
                .map_err(|e| Error::Io(e.to_string()))?;
            Ok(())
        })?;
    }
    tx.commit()?;
    let redb_build = t.elapsed().as_nanos() as u64;
    let redb_bytes = fs::metadata(&path)?.len();
    let redb_lookup = || -> AnyResult<Vec<Hit>> {
        let read = redb.begin_read()?;
        let table = read.open_table(TABLE)?;
        if table
            .get(MANIFEST)?
            .ok_or(Error::Corrupt("no manifest".into()))?
            .value()
            != token.as_slice()
        {
            return Err(Error::Conflict.into());
        }
        Ok(match table.get(key.as_slice())? {
            Some(v) => Index::decode_posting(v.value(), &c)?,
            None => vec![],
        })
    };
    let redb_ns = measure(redb_lookup, &expected)?;
    {
        let read = redb.begin_read()?;
        let table = read.open_table(TABLE)?;
        assert!(table.get(missing.as_slice())?.is_none());
    }
    drop(redb);
    let lmdb_path = scratch.0.join("lmdb");
    fs::create_dir(&lmdb_path)?;
    let t = Instant::now();
    // SAFETY: fresh private directory, exclusive environment owner, no external
    // file modification, fixed map size, all transactions and env drop before Scratch.
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(64 * 1024 * 1024)
            .max_dbs(1)
            .open(&lmdb_path)?
    };
    let mut write = env.write_txn()?;
    let table: heed::Database<Bytes, Bytes> = env.create_database(&mut write, None)?;
    table.put(&mut write, MANIFEST, &token)?;
    idx.visit_packed(&c, |k, v| {
        table
            .put(&mut write, &k, v)
            .map_err(|e| Error::Io(e.to_string()))?;
        Ok(())
    })?;
    write.commit()?;
    let lmdb_build = t.elapsed().as_nanos() as u64;
    let lmdb_bytes = fs::metadata(lmdb_path.join("data.mdb"))?.len();
    let lmdb_lookup = || -> AnyResult<Vec<Hit>> {
        let read = env.read_txn()?;
        if table.get(&read, MANIFEST)? != Some(token.as_slice()) {
            return Err(Error::Conflict.into());
        }
        Ok(match table.get(&read, &key)? {
            Some(v) => Index::decode_posting(v, &c)?,
            None => vec![],
        })
    };
    let lmdb_ns = measure(lmdb_lookup, &expected)?;
    {
        let read = env.read_txn()?;
        assert!(table.get(&read, &missing)?.is_none());
    }
    drop(env);
    Ok(
        serde_json::json!({"games":n,"positions":idx.position_count(),"common_occurrences":expected.len(),"redb":{"build_ns":redb_build,"file_bytes":redb_bytes,"lookup_decode_ns":redb_ns},"lmdb":{"build_ns":lmdb_build,"file_bytes":lmdb_bytes,"lookup_decode_ns":lmdb_ns},"notes":"synthetic repeated P0 sample game, exact full-key lookup + decode, fresh stores, warm read transactions, not complete query or crash test"}),
    )
}
fn main() -> AnyResult<()> {
    let mut args = std::env::args().skip(1);
    let n = args.next().map(|s| s.parse()).transpose()?.unwrap_or(2500);
    let root = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    println!("{}", serde_json::to_string_pretty(&run(n, &root)?)?);
    Ok(())
}
#[cfg(test)]
#[test]
fn kv_conformance() {
    run(12, &std::env::temp_dir()).unwrap();
}
