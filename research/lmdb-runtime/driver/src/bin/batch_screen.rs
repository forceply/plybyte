//! Bounded physical optimization screen. Not full chess query timing.
use heed::{types::Bytes, EnvFlags, EnvOpenOptions, PutFlags};
use plybyte_lmdb_driver_experiment::Env;
use sha2::{Digest, Sha256};
use std::{
    ffi::CString,
    hint::black_box,
    path::{Path, PathBuf},
    time::Instant,
};
const MAP: usize = 32 * 1024 * 1024 * 1024;
const ARMS: [&str; 5] = [
    "heed-random",
    "heed-sorted",
    "raw-random",
    "raw-sorted-get",
    "raw-sorted-cursor",
];
const WRITES: [&str; 5] = [
    "heed-put",
    "heed-append",
    "raw-put",
    "raw-append",
    "raw-reserve-append",
];
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scratch() -> Scratch {
    let p = std::env::temp_dir().join(format!(
        "p6-batch-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&p).unwrap();
    Scratch(p)
}
fn open(path: &Path, read: bool) -> heed::Env {
    unsafe {
        EnvOpenOptions::new()
            .map_size(MAP)
            .max_dbs(16)
            .flags(
                EnvFlags::NO_SUB_DIR
                    | if read {
                        EnvFlags::READ_ONLY
                    } else {
                        EnvFlags::empty()
                    },
            )
            .open(path)
    }
    .unwrap()
}
fn keys(n: u64, first: u64) -> Vec<u64> {
    let mut x = 0x735ebae198dc67f1_u64;
    (0..100_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            first + x % n
        })
        .collect()
}
fn marker(v: Option<&[u8]>) -> u64 {
    v.map_or(u64::MAX, |v| {
        v.len() as u64
            ^ u64::from(*v.first().unwrap_or(&0)).rotate_left(16)
            ^ u64::from(*v.last().unwrap_or(&0)).rotate_left(32)
    })
}
fn full(v: Option<&[u8]>) -> [u8; 32] {
    let mut h = Sha256::new();
    if let Some(v) = v {
        h.update([1]);
        h.update((v.len() as u64).to_le_bytes());
        h.update(v);
    } else {
        h.update([0]);
    }
    h.finalize().into()
}
fn process<T: Copy>(
    keys: &[u64],
    batch: usize,
    sorted: bool,
    zero: T,
    mut get: impl FnMut(u64) -> T,
) -> (Vec<T>, u128, u128) {
    // Include permutation construction, sorting and original-order restore
    // in the total. The lookup-only timer excludes sorting, not output writes.
    let t = Instant::now();
    let mut out = vec![zero; keys.len()];
    let mut lookup = 0;
    for (i, chunk) in keys.chunks(batch).enumerate() {
        if sorted {
            let mut order: Vec<_> = chunk
                .iter()
                .copied()
                .enumerate()
                .map(|(j, k)| (k, j))
                .collect();
            order.sort_unstable();
            let t = Instant::now();
            for (key, j) in order {
                out[i * batch + j] = get(key);
            }
            lookup += t.elapsed().as_nanos();
        } else {
            let t = Instant::now();
            for (j, key) in chunk.iter().enumerate() {
                out[i * batch + j] = get(*key);
            }
            lookup += t.elapsed().as_nanos();
        }
    }
    (out, t.elapsed().as_nanos(), lookup)
}
fn lookup<T: Copy>(
    path: &Path,
    table: &str,
    keys: &[u64],
    batch: usize,
    arm: usize,
    zero: T,
    mut read: impl FnMut(Option<&[u8]>) -> T,
) -> (Vec<T>, u128, u128) {
    if arm < 2 {
        let env = open(path, true);
        let r = env.read_txn().unwrap();
        let db = env
            .open_database::<Bytes, Bytes>(&r, Some(table))
            .unwrap()
            .unwrap();
        let v = process(keys, batch, arm == 1, zero, |k| {
            read(black_box(db.get(&r, &k.to_be_bytes()).unwrap()))
        });
        drop(r);
        env.prepare_for_closing().wait();
        v
    } else {
        let mut env = unsafe { Env::open_readonly(path, MAP) }.unwrap();
        let r = env.read_named(&CString::new(table).unwrap()).unwrap();
        if arm == 4 {
            let mut c = r.cursor().unwrap();
            process(keys, batch, true, zero, |k| {
                read(black_box(c.seek_exact(&k.to_be_bytes()).unwrap()))
            })
        } else {
            process(keys, batch, arm == 3, zero, |k| {
                read(black_box(r.get(k).unwrap()))
            })
        }
    }
}
fn write(path: &Path, rows: &[(u64, Vec<u8>)], arm: usize) -> (u128, u128) {
    if arm < 2 {
        let env = open(path, false);
        let mut w = env.write_txn().unwrap();
        let db = env
            .create_database::<Bytes, Bytes>(&mut w, Some("records"))
            .unwrap();
        w.commit().unwrap();
        let t = Instant::now();
        let mut commit_ns = 0;
        for batch in rows.chunks(128) {
            let mut w = env.write_txn().unwrap();
            for (k, v) in batch {
                if arm == 0 {
                    db.put(&mut w, &k.to_be_bytes(), v).unwrap();
                } else {
                    db.put_with_flags(&mut w, PutFlags::APPEND, &k.to_be_bytes(), v)
                        .unwrap();
                }
            }
            let c = Instant::now();
            w.commit().unwrap();
            commit_ns += c.elapsed().as_nanos();
        }
        let total = t.elapsed().as_nanos();
        env.prepare_for_closing().wait();
        (total, commit_ns)
    } else {
        let mut env = unsafe { Env::open(path) }.unwrap();
        env.write().unwrap().commit().unwrap();
        let t = Instant::now();
        let mut commit_ns = 0;
        for batch in rows.chunks(128) {
            let mut w = env.write().unwrap();
            for (k, v) in batch {
                if arm == 4 {
                    w.put_reserved(*k, v, true).unwrap();
                } else {
                    w.put(*k, v, arm == 3).unwrap();
                }
            }
            let c = Instant::now();
            w.commit().unwrap();
            commit_ns += c.elapsed().as_nanos();
        }
        (t.elapsed().as_nanos(), commit_ns)
    }
}
fn verify_write(path: &Path, rows: &[(u64, Vec<u8>)]) {
    let mut env = unsafe { Env::open(path) }.unwrap();
    let r = env.read().unwrap();
    let mut cur = r.cursor().unwrap();
    for (k, v) in rows {
        let (key, value) = cur.next().unwrap().unwrap();
        assert_eq!(key, k.to_be_bytes());
        assert_eq!(value, v);
    }
    assert!(cur.next().unwrap().is_none());
}
fn run(path: &Path, n: u64, first: u64, tables: &[&str]) {
    let keys = keys(n, first);
    let work = scratch();
    for table in tables {
        for batch in [128, 1024, 10000] {
            let expected = lookup(path, table, &keys, batch, 0, [0; 32], full).0;
            for arm in 1..5 {
                assert_eq!(
                    lookup(path, table, &keys, batch, arm, [0; 32], full).0,
                    expected
                );
            }
            let mut hash = Sha256::new();
            for v in expected {
                hash.update(v);
            }
            println!("{{\"kind\":\"verification\",\"table\":\"{table}\",\"batch\":{batch},\"lookups\":{},\"sha256\":\"{:x}\"}}",keys.len(),hash.finalize());
            let expected = lookup(path, table, &keys, batch, 0, 0, marker).0;
            for round in 0..5 {
                for i in 0..5 {
                    let arm = (i + round) % 5;
                    let (values, ns, lookup_ns) = lookup(path, table, &keys, batch, arm, 0, marker);
                    assert_eq!(values, expected);
                    println!("{{\"kind\":\"lookup\",\"table\":\"{table}\",\"batch\":{batch},\"round\":{round},\"arm\":\"{}\",\"lookups\":{},\"ns\":{ns},\"lookup_ns\":{lookup_ns}}}",ARMS[arm],keys.len());
                }
            }
        }
        // Use the exact real table values, ordered by the native key, and the
        // same 128-record durability cadence. Read and allocate fixture once.
        let env = open(path, true);
        let r = env.read_txn().unwrap();
        let db = env
            .open_database::<Bytes, Bytes>(&r, Some(table))
            .unwrap()
            .unwrap();
        let rows: Vec<_> = db
            .iter(&r)
            .unwrap()
            .take(25_000)
            .map(|v| {
                let (k, v) = v.unwrap();
                (u64::from_be_bytes(k.try_into().unwrap()), v.to_vec())
            })
            .collect();
        drop(r);
        env.prepare_for_closing().wait();
        for round in 0..3 {
            for i in 0..5 {
                let arm = (i + round) % 5;
                let folder = work.0.join("write");
                std::fs::create_dir(&folder).unwrap();
                let p = folder.join("db");
                let (ns, commit_ns) = write(&p, &rows, arm);
                verify_write(&p, &rows);
                let bytes = std::fs::metadata(&p).unwrap().len();
                println!("{{\"kind\":\"write\",\"table\":\"{table}\",\"round\":{round},\"arm\":\"{}\",\"rows\":{},\"batch\":128,\"ns\":{ns},\"commit_ns\":{commit_ns},\"bytes\":{bytes}}}",WRITES[arm],rows.len());
                std::fs::remove_dir_all(folder).unwrap();
            }
        }
    }
}
fn main() {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    if a.len() == 1 && a[0] == "--self-test" {
        let d = scratch();
        let p = d.0.join("source");
        let mut env = unsafe { Env::open(&p) }.unwrap();
        let mut w = env.write().unwrap();
        for k in 0..100_000u64 {
            w.put(k, &vec![k as u8; 16 + (k % 127) as usize], true)
                .unwrap();
        }
        w.commit().unwrap();
        drop(env);
        run(&p, 100_000, 0, &["records"]);
    } else {
        assert_eq!(a.len(), 2);
        let n: u64 = a[1].to_str().unwrap().parse().unwrap();
        assert!((1..=3_410_497).contains(&n));
        run(
            Path::new(&a[0]),
            n,
            1,
            &["headers", "moves", "fragment-summary"],
        );
    }
}
