//! Paired synthetic-driver microbenchmark.
use heed::{
    byteorder::BigEndian,
    types::{Bytes, U64},
    EnvFlags, EnvOpenOptions,
};
use plybyte_lmdb_driver_experiment::Env;
use std::{hint::black_box, path::Path, time::Instant};
const MAP: usize = 1024 * 1024 * 1024;
fn payload(k: u64) -> [u8; 96] {
    let mut v = [0; 96];
    v[..8].copy_from_slice(&k.to_le_bytes());
    v
}
fn read_id(v: &[u8]) -> u64 {
    assert_eq!(v.len(), 96);
    u64::from_le_bytes(v[..8].try_into().unwrap())
}
fn raw_run(path: &Path, keys: &[u64], n: u64) -> (u128, u128) {
    let mut env = unsafe { Env::open(path) }.unwrap();
    let r = env.read().unwrap();
    assert!(r.get(n).unwrap().is_none());
    let t = Instant::now();
    let mut s = 0;
    for &k in keys {
        s += read_id(black_box(r.get(black_box(k)).unwrap().unwrap()));
    }
    let get = t.elapsed().as_nanos();
    assert_eq!(s, keys.iter().sum());
    let mut c = r.cursor().unwrap();
    let t = Instant::now();
    let mut i = 0u64;
    while let Some((k, v)) = c.next().unwrap() {
        assert_eq!(k, i.to_be_bytes());
        assert_eq!(read_id(black_box(v)), i);
        i += 1;
    }
    let scan = t.elapsed().as_nanos();
    assert_eq!(i, n);
    (get, scan)
}
fn heed_run(path: &Path, keys: &[u64], n: u64, typed: bool) -> (u128, u128) {
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(MAP)
            .max_dbs(4)
            .flags(EnvFlags::NO_SUB_DIR)
            .open(path)
    }
    .unwrap();
    let r = env.read_txn().unwrap();
    let (get, scan) = if typed {
        let db = env
            .open_database::<U64<BigEndian>, Bytes>(&r, Some("records"))
            .unwrap()
            .unwrap();
        assert!(db.get(&r, &n).unwrap().is_none());
        let t = Instant::now();
        let mut s = 0;
        for k in keys {
            s += read_id(black_box(db.get(&r, black_box(k)).unwrap().unwrap()));
        }
        let get = t.elapsed().as_nanos();
        assert_eq!(s, keys.iter().sum());
        let t = Instant::now();
        let mut i = 0u64;
        for item in db.iter(&r).unwrap() {
            let (k, v) = item.unwrap();
            assert_eq!(k, i);
            assert_eq!(read_id(black_box(v)), i);
            i += 1;
        }
        let scan = t.elapsed().as_nanos();
        assert_eq!(i, n);
        (get, scan)
    } else {
        let db = env
            .open_database::<Bytes, Bytes>(&r, Some("records"))
            .unwrap()
            .unwrap();
        assert!(db.get(&r, &n.to_be_bytes()).unwrap().is_none());
        let t = Instant::now();
        let mut s = 0;
        for k in keys {
            s += read_id(black_box(
                db.get(&r, black_box(&k.to_be_bytes())).unwrap().unwrap(),
            ));
        }
        let get = t.elapsed().as_nanos();
        assert_eq!(s, keys.iter().sum());
        let t = Instant::now();
        let mut i = 0u64;
        for item in db.iter(&r).unwrap() {
            let (k, v) = item.unwrap();
            assert_eq!(k, i.to_be_bytes());
            assert_eq!(read_id(black_box(v)), i);
            i += 1;
        }
        let scan = t.elapsed().as_nanos();
        assert_eq!(i, n);
        (get, scan)
    };
    drop(r);
    env.prepare_for_closing().wait();
    (get, scan)
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: probe NEW-db count");
    let path = Path::new(&args[1]);
    assert!(!path.exists());
    let n: u64 = args[2].to_str().unwrap().parse().unwrap();
    assert!((1..=1_000_000).contains(&n));
    {
        let mut env = unsafe { Env::open(path) }.unwrap();
        let mut w = env.write().unwrap();
        for k in 0..n {
            w.put(k, &payload(k), true).unwrap();
        }
        w.commit().unwrap();
        {
            let mut w = env.write().unwrap();
            w.put(n, &payload(n), true).unwrap();
        } // rollback
        assert!(env.read().unwrap().get(n).unwrap().is_none());
        {
            let mut w = env.write().unwrap();
            w.put_reserved(n, &payload(n), true).unwrap();
            w.commit().unwrap();
        }
        assert_eq!(
            env.read().unwrap().get(n).unwrap(),
            Some(payload(n).as_slice())
        );
        {
            let mut w = env.write().unwrap();
            assert!(w.delete(n).unwrap());
            assert!(!w.delete(n).unwrap());
            w.commit().unwrap();
        }
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut w = env.write().unwrap();
            w.put_reserved(n, &payload(n), true).unwrap();
            panic!("rollback fixture");
        }));
        assert!(panic.is_err());
        assert!(env.read().unwrap().get(n).unwrap().is_none());
    }
    let mut x = 0x7c2629fu64;
    let keys: Vec<_> = (0..100_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        })
        .collect();
    for pair in 0..9 {
        for arm in 0..3 {
            let arm = (arm + pair) % 3;
            let (label, (get, scan)) = match arm {
                0 => ("heed-typed", heed_run(path, &keys, n, true)),
                1 => ("heed-bytes", heed_run(path, &keys, n, false)),
                _ => ("specialized", raw_run(path, &keys, n)),
            };
            println!("{{\"pair\":{},\"arm\":\"{}\",\"records\":{},\"lookups\":{},\"get_ns\":{},\"scan_ns\":{}}}",pair,label,n,keys.len(),get,scan);
        }
    }
}
