//! Read-only physical-access benchmark over actual native PlyByte files.
//! This measures storage access, not the chess matcher or complete queries.
use heed::{types::Bytes, EnvFlags, EnvOpenOptions};
use plybyte_lmdb_driver_experiment::Env;
use sha2::{Digest, Sha256};
use std::{
    ffi::CString,
    hint::black_box,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::Instant,
};
const MAP: usize = 32 * 1024 * 1024 * 1024;
const TABLES: [&str; 3] = ["headers", "moves", "fragment-summary"];
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Summary {
    count: u64,
    bytes: u64,
    check: u64,
}
impl Summary {
    #[inline]
    fn add(&mut self, k: &[u8], v: &[u8]) {
        self.count += 1;
        self.bytes += v.len() as u64;
        let key = u64::from_be_bytes(k.try_into().expect("native GameId key"));
        self.check = self.check.wrapping_add(
            key ^ (v.len() as u64).rotate_left(11)
                ^ u64::from(*v.first().unwrap_or(&0))
                ^ (u64::from(*v.last().unwrap_or(&0)) << 8),
        );
    }
}
fn hash_row(h: &mut Sha256, k: &[u8], v: &[u8]) {
    h.update((k.len() as u64).to_le_bytes());
    h.update(k);
    h.update((v.len() as u64).to_le_bytes());
    h.update(v);
}
#[derive(PartialEq, Eq, Debug)]
struct Verification {
    summary: Summary,
    hash: String,
}
struct Timed {
    scan: Summary,
    lookup: Summary,
    scan_ns: u128,
    lookup_ns: u128,
}
fn raw(path: &Path, table: &str, keys: &[u64], verify: bool) -> (Timed, Option<Verification>) {
    // Private CI file, no other in-process env, fixed official 4KiB format.
    let mut env = unsafe { Env::open_readonly(path, MAP) }.unwrap();
    let r = env.read_named(&CString::new(table).unwrap()).unwrap();
    let mut scan = Summary::default();
    let mut lookup = Summary::default();
    let mut cur = r.cursor().unwrap();
    let t = Instant::now();
    while let Some((k, v)) = cur.next().unwrap() {
        scan.add(black_box(k), black_box(v));
    }
    let scan_ns = t.elapsed().as_nanos();
    drop(cur);
    let t = Instant::now();
    for &key in keys {
        if let Some(v) = r.get(black_box(key)).unwrap() {
            lookup.add(&key.to_be_bytes(), black_box(v));
        }
    }
    let lookup_ns = t.elapsed().as_nanos();
    let verification = if verify {
        let mut h = Sha256::new();
        let mut cur = r.cursor().unwrap();
        let mut summary = Summary::default();
        while let Some((k, v)) = cur.next().unwrap() {
            hash_row(&mut h, k, v);
            summary.add(k, v);
        }
        Some(Verification {
            summary,
            hash: format!("{:x}", h.finalize()),
        })
    } else {
        None
    };
    (
        Timed {
            scan,
            lookup,
            scan_ns,
            lookup_ns,
        },
        verification,
    )
}
fn heed(path: &Path, table: &str, keys: &[u64], verify: bool) -> (Timed, Option<Verification>) {
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(MAP)
            .max_dbs(16)
            .flags(EnvFlags::NO_SUB_DIR | EnvFlags::READ_ONLY)
            .open(path)
    }
    .unwrap();
    let r = env.read_txn().unwrap();
    let db = env
        .open_database::<Bytes, Bytes>(&r, Some(table))
        .unwrap()
        .unwrap();
    let mut scan = Summary::default();
    let mut lookup = Summary::default();
    let t = Instant::now();
    for item in db.iter(&r).unwrap() {
        let (k, v) = item.unwrap();
        scan.add(black_box(k), black_box(v));
    }
    let scan_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    for &key in keys {
        if let Some(v) = db.get(&r, black_box(&key.to_be_bytes())).unwrap() {
            lookup.add(&key.to_be_bytes(), black_box(v));
        }
    }
    let lookup_ns = t.elapsed().as_nanos();
    let verification = if verify {
        let mut h = Sha256::new();
        let mut summary = Summary::default();
        for item in db.iter(&r).unwrap() {
            let (k, v) = item.unwrap();
            hash_row(&mut h, k, v);
            summary.add(k, v);
        }
        Some(Verification {
            summary,
            hash: format!("{:x}", h.finalize()),
        })
    } else {
        None
    };
    drop(r);
    env.prepare_for_closing().wait();
    (
        Timed {
            scan,
            lookup,
            scan_ns,
            lookup_ns,
        },
        verification,
    )
}
fn run(path: &Path, n: u64) {
    assert!((1..=3_410_497).contains(&n));
    let v = heed::lmdb_version();
    assert_eq!((v.major, v.minor, v.patch), (1, 0, 3));
    let mut file = std::fs::File::open(path).unwrap();
    file.seek(SeekFrom::Start(4094)).unwrap();
    let mut marker = [0; 2];
    file.read_exact(&mut marker).unwrap();
    assert_eq!(marker, [0, 0]);
    let mut state = 0x7c2629f_u64;
    let keys: Vec<_> = (0..100_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % n + 1
        })
        .collect();
    for table in TABLES {
        let (h, hv) = heed(path, table, &keys, true);
        let (r, rv) = raw(path, table, &keys, true);
        assert_eq!(hv, rv);
        assert_eq!(h.scan, r.scan);
        assert_eq!(h.lookup, r.lookup);
        let verification = hv.unwrap();
        assert_eq!(verification.summary, h.scan);
        if table == "headers" {
            assert_eq!(h.scan.count, n);
            assert_eq!(h.lookup.count, keys.len() as u64);
        }
        assert!(h.scan.count > 0);
        println!("{{\"kind\":\"verification\",\"table\":\"{table}\",\"games\":{n},\"rows\":{},\"bytes\":{},\"sha256\":\"{}\"}}",h.scan.count,h.scan.bytes,verification.hash);
        for pair in 0..9 {
            for arm in 0..2 {
                let direct = (arm + pair) % 2 == 1;
                let (m, _) = if direct {
                    raw(path, table, &keys, false)
                } else {
                    heed(path, table, &keys, false)
                };
                assert_eq!(m.scan, h.scan);
                assert_eq!(m.lookup, h.lookup);
                let arm = if direct { "specialized" } else { "heed-bytes" };
                println!("{{\"kind\":\"sample\",\"table\":\"{table}\",\"games\":{n},\"pair\":{pair},\"arm\":\"{arm}\",\"rows\":{},\"bytes\":{},\"lookups\":{},\"hits\":{},\"scan_ns\":{},\"lookup_ns\":{}}}",m.scan.count,m.scan.bytes,keys.len(),m.lookup.count,m.scan_ns,m.lookup_ns);
            }
        }
    }
}
fn main() {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    if a.len() == 1 && a[0] == "--self-test" {
        let path = std::env::temp_dir().join(format!(
            "p6-chess-scan-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _scratch = Scratch(path.clone());
        let dbpath = path.join("fixture");
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(MAP)
                .max_dbs(16)
                .flags(EnvFlags::NO_SUB_DIR)
                .open(&dbpath)
        }
        .unwrap();
        let mut t = env.write_txn().unwrap();
        for (i, table) in TABLES.iter().enumerate() {
            let db = env
                .create_database::<Bytes, Bytes>(&mut t, Some(table))
                .unwrap();
            for k in 1..=1000u64 {
                db.put(
                    &mut t,
                    &k.to_be_bytes(),
                    &vec![k as u8; 20 + i * 31 + (k % 13) as usize],
                )
                .unwrap();
            }
        }
        t.commit().unwrap();
        env.prepare_for_closing().wait();
        run(&dbpath, 1000);
    } else {
        assert_eq!(a.len(), 2, "usage: chess_scan DATABASE EXPECTED_GAME_COUNT");
        run(Path::new(&a[0]), a[1].to_str().unwrap().parse().unwrap());
    }
}
