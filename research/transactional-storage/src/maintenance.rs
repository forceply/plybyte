//! Offline same-engine snapshot and restore control. The caller must own both
//! source and destination exclusively; no active connection or concurrent
//! publisher is allowed. P2 owns the general multi-generation publisher.
use crate::{open, open_readonly, Change, Result, Store};
use plybyte_core::GameId;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::Instant,
};
pub fn fingerprint(db: &dyn Store) -> Result<(u64, String)> {
    let mut digest = Sha256::new();
    let mut n = 0;
    db.scan(&mut |id, b| {
        digest.update(id.0.to_be_bytes());
        digest.update(b);
        n += 1;
        Ok(())
    })?;
    Ok((n, format!("{:x}", digest.finalize())))
}
pub fn bytes(p: &Path) -> Result<u64> {
    if p.is_dir() {
        let mut n = 0;
        for e in fs::read_dir(p)? {
            n += bytes(&e?.path())?;
        }
        Ok(n)
    } else {
        Ok(fs::metadata(p)?.len())
    }
}
fn append(p: &Path, s: &str) -> PathBuf {
    let mut a = p.as_os_str().to_owned();
    a.push(s);
    a.into()
}
fn sync_dir(p: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        File::open(p)?.sync_all()?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        Err("directory fsync unsupported".into())
    }
}
fn sync_tree(p: &Path) -> Result<()> {
    if p.is_dir() {
        for e in fs::read_dir(p)? {
            sync_tree(&e?.path())?;
        }
        sync_dir(p)
    } else {
        File::open(p)?.sync_all()?;
        Ok(())
    }
}
fn copy_closed(engine: &str, source: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        return Err("destination exists".into());
    }
    if engine.starts_with("lmdb") {
        fs::create_dir(dest)?;
        fs::copy(source.join("data.mdb"), dest.join("data.mdb"))?;
    } else {
        for suffix in ["-wal", ".wal", "-journal"] {
            let p = append(source, suffix);
            if p.exists() && fs::metadata(p)?.len() != 0 {
                return Err(format!("nonempty recovery sidecar: {suffix}").into());
            }
        }
        fs::copy(source, dest)?;
    }
    Ok(())
}
/// Writes a new generation directory, verifies before publication and syncs
/// directory entries. This is an offline single-publisher control only.
pub fn seal_closed(
    engine: &str,
    source: &Path,
    dest: &Path,
    expected: &(u64, String),
    before_publish: &mut dyn FnMut(),
) -> Result<(bool, u64)> {
    if dest.exists() {
        return Err("destination exists".into());
    }
    let staging = append(dest, ".staging");
    fs::create_dir(&staging)?;
    let body = staging.join("db");
    copy_closed(engine, source, &body)?;
    let (mut read, native) = open_readonly(engine, &body)?;
    assert!(read.apply(&[Change::Delete(GameId(1))], true).is_err());
    if &fingerprint(read.as_ref())? != expected {
        return Err("backup content differs".into());
    }
    drop(read);
    sync_tree(&staging)?;
    before_publish();
    if dest.exists() {
        return Err("destination exists".into());
    }
    fs::rename(&staging, dest)?;
    sync_dir(dest.parent().ok_or("destination has no parent")?)?;
    Ok((native, bytes(dest)?))
}
pub fn benchmark(engine: &str, path: &Path, games: &[Change], root: &Path) -> Result<Value> {
    let mut db = open(engine, path)?;
    let expected = fingerprint(db.as_ref())?;
    drop(db);
    let start = Instant::now();
    let seal = root.join("sealed-generation");
    let (native, seal_bytes) = seal_closed(engine, path, &seal, &expected, &mut || {})?;
    let seal_ns = start.elapsed().as_nanos() as u64;
    let start = Instant::now();
    let (read, _) = open_readonly(engine, &seal.join("db"))?;
    let reopen_ns = start.elapsed().as_nanos() as u64;
    let mut samples = vec![];
    for i in 0..500 {
        let Change::Put(id, b) = &games[(i * 7919) % games.len()] else {
            unreachable!()
        };
        let t = Instant::now();
        assert_eq!(
            crate::decode(&read.get(*id)?.ok_or("missing sealed game")?)?,
            crate::decode(b)?
        );
        samples.push(t.elapsed().as_nanos() as u64);
    }
    drop(read);
    let restore = root.join("restored");
    let start = Instant::now();
    copy_closed(engine, &seal.join("db"), &restore)?;
    let copy = open(engine, &restore)?;
    assert_eq!(fingerprint(copy.as_ref())?, expected);
    drop(copy);
    let restore_ns = start.elapsed().as_nanos() as u64;
    if restore.is_dir() {
        fs::remove_dir_all(&restore)?;
    } else {
        fs::remove_file(&restore)?;
    }
    fs::remove_dir_all(&seal)?;
    db = open(engine, path)?;
    let deletions: Vec<_> = games
        .iter()
        .step_by(4)
        .map(|c| match c {
            Change::Put(id, _) => Change::Delete(*id),
            _ => unreachable!(),
        })
        .collect();
    for c in deletions.chunks(500) {
        db.apply(c, true)?;
    }
    let remaining = fingerprint(db.as_ref())?;
    assert_eq!(remaining.0, expected.0 - deletions.len() as u64);
    drop(db);
    let before = bytes(path)?;
    db = open(engine, path)?;
    let start = Instant::now();
    let compact = root.join("compact-backup");
    let copy_compact = db.compact_backup(&compact)?;
    let in_place = if copy_compact { false } else { db.reclaim()? };
    drop(db);
    let compact_ns = start.elapsed().as_nanos() as u64;
    let compacted = if copy_compact { &compact } else { path };
    let after = bytes(compacted)?;
    let (r, _) = open_readonly(engine, compacted)?;
    assert_eq!(fingerprint(r.as_ref())?, remaining);
    drop(r);
    if copy_compact {
        fs::remove_dir_all(compact)?;
    }
    samples.sort_unstable();
    Ok(
        json!({"offline_seal_ns":seal_ns,"sealed_bytes":seal_bytes,"native_read_only":native,
        "readonly_reopen_ns":reopen_ns,"readonly_random_read_ns":samples,
        "restore_copy_verify_ns":restore_ns,"deleted":deletions.len(),"pre_compact_bytes":before,
        "post_compact_bytes":after,"compact_ns":compact_ns,"in_place":in_place,
        "compact_copy":copy_compact,"duckdb_checkpoint_only":engine.starts_with("duckdb")}),
    )
}
