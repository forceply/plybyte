// Proposed read-only extension to P1 Store. Included only in the isolated CI checkout.
// P1 owns the underlying implementation; no duplicate codecs or storage tables.
use super::*;
struct ReadOnly(Box<dyn Store>);
impl Store for ReadOnly {
    fn apply_observed(&mut self, _: &[Change], _: bool, _: &mut dyn FnMut()) -> Result<()> {
        Err("P2 read-only adapter rejects writes".into())
    }
    fn get(&self, id: GameId) -> Result<Option<Bytes>> {
        self.0.get(id)
    }
    fn scan(&self, visitor: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()> {
        self.0.scan(visitor)
    }
}
pub fn open_readonly(engine: &str, path: &Path) -> Result<Box<dyn Store>> {
    Ok(Box::new(ReadOnly(open_native(engine, path)?)))
}
fn open_native(engine: &str, path: &Path) -> Result<Box<dyn Store>> {
    match engine {
        #[cfg(feature = "sqlite")]
        "sqlite-optimized" | "sqlite-full" => {
            let c = rusqlite::Connection::open_with_flags(
                path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            c.execute_batch("PRAGMA query_only=ON; PRAGMA cache_size=-32768;")?;
            Ok(Box::new(sqlite::Sqlite(c)))
        }
        #[cfg(feature = "duckdb-engine")]
        "duckdb" => {
            let config = duckdb::Config::default().access_mode(duckdb::AccessMode::ReadOnly)?;
            let c = duckdb::Connection::open_with_flags(path, config)?;
            c.execute_batch("SET threads=1; SET memory_limit='256MB';")?;
            Ok(Box::new(duck::Duck(c)))
        }
        #[cfg(feature = "redb-engine")]
        "redb" => Ok(Box::new(redb_store::Redb(redb::Database::open(path)?))),
        #[cfg(feature = "lmdb")]
        "lmdb" => Ok(Box::new(lmdb_store::Lmdb::open_readonly(path)?)),
        _ => Err(format!("unsupported engine: {engine}").into()),
    }
}
