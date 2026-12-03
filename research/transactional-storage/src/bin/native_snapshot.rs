//! Native MVCC/read-transaction isolation control, with a committed writer
//! while the original read transaction remains open.
use plybyte_transactional_experiments::Result;
use std::path::Path;
#[cfg(feature = "sqlite")]
fn sqlite_test(path: &Path) -> Result<()> {
    use rusqlite::Connection;
    let writer = Connection::open(path)?;
    writer.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; CREATE TABLE t (id INTEGER PRIMARY KEY,v INTEGER); INSERT INTO t VALUES (1,10),(2,20);")?;
    let reader = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let value = |c: &Connection| -> Result<i64> {
        Ok(c.query_row("SELECT sum(v) FROM t", [], |r| r.get(0))?)
    };
    reader.execute_batch("BEGIN;")?;
    assert_eq!(value(&reader)?, 30);
    writer.execute_batch("BEGIN; UPDATE t SET v=v+1; COMMIT;")?;
    assert_eq!(value(&reader)?, 30);
    reader.execute_batch("COMMIT;")?;
    assert_eq!(value(&reader)?, 32);
    assert!(reader.execute_batch("DELETE FROM t").is_err());
    Ok(())
}
#[cfg(feature = "duckdb-engine")]
fn duck_test(path: &Path) -> Result<()> {
    use duckdb::Connection;
    let writer = Connection::open(path)?;
    writer.execute_batch(
        "CREATE TABLE t (id INTEGER PRIMARY KEY,v INTEGER); INSERT INTO t VALUES (1,10),(2,20);",
    )?;
    let reader = writer.try_clone()?;
    let value = |c: &Connection| -> Result<i64> {
        Ok(c.query_row("SELECT CAST(sum(v) AS BIGINT) FROM t", [], |r| r.get(0))?)
    };
    reader.execute_batch("BEGIN TRANSACTION;")?;
    assert_eq!(value(&reader)?, 30);
    writer.execute_batch("BEGIN TRANSACTION; UPDATE t SET v=v+1; COMMIT;")?;
    assert_eq!(value(&reader)?, 30);
    reader.execute_batch("COMMIT;")?;
    assert_eq!(value(&reader)?, 32);
    drop(reader);
    drop(writer);
    let reader = Connection::open_with_flags(
        path,
        duckdb::Config::default().access_mode(duckdb::AccessMode::ReadOnly)?,
    )?;
    assert_eq!(value(&reader)?, 32);
    assert!(reader.execute_batch("DELETE FROM t").is_err());
    Ok(())
}
#[cfg(feature = "redb-engine")]
fn redb_test(path: &Path) -> Result<()> {
    use redb::{Database, Durability, TableDefinition};
    const T: TableDefinition<u64, u64> = TableDefinition::new("t");
    let db = Database::create(path)?;
    let mut w = db.begin_write()?;
    w.set_durability(Durability::Immediate);
    {
        let mut t = w.open_table(T)?;
        t.insert(1, 10)?;
        t.insert(2, 20)?;
    }
    w.commit()?;
    let r = db.begin_read()?;
    let t = r.open_table(T)?;
    assert_eq!(t.get(1)?.unwrap().value(), 10);
    let mut w = db.begin_write()?;
    w.set_durability(Durability::Immediate);
    {
        let mut t = w.open_table(T)?;
        t.insert(1, 11)?;
        t.remove(2)?;
    }
    w.commit()?;
    assert_eq!(t.get(1)?.unwrap().value(), 10);
    assert_eq!(t.get(2)?.unwrap().value(), 20);
    drop(t);
    drop(r);
    let r = db.begin_read()?;
    let t = r.open_table(T)?;
    assert_eq!(t.get(1)?.unwrap().value(), 11);
    assert!(t.get(2)?.is_none());
    // redb 2.6 has read transactions but not an OS-level read-only open API.
    Ok(())
}
#[cfg(feature = "lmdb")]
fn lmdb_test(path: &Path) -> Result<()> {
    use heed::{types::Bytes, Database, EnvFlags, EnvOpenOptions};
    std::fs::create_dir(path)?;
    // SAFETY: isolated fixture, no concurrent truncation or replacement.
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(16 * 1024 * 1024)
            .max_dbs(2)
            .open(path)?
    };
    let mut w = env.write_txn()?;
    let db: Database<Bytes, Bytes> = env.create_database(&mut w, Some("t"))?;
    db.put(&mut w, b"a", b"old")?;
    db.put(&mut w, b"b", b"old")?;
    w.commit()?;
    let r = env.read_txn()?;
    assert_eq!(db.get(&r, b"a")?, Some(b"old".as_slice()));
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut w = env.write_txn().unwrap();
                db.put(&mut w, b"a", b"new").unwrap();
                db.delete(&mut w, b"b").unwrap();
                w.commit().unwrap();
            })
            .join()
            .unwrap();
    });
    assert_eq!(db.get(&r, b"a")?, Some(b"old".as_slice()));
    assert_eq!(db.get(&r, b"b")?, Some(b"old".as_slice()));
    drop(r);
    let r = env.read_txn()?;
    assert_eq!(db.get(&r, b"a")?, Some(b"new".as_slice()));
    assert!(db.get(&r, b"b")?.is_none());
    drop(r);
    env.prepare_for_closing().wait();
    // SAFETY: native read-only access to exclusively owned fixture.
    let ro = unsafe {
        EnvOpenOptions::new()
            .max_dbs(2)
            .flags(EnvFlags::READ_ONLY)
            .open(path)?
    };
    let r = ro.read_txn()?;
    let db: Database<Bytes, Bytes> = ro.open_database(&r, Some("t"))?.ok_or("missing table")?;
    assert_eq!(db.get(&r, b"a")?, Some(b"new".as_slice()));
    drop(r);
    assert!(ro.write_txn().is_err());
    Ok(())
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let path = Path::new(&a[2]);
    assert!(!path.exists());
    match a[1].as_str() {
        #[cfg(feature = "sqlite")]
        "sqlite-full" | "sqlite-optimized" | "sqlite-native" => sqlite_test(path)?,
        #[cfg(feature = "duckdb-engine")]
        "duckdb" => duck_test(path)?,
        #[cfg(feature = "redb-engine")]
        "redb" => redb_test(path)?,
        #[cfg(feature = "lmdb")]
        "lmdb" => lmdb_test(path)?,
        _ => return Err("unsupported engine".into()),
    }
    println!("{} native reader generation isolation: pass", a[1]);
    Ok(())
}
