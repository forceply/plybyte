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
