#![no_main]
use libfuzzer_sys::fuzz_target;
use plybyte_lmdb_driver_experiment::Env;
use std::{collections::BTreeMap, path::PathBuf};

const MAP: usize = 32 * 1024 * 1024;
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir();
        for suffix in 0..1024 {
            let path = root.join(format!("p6-fuzz-{}-{suffix}", std::process::id()));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("scratch: {e}"),
            }
        }
        panic!("scratch namespace exhausted")
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fuzz_target!(|data: &[u8]| {
    // Bounded valid operations; not a malformed-native-file parser.
    // Six-byte commands choose op, key, length class, pattern and disposition.
    let scratch = Scratch::new();
    let path = scratch.0.join("db");
    let mut env = unsafe { Env::open_with_map(&path, MAP) }.unwrap();
    env.write().unwrap().commit().unwrap();
    let mut model = BTreeMap::<u64, Vec<u8>>::new();
    let commands: Vec<_> = data.chunks_exact(6).take(64).collect();
    for batch in commands.chunks(4) {
        let mut next = model.clone();
        let mut w = env.write().unwrap();
        let mut failure = None;
        for cmd in batch {
            let key = (cmd[1] % 32) as u64;
            let length = [0, 1, 31, 96, 511, 4097, 16385][cmd[2] as usize % 7];
            let value: Vec<u8> = (0..length)
                .map(|i| cmd[3].wrapping_add(i as u8).wrapping_mul(cmd[4] | 1))
                .collect();
            let op = cmd[0] % 5;
            if op == 0 {
                assert_eq!(w.delete(key).unwrap(), next.remove(&key).is_some());
            } else {
                let append = op >= 3;
                let valid = !append || next.last_key_value().is_none_or(|(k, _)| key > *k);
                let result = if op == 1 || op == 3 {
                    w.put(key, &value, append)
                } else {
                    w.put_reserved(key, &value, append)
                };
                if valid {
                    result.unwrap();
                    next.insert(key, value);
                } else {
                    let err = result.unwrap_err();
                    assert_eq!(w.put(key, &[], false).unwrap_err(), err);
                    failure = Some(err);
                    break;
                }
            }
        }
        if let Some(err) = failure {
            assert_eq!(w.commit().unwrap_err(), err);
        } else if batch[0][5] & 1 == 0 {
            w.commit().unwrap();
            model = next;
        } else {
            drop(w);
        }
        {
            let r = env.read().unwrap();
            let mut c = r.cursor().unwrap();
            for (key, value) in &model {
                let (k, v) = c.next().unwrap().unwrap();
                assert_eq!(k, key.to_be_bytes());
                assert_eq!(v, value);
            }
            assert!(c.next().unwrap().is_none());
            for key in 0..32 {
                let expected = model.get(&key).map(Vec::as_slice);
                assert_eq!(r.get(key).unwrap(), expected);
                assert_eq!(c.seek_exact(&key.to_be_bytes()).unwrap(), expected);
            }
        }
        if batch[0][5] & 2 != 0 {
            drop(env);
            env = unsafe { Env::open_with_map(&path, MAP) }.unwrap();
        }
    }
    drop(env);
    let mut env = unsafe { Env::open_with_map(&path, MAP) }.unwrap();
    let r = env.read().unwrap();
    for key in 0..32 {
        assert_eq!(r.get(key).unwrap(), model.get(&key).map(Vec::as_slice));
    }
});
