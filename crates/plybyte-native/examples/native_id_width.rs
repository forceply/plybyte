//! Isolated native ID key-width experiment; not a production schema change.
use heed::{types::Bytes, Database, Env, EnvOpenOptions};
use serde_json::json;
use std::{hint::black_box, path::Path, time::Instant};

type Table = Database<Bytes, Bytes>;
type Any<T> = Result<T, Box<dyn std::error::Error>>;

fn key<const N: usize>(id: u64) -> [u8; N] {
    assert!(N == 4 || N == 8);
    assert!(N == 8 || u32::try_from(id).is_ok());
    id.to_be_bytes()[8 - N..].try_into().unwrap()
}
fn logical(k: &[u8]) -> u64 {
    match k.len() {
        4 => u64::from(u32::from_be_bytes(k.try_into().unwrap())),
        8 => u64::from_be_bytes(k.try_into().unwrap()),
        _ => panic!("unexpected key width"),
    }
}
fn value(id: u64, changed: bool) -> [u8; 48] {
    let mut v = [0; 48];
    v[..8].copy_from_slice(&id.to_le_bytes());
    v[8] = u8::from(changed);
    v[9..17].copy_from_slice(&id.wrapping_mul(0x9e3779b97f4a7c15).to_le_bytes());
    v
}
fn id_at(i: usize, n: usize, sparse: bool) -> u64 {
    if sparse {
        u64::from(u32::MAX) - (n - i) as u64 * 3
    } else {
        i as u64 + 1
    }
}
fn make<const N: usize>(path: &Path, n: usize, sparse: bool) -> Any<(Env, Table, u64)> {
    std::fs::create_dir(path)?;
    // Private directory per arm, with exclusive ownership of mapped files.
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(512 * 1024 * 1024)
            .max_dbs(2)
            .open(path)?
    };
    let start = Instant::now();
    let mut txn = env.write_txn()?;
    let db = env.create_database::<Bytes, Bytes>(&mut txn, Some("headers"))?;
    txn.commit()?;
    for lo in (0..n).step_by(4096) {
        let mut txn = env.write_txn()?;
        for i in lo..n.min(lo + 4096) {
            let id = id_at(i, n, sparse);
            db.put(&mut txn, &key::<N>(id), &value(id, false))?;
        }
        txn.commit()?;
    }
    env.force_sync()?;
    Ok((env, db, start.elapsed().as_nanos() as u64))
}
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    *seed
}
fn scan(env: &Env, db: Table, n: usize, sparse: bool) -> Any<u64> {
    let txn = env.read_txn()?;
    let start = Instant::now();
    let mut total = 0u64;
    let mut count = 0;
    for row in db.iter(&txn)? {
        let (k, v) = row?;
        let id = logical(k);
        assert_eq!(id, id_at(count, n, sparse));
        assert_eq!(id, u64::from_le_bytes(v[..8].try_into().unwrap()));
        total = total.wrapping_add(black_box(id));
        count += 1;
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    assert_eq!(count, n);
    black_box(total);
    Ok(elapsed)
}
fn point<const N: usize>(env: &Env, db: Table, ids: &[u64]) -> Any<u64> {
    let txn = env.read_txn()?;
    let start = Instant::now();
    for &id in ids {
        let v = db.get(&txn, &key::<N>(id))?.expect("present key");
        assert_eq!(id, u64::from_le_bytes(v[..8].try_into().unwrap()));
        black_box(v);
    }
    Ok(start.elapsed().as_nanos() as u64)
}
fn edit<const N: usize>(env: &Env, db: Table, ids: &[u64], changed: bool) -> Any<u64> {
    let start = Instant::now();
    let mut txn = env.write_txn()?;
    for &id in ids {
        db.put(&mut txn, &key::<N>(id), &value(id, changed))?;
    }
    txn.commit()?;
    env.force_sync()?;
    let elapsed = start.elapsed().as_nanos() as u64;
    let txn = env.read_txn()?;
    for &id in ids {
        assert_eq!(db.get(&txn, &key::<N>(id))?.unwrap(), &value(id, changed));
    }
    Ok(elapsed)
}
fn main() -> Any<()> {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let n: usize = args[2].parse()?;
    let sparse = match args[3].as_str() {
        "dense" => false,
        "near-u32-limit" => true,
        _ => panic!("ID distribution"),
    };
    let mut seed: u64 = args[4].parse()?;
    assert!((1000..=1_000_000).contains(&n));
    assert_eq!(logical(&key::<4>(u64::from(u32::MAX))), u64::from(u32::MAX));
    assert!(u32::try_from(u64::from(u32::MAX) + 1).is_err());
    assert_eq!(logical(&key::<8>(u64::MAX)), u64::MAX);
    std::fs::create_dir(root)?;
    let (wide, wdb, wbuild) = make::<8>(&root.join("wide"), n, sparse)?;
    let (narrow, ndb, nbuild) = make::<4>(&root.join("narrow"), n, sparse)?;
    let stats = |env: &Env, db: Table| -> Any<serde_json::Value> {
        let txn = env.read_txn()?;
        let s = db.stat(&txn)?;
        assert_eq!(s.entries, n);
        assert_eq!(s.page_size, 4096);
        Ok(
            json!({"entries":s.entries,"page_size":s.page_size,"depth":s.depth,
            "branch_pages":s.branch_pages,"leaf_pages":s.leaf_pages,"overflow_pages":s.overflow_pages,
            "tree_bytes":(s.branch_pages+s.leaf_pages+s.overflow_pages) as u64*u64::from(s.page_size)}),
        )
    };
    let initial = json!({"wide":stats(&wide,wdb)?,"narrow":stats(&narrow,ndb)?});
    let mut samples = Vec::new();
    for rep in 0..32 {
        let ids: Vec<_> = (0..20_000)
            .map(|_| id_at((next(&mut seed) >> 32) as usize % n, n, sparse))
            .collect();
        let mut order = [0, 1, 2];
        for i in (1..order.len()).rev() {
            order.swap(i, (next(&mut seed) >> 32) as usize % (i + 1));
        }
        let mut rows = [
            serde_json::Value::Null,
            serde_json::Value::Null,
            serde_json::Value::Null,
        ];
        for arm in order {
            let (s, p) = if arm == 2 {
                (
                    scan(&narrow, ndb, n, sparse)?,
                    point::<4>(&narrow, ndb, &ids)?,
                )
            } else {
                (scan(&wide, wdb, n, sparse)?, point::<8>(&wide, wdb, &ids)?)
            };
            rows[arm] = json!({"scan_ns":s,"point_ns":p});
        }
        let changes = &ids[..512];
        let (w, b) = if next(&mut seed) >> 63 == 0 {
            (
                edit::<8>(&wide, wdb, changes, rep % 2 == 0)?,
                edit::<4>(&narrow, ndb, changes, rep % 2 == 0)?,
            )
        } else {
            let b = edit::<4>(&narrow, ndb, changes, rep % 2 == 0)?;
            let w = edit::<8>(&wide, wdb, changes, rep % 2 == 0)?;
            (w, b)
        };
        if rep >= 2 {
            samples
                .push(json!({"A":rows[0],"A2":rows[1],"B":rows[2],"write_A_ns":w,"write_B_ns":b}));
        }
    }
    let final_stats = json!({"wide":stats(&wide,wdb)?,"narrow":stats(&narrow,ndb)?});
    println!(
        "{}",
        json!({"records":n,"distribution":args[3],"seed":args[4],
        "initial":initial,"final":final_stats,"build_ns":{"A":wbuild,"B":nbuild},
        "samples":samples,"boundary_checked":true})
    );
    Ok(())
}
