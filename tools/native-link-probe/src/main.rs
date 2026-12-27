use plybyte::{Cancel, GameId, NativeDatabase, NativeOptions, ProfileOptions};
use sha2::{Digest, Sha256};
use std::{
    ffi::CString,
    io::Cursor,
    path::Path,
    ptr,
    time::{SystemTime, UNIX_EPOCH},
};

fn sha256_file(path: &Path) -> String {
    let bytes = std::fs::read(path).expect("read db file for hash");
    format!("{:x}", Sha256::digest(&bytes))
}

fn c_path(path: &Path) -> CString {
    CString::new(path.to_str().expect("UTF-8 path")).expect("no NUL in path")
}

unsafe fn other_write(path: &Path, key: &[u8], val: &[u8]) {
    let p = c_path(path);
    let mut env = ptr::null_mut();
    assert_eq!(lmdb_master_sys::mdb_env_create(&mut env), 0);
    assert_eq!(lmdb_master_sys::mdb_env_set_mapsize(env, 16 << 20), 0);
    assert_eq!(
        lmdb_master_sys::mdb_env_open(env, p.as_ptr(), lmdb_master_sys::MDB_NOSUBDIR, 0o600),
        0
    );
    let mut txn = ptr::null_mut();
    assert_eq!(
        lmdb_master_sys::mdb_txn_begin(env, ptr::null_mut(), 0, &mut txn),
        0
    );
    let mut dbi = 0;
    assert_eq!(
        lmdb_master_sys::mdb_dbi_open(txn, ptr::null(), 0, &mut dbi),
        0
    );
    let mut k = lmdb_master_sys::MDB_val {
        mv_size: key.len(),
        mv_data: key.as_ptr() as *mut _,
    };
    let mut v = lmdb_master_sys::MDB_val {
        mv_size: val.len(),
        mv_data: val.as_ptr() as *mut _,
    };
    assert_eq!(lmdb_master_sys::mdb_put(txn, dbi, &mut k, &mut v, 0), 0);
    assert_eq!(lmdb_master_sys::mdb_txn_commit(txn), 0);
    lmdb_master_sys::mdb_env_close(env);
}

unsafe fn other_read(path: &Path, key: &[u8]) -> Vec<u8> {
    let p = c_path(path);
    let mut env = ptr::null_mut();
    assert_eq!(lmdb_master_sys::mdb_env_create(&mut env), 0);
    assert_eq!(lmdb_master_sys::mdb_env_set_mapsize(env, 16 << 20), 0);
    assert_eq!(
        lmdb_master_sys::mdb_env_open(
            env,
            p.as_ptr(),
            lmdb_master_sys::MDB_NOSUBDIR | lmdb_master_sys::MDB_RDONLY,
            0o600
        ),
        0
    );
    let mut txn = ptr::null_mut();
    assert_eq!(
        lmdb_master_sys::mdb_txn_begin(env, ptr::null_mut(), lmdb_master_sys::MDB_RDONLY, &mut txn),
        0
    );
    let mut dbi = 0;
    assert_eq!(
        lmdb_master_sys::mdb_dbi_open(txn, ptr::null(), 0, &mut dbi),
        0
    );
    let mut k = lmdb_master_sys::MDB_val {
        mv_size: key.len(),
        mv_data: key.as_ptr() as *mut _,
    };
    let mut v = lmdb_master_sys::MDB_val {
        mv_size: 0,
        mv_data: ptr::null_mut(),
    };
    assert_eq!(lmdb_master_sys::mdb_get(txn, dbi, &mut k, &mut v), 0);
    let out = std::slice::from_raw_parts(v.mv_data as *const u8, v.mv_size).to_vec();
    lmdb_master_sys::mdb_txn_abort(txn);
    lmdb_master_sys::mdb_env_close(env);
    out
}

