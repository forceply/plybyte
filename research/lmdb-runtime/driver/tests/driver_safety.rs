use plybyte_lmdb_driver_experiment::{Env, SharedReadEnv};
use std::{ffi::CStr, path::PathBuf, sync::Barrier};
const MAP: usize = 1024 * 1024 * 1024;
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "p6-driver-safety-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn bounded_concurrent_readers_and_reuse() {
    let dir = Scratch::new();
    let path = dir.0.join("db");
    {
        let mut env = unsafe { Env::open(&path) }.unwrap();
        let mut t = env.write().unwrap();
        for k in 0..2048u64 {
            let data = vec![(k % 251) as u8; 32 + (k % 31) as usize];
            t.put_reserved(k, &data, true).unwrap();
        }
        t.commit().unwrap();
    }
    let env = unsafe {
        SharedReadEnv::open(
            &path,
            CStr::from_bytes_with_nul(b"records\0").unwrap(),
            MAP,
            4,
        )
    }
    .unwrap();
    let ready = Barrier::new(5);
    let release = Barrier::new(5);
    std::thread::scope(|s| {
        for worker in 0..4u64 {
            let (env, ready, release) = (&env, &ready, &release);
            s.spawn(move || {
                let r = env.read().unwrap();
                ready.wait();
                release.wait();
                for k in (worker..2048).step_by(4) {
                    assert_eq!(
                        r.get(k).unwrap().unwrap(),
                        vec![(k % 251) as u8; 32 + (k % 31) as usize]
                    );
                }
                let mut c = r.cursor().unwrap();
                let mut rows = 0;
                while let Some((_, v)) = c.next().unwrap() {
                    assert!(!v.is_empty());
                    rows += 1;
                }
                assert_eq!(rows, 2048);
            });
        }
        ready.wait();
        assert_eq!(env.active_readers(), 4);
        assert_eq!(env.read().err(), Some(raw::MDB_READERS_FULL));
        release.wait();
    });
    assert_eq!(env.active_readers(), 0);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _r = env.read().unwrap();
        panic!("reader unwind");
    }));
    assert!(panic.is_err());
    assert_eq!(env.active_readers(), 0);
    for _ in 0..64 {
        let r = env.read().unwrap();
        assert!(r.get(99999).unwrap().is_none());
    }
    assert_eq!(env.active_readers(), 0);
    drop(env);
    let mut env = unsafe { Env::open(&path) }.unwrap();
    assert_eq!(env.read().unwrap().get(0).unwrap().unwrap(), [0u8; 32]);
}

#[test]
fn forgotten_transaction_is_quarantined() {
    // Run the deliberate native leak in a short-lived process so the OS
    // reclaims native resources before its fixture directory is deleted.
    const CHILD: &str = "PLYBYTE_P6_FORGET_TEST";
    if let Some(path) = std::env::var_os(CHILD) {
        let path = std::path::Path::new(&path);
        let mut env = unsafe { Env::open(path) }.unwrap();
        let mut w = env.write().unwrap();
        w.put(1, b"uncommitted", false).unwrap();
        std::mem::forget(w);
        assert_eq!(env.write().err(), Some(raw::MDB_BAD_TXN));
        assert_eq!(env.read().err(), Some(raw::MDB_BAD_TXN));
        drop(env);
        return;
    }
    let dir = Scratch::new();
    let path = dir.0.join("forgotten-db");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("forgotten_transaction_is_quarantined")
        .env(CHILD, &path)
        .status()
        .unwrap();
    assert!(status.success());
    // Child exited with a forgotten write; reopening must permit a new
    // durable write without publishing the child's uncommitted record.
    let mut env = unsafe { Env::open(&path) }.unwrap();
    let mut w = env.write().unwrap();
    w.put(2, b"committed", false).unwrap();
    w.commit().unwrap();
    let r = env.read().unwrap();
    assert!(r.get(1).unwrap().is_none());
    assert_eq!(r.get(2).unwrap(), Some(b"committed".as_slice()));
}

