//! Same-library typed-vs-raw read control. Not a production wrapper.
use heed::{types::Bytes, CommitOrAbort, EnvFlags, EnvOpenOptions};
use std::{
    ffi::{CStr, CString},
    fs,
    io::{self, Read},
    path::Path,
    ptr,
    time::Instant,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
fn read(p: &Path) -> R<Vec<(Vec<u8>, Vec<u8>)>> {
    let bytes = fs::read(p)?;
    let mut at = 0;
    let mut out = Vec::new();
    while at < bytes.len() {
        let k =
            u32::from_le_bytes(bytes.get(at..at + 4).ok_or("short key len")?.try_into()?) as usize;
        let v = u32::from_le_bytes(
            bytes
                .get(at + 4..at + 8)
                .ok_or("short value len")?
                .try_into()?,
        ) as usize;
        at += 8;
        if k != 8 || v > 32 * 1024 * 1024 {
            return Err("invalid fixture row".into());
        }
        let end = at
            .checked_add(k)
            .and_then(|i| i.checked_add(v))
            .ok_or("overflow")?;
        let row = bytes.get(at..end).ok_or("short row")?;
        out.push((row[..k].to_vec(), row[k..].to_vec()));
        at = end;
    }
    if out.is_empty() {
        return Err("empty fixture".into());
    }
    Ok(out)
}
fn measure<'a>(
    rows: &[(Vec<u8>, Vec<u8>)],
    mut get: impl FnMut(&[u8]) -> R<&'a [u8]>,
) -> R<Vec<u64>> {
    for (k, v) in rows {
        if get(k)? != v {
            return Err("header mismatch".into());
        }
    }
    let mut picks = Vec::new();
    let mut s = 20261204u64;
    for _ in 0..128 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        picks.push(&rows[(s % rows.len() as u64) as usize]);
    }
    let want = picks.iter().map(|(_, v)| v.len()).sum::<usize>();
    let mut ns = Vec::new();
    for _ in 0..100 {
        let mut total = 0usize;
        let t = Instant::now();
        for (k, _) in &picks {
            let v = std::hint::black_box(get(k)?);
            total += v.len();
        }
        ns.push(t.elapsed().as_nanos() as u64);
        if total != want {
            return Err("sample length mismatch".into());
        }
    }
    for (k, v) in picks {
        if get(k)? != v {
            return Err("post-measure mismatch".into());
        }
    }
    Ok(ns)
}
fn status(rc: i32) -> R<()> {
    if rc == 0 {
        Ok(())
    } else {
        let s = unsafe { CStr::from_ptr(raw::mdb_strerror(rc)) }.to_string_lossy();
        Err(format!("{rc}: {s}").into())
    }
}
fn raw_read(path: &Path, rows: &[(Vec<u8>, Vec<u8>)]) -> R<Vec<u64>> {
    // All borrowed values are consumed within the live read transaction.
    // Separate process mode; no duplicated env handles for the same path.
    let mut env = ptr::null_mut();
    let mut txn = ptr::null_mut();
    unsafe {
        status(raw::mdb_env_create(&mut env))?;
        let r = (|| -> R<Vec<u64>> {
            status(raw::mdb_env_set_maxdbs(env, 16))?;
            status(raw::mdb_env_set_maxreaders(env, 64))?;
            let path = CString::new(path.to_str().ok_or("non utf8 lab path")?)?;
            status(raw::mdb_env_open(
                env,
                path.as_ptr(),
                raw::MDB_NOSUBDIR | raw::MDB_RDONLY,
                0o600 as _,
            ))?;
            status(raw::mdb_txn_begin(
                env,
                ptr::null_mut(),
                raw::MDB_RDONLY,
                &mut txn,
            ))?;
            let mut dbi = 0;
            status(raw::mdb_dbi_open(txn, c"headers".as_ptr(), 0, &mut dbi))?;
            measure(rows, |k| {
                let mut key = raw::MDB_val {
                    mv_size: k.len(),
                    mv_data: k.as_ptr().cast_mut().cast(),
                };
                let mut v = raw::MDB_val {
                    mv_size: 0,
                    mv_data: ptr::null_mut(),
                };
                status(raw::mdb_get(txn, dbi, &mut key, &mut v))?;
                if v.mv_size == 0 {
                    return Ok(&[]);
                }
                Ok(std::slice::from_raw_parts(
                    v.mv_data.cast::<u8>(),
                    v.mv_size,
                ))
            })
        })();
        if !txn.is_null() {
            raw::mdb_txn_abort(txn);
        }
        raw::mdb_env_close(env);
        r
    }
}
fn main() -> R<()> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a.len() != 3 {
        return Err("MODE DB HEADER-FIXTURE".into());
    }
    let mode = a[0].as_str();
    let path = Path::new(&a[1]);
    let rows = read(Path::new(&a[2]))?;
    let version = heed::lmdb_version();
    println!(
        "{}",
        serde_json::json!({"native_version":version.string,"major":version.major,"minor":version.minor,"patch":version.patch,"mode":mode})
    );
    if mode == "raw" {
        println!(
            "{}",
            serde_json::json!({"samples_ns":raw_read(path,&rows)?,"batch":128,"verified":true})
        );
        return Ok(());
    }
    let create = mode == "create";
    if create {
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)?;
    }
    let env = unsafe {
        EnvOpenOptions::new()
            .max_dbs(16)
            .max_readers(64)
            .map_size(512 * 1024 * 1024)
            .flags(
                EnvFlags::NO_SUB_DIR
                    | if create {
                        EnvFlags::empty()
                    } else {
                        EnvFlags::READ_ONLY
                    },
            )
            .open(path)?
    };
    if create {
        let tx = env.write_txn()?;
        env.create_databases_and_commit(tx, |dbo, tx| -> R<_> {
            let db = dbo.create_database::<Bytes, Bytes>(tx, Some("headers"))?;
            for (k, v) in &rows {
                db.put(tx, k, v)?;
            }
            Ok(CommitOrAbort::<_, ()>::Commit(db))
        })?
        .unwrap_commit();
    } else {
        let tx = env.read_txn()?;
        let db = env
            .open_databases_and_commit(tx, |dbo, tx| -> R<_> {
                Ok(CommitOrAbort::<_, ()>::Commit(
                    dbo.open_database::<Bytes, Bytes>(tx, Some("headers"))?,
                ))
            })?
            .unwrap_commit()
            .ok_or("missing headers")?;
        let tx = env.read_txn()?;
        let samples = measure(&rows, |k| Ok(db.get(&tx, k)?.ok_or("missing header")?))?;
        println!(
            "{}",
            serde_json::json!({"samples_ns":samples,"batch":128,"verified":true})
        );
        if mode == "hold" {
            println!("READY");
            let mut b = [0];
            io::stdin().read_exact(&mut b)?;
            if db.get(&tx, &rows[0].0)? != Some(rows[0].1.as_slice()) {
                return Err("pinned read changed".into());
            }
        }
        drop(tx);
    }
    env.prepare_for_closing().wait();
    Ok(())
}