fn main() {
    let order = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "plybyte-first".into());
    unsafe {
        let (mut a, mut b, mut c) = (0, 0, 0);
        plybyte_lmdb_sys::pg_mdb_version(&mut a, &mut b, &mut c);
        println!("PlyByte expected 1.0.3 actual {a}.{b}.{c}");
        assert_eq!((a, b, c), (1, 0, 3), "PlyByte pg_mdb_version mismatch");
        assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));

        lmdb_master_sys::mdb_version(&mut a, &mut b, &mut c);
        println!("Other expected 0.9.70 actual {a}.{b}.{c}");
        assert_eq!((a, b, c), (0, 9, 70), "Other mdb_version mismatch");
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "plybyte-dual-lmdb-{order}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let pb_path = dir.join("masters.pbyte");
    let other_path = dir.join("other.lmdb");
    let cancel = Cancel::default();
    let opts = NativeOptions {
        map_bytes: 16 << 20,
        ..NativeOptions::default()
    };
    let pgn1 = "[Event \"Probe 1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[Result \"*\"]\n\n1. e4 e5 2. Nf3 Nc6 *\n";
    let pgn2 = "[Event \"Probe 2\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[Result \"*\"]\n\n1. d4 d5 2. c4 e6 *\n";

    // Step 1: PlyByte create/write/read/close
    let db = NativeDatabase::create(&pb_path, ProfileOptions::BALANCED, opts).unwrap();
    let r1 = db
        .import_pgn(Cursor::new(pgn1.as_bytes()), 8, &cancel)
        .unwrap();
    assert_eq!(r1.committed, 1);
    db.close();
    let pb_sha1 = sha256_file(&pb_path);

    // Step 2: Independent LMDB 0.9.70 create/write/read/close
    unsafe {
        other_write(&other_path, b"k1", b"val-0970-one");
        assert_eq!(other_read(&other_path, b"k1"), b"val-0970-one");
    }
    let other_sha1 = sha256_file(&other_path);
    assert_eq!(
        sha256_file(&pb_path),
        pb_sha1,
        "0.9.70 modified PlyByte file"
    );

    // Step 3: Reopen PlyByte read-only, verify game 1, verify 0.9.70 file untouched
    let ro = NativeDatabase::open_read_only(&pb_path, opts).unwrap();
    ro.read(&cancel, |s| {
        assert_eq!(s.count()?, 1);
        assert_eq!(
            s.game(GameId(1))?.header.white.name.as_deref(),
            Some("Alpha")
        );
        Ok(())
    })
    .unwrap();
    ro.close();
    assert_eq!(
        sha256_file(&other_path),
        other_sha1,
        "PlyByte modified 0.9.70 file"
    );

    // Step 4: Write second record to both engines independently, reopen and verify both
    let db = NativeDatabase::open(&pb_path, opts).unwrap();
    let r2 = db
        .import_pgn(Cursor::new(pgn2.as_bytes()), 8, &cancel)
        .unwrap();
    assert_eq!(r2.committed, 1);
    db.close();
    let pb_sha2 = sha256_file(&pb_path);
    assert_eq!(sha256_file(&other_path), other_sha1);

    unsafe {
        other_write(&other_path, b"k2", b"val-0970-two");
        assert_eq!(other_read(&other_path, b"k1"), b"val-0970-one");
        assert_eq!(other_read(&other_path, b"k2"), b"val-0970-two");
    }
    let other_sha2 = sha256_file(&other_path);
    assert_eq!(sha256_file(&pb_path), pb_sha2);

    let ro = NativeDatabase::open_read_only(&pb_path, opts).unwrap();
    ro.read(&cancel, |s| {
        assert_eq!(s.count()?, 2);
        assert_eq!(
            s.game(GameId(1))?.header.white.name.as_deref(),
            Some("Alpha")
        );
        assert_eq!(
            s.game(GameId(2))?.header.white.name.as_deref(),
            Some("Gamma")
        );
        assert_eq!(s.verify()?, 2);
        Ok(())
    })
    .unwrap();
    ro.close();
    assert_eq!(sha256_file(&other_path), other_sha2);

    let _ = std::fs::remove_dir_all(&dir);
    println!("DUAL_LMDB_COEXISTENCE_OK order={order} plybyte_ver=1.0.3 other_ver=0.9.70 pb_games=2 other_keys=2");
}