#[test]
fn map_full_poison_resize_and_durable_retry() {
    let dir = Scratch::new();
    let path = dir.0.join("map-db");
    let mut env = unsafe { Env::open_with_map(&path, 1024 * 1024) }.unwrap();
    let mut w = env.write().unwrap();
    w.put(1, b"original", false).unwrap();
    w.commit().unwrap();
    let mut w = env.write().unwrap();
    w.put(1, b"replacement", false).unwrap();
    let payload = vec![0x71; 128 * 1024];
    let mut failure = None;
    for i in 2..128 {
        if let Err(e) = w.put_reserved(i, &payload, false) {
            failure = Some(e);
            break;
        }
    }
    assert_eq!(failure, Some(raw::MDB_MAP_FULL));
    assert_eq!(w.put(1, b"ignored", false).err(), failure);
    assert_eq!(w.commit().err(), failure);
    {
        let r = env.read().unwrap();
        assert_eq!(r.get(1).unwrap(), Some(b"original".as_slice()));
        assert!(r.get(2).unwrap().is_none());
    }
    assert_eq!(env.grow_map(512 * 1024).err(), Some(22));
    env.grow_map(16 * 1024 * 1024).unwrap();
    let mut w = env.write().unwrap();
    w.put_reserved(2, &payload, false).unwrap();
    w.commit().unwrap();
    drop(env);
    let mut env = unsafe { Env::open_with_map(&path, 16 * 1024 * 1024) }.unwrap();
    let r = env.read().unwrap();
    assert_eq!(r.get(2).unwrap().unwrap(), payload);
}

#[test]
fn seeded_transaction_model_fuzz() {
    use std::collections::BTreeMap;
    let dir = Scratch::new();
    let path = dir.0.join("fuzz-db");
    let mut env = unsafe { Env::open(&path) }.unwrap();
    let mut model = BTreeMap::<u64, Vec<u8>>::new();
    env.write().unwrap().commit().unwrap();
    let mut state = 0x735ebae198dc67f1_u64;
    fn random(s: &mut u64) -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }
    let lengths = [0, 1, 2, 31, 96, 4097, 22001];
    for round in 0..1024 {
        let mut expected = model.clone();
        let mut w = env.write().unwrap();
        for _ in 0..(1 + random(&mut state) % 12) {
            let key = random(&mut state) % 128;
            let op = random(&mut state) % 4;
            if op == 0 {
                assert_eq!(w.delete(key).unwrap(), expected.remove(&key).is_some());
            } else {
                let len = lengths[(random(&mut state) % lengths.len() as u64) as usize];
                let data = (0..len)
                    .map(|_| random(&mut state) as u8)
                    .collect::<Vec<_>>();
                if op == 1 {
                    w.put(key, &data, false).unwrap();
                } else {
                    w.put_reserved(key, &data, false).unwrap();
                }
                expected.insert(key, data);
            }
        }
        if random(&mut state) % 3 == 0 {
            drop(w);
        } else {
            w.commit().unwrap();
            model = expected;
        }
        {
            let r = env.read().unwrap();
            let mut cursor = r.cursor().unwrap();
            for (key, value) in &model {
                let (k, v) = cursor.next().unwrap().unwrap();
                assert_eq!(k, key.to_be_bytes());
                assert_eq!(v, value);
                assert_eq!(r.get(*key).unwrap(), Some(value.as_slice()));
            }
            assert!(cursor.next().unwrap().is_none());
        }
        if round % 64 == 63 {
            drop(env);
            env = unsafe { Env::open(&path) }.unwrap();
        }
    }
    let mut w = env.write().unwrap();
    // The append fast path rejects an out-of-order key. The entire batch
    // must roll back even when the caller tries to commit after an error.
    w.put(999, b"first", true).unwrap();
    let error = w.put_reserved(998, b"bad append", true).unwrap_err();
    assert_eq!(error, raw::MDB_KEYEXIST);
    assert_eq!(w.commit().unwrap_err(), error);
    assert!(env.read().unwrap().get(999).unwrap().is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn failed_native_resize_quarantines_environment() {
    // A private child with a 256 MiB address-space ceiling forces a real
    // mmap failure without allocating or filling the host filesystem.
    const CHILD: &str = "PLYBYTE_P6_RESIZE_FAILURE";
    if let Some(path) = std::env::var_os(CHILD) {
        let path = std::path::Path::new(&path);
        let mut env = unsafe { Env::open_with_map(path, 1024 * 1024) }.unwrap();
        let mut w = env.write().unwrap();
        w.put(1, b"committed", false).unwrap();
        w.commit().unwrap();
        let rc = env.grow_map(512 * 1024 * 1024).unwrap_err();
        assert_eq!(rc, 12); // Linux ENOMEM from mmap
        assert_eq!(env.read().err(), Some(rc));
        assert_eq!(env.write().err(), Some(rc));
        assert_eq!(env.grow_map(4 * 1024 * 1024).err(), Some(rc));
        drop(env);
        let mut env = unsafe { Env::open_with_map(path, 4 * 1024 * 1024) }.unwrap();
        assert_eq!(
            env.read().unwrap().get(1).unwrap(),
            Some(b"committed".as_slice())
        );
        return;
    }
    let dir = Scratch::new();
    let path = dir.0.join("resize-failure-db");
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg("ulimit -v 262144; exec \"$@\"")
        .arg("p6")
        .arg(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("failed_native_resize_quarantines_environment")
        .env(CHILD, &path)
        .status()
        .unwrap();
    assert!(status.success());
}
