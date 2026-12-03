use plybyte_core::{Game, GameId};
use std::{error::Error, path::Path};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;
pub type Bytes = Vec<u8>;

#[derive(Clone, Debug)]
pub enum Change {
    Put(GameId, Bytes),
    Delete(GameId),
}
/// Experimental physical seam, not a replacement for P0's semantic contracts.
/// Each apply is exactly one native transaction. No custom WAL or transaction manager.
pub trait Store {
    fn apply(&mut self, changes: &[Change], commit: bool) -> Result<()>;
    fn get(&self, id: GameId) -> Result<Option<Bytes>>;
    fn scan(&self, visitor: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()>;
}
pub fn encode(game: &Game) -> Result<Bytes> {
    Ok(bincode::serialize(game)?)
}
pub fn decode(bytes: &[u8]) -> Result<Game> {
    Ok(bincode::deserialize(bytes)?)
}
pub fn put(game: &Game) -> Result<Change> {
    Ok(Change::Put(game.header.id, encode(game)?))
}

// Big-endian unsigned keys preserve ordering and the full u64 contract,
// including IDs that exceed signed SQL BIGINT.
fn key(id: GameId) -> [u8; 8] {
    id.0.to_be_bytes()
}
fn id(bytes: &[u8]) -> Result<GameId> {
    Ok(GameId(u64::from_be_bytes(bytes.try_into()?)))
}

#[cfg(any(feature = "sqlite", feature = "duckdb-engine"))]
macro_rules! sql_store {
    ($mod:ident, $driver:ident, $name:ident) => {
        mod $mod {
            use super::*;
            use $driver::{params, Connection};
            pub struct $name(pub Connection);
            impl Store for $name {
                fn apply(&mut self, changes: &[Change], commit: bool) -> Result<()> {
                    let tx = self.0.transaction()?;
                    {
                        let mut up = tx.prepare("INSERT INTO games (id, payload) VALUES (?, ?) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload")?;
                        let mut del = tx.prepare("DELETE FROM games WHERE id=?")?;
                        for change in changes {
                            match change {
                                Change::Put(i, bytes) => { up.execute(params![&key(*i)[..], bytes])?; }
                                Change::Delete(i) => { del.execute(params![&key(*i)[..]])?; }
                            }
                        }
                    }
                    if commit { tx.commit()?; } else { tx.rollback()?; }
                    Ok(())
                }
                fn get(&self, i: GameId) -> Result<Option<Bytes>> {
                    let mut s = self.0.prepare("SELECT payload FROM games WHERE id=?")?;
                    let mut rows = s.query(params![&key(i)[..]])?;
                    Ok(match rows.next()? { Some(r) => Some(r.get(0)?), None => None })
                }
                fn scan(&self, visitor: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()> {
                    let mut s = self.0.prepare("SELECT id,payload FROM games ORDER BY id")?;
                    let mut rows = s.query([])?;
                    while let Some(r) = rows.next()? {
                        let k: Bytes = r.get(0)?;
                        let v: Bytes = r.get(1)?;
                        visitor(id(&k)?, &v)?;
                    }
                    Ok(())
                }
            }
        }
    }
}
#[cfg(feature = "sqlite")]
sql_store!(sqlite, rusqlite, Sqlite);
#[cfg(feature = "duckdb-engine")]
sql_store!(duck, duckdb, Duck);

#[cfg(feature = "redb-engine")]
mod redb_store {
    use super::*;
    use redb::{Database, Durability, ReadableTable, TableDefinition};
    const TABLE: TableDefinition<u64, &[u8]> = TableDefinition::new("games");
    pub struct Redb(pub Database);
    impl Redb {
        pub fn open(path: &Path) -> Result<Self> {
            let db = Database::create(path)?;
            let mut t = db.begin_write()?;
            t.set_durability(Durability::Immediate);
            {
                t.open_table(TABLE)?;
            }
            t.commit()?;
            Ok(Self(db))
        }
    }
    impl Store for Redb {
        fn apply(&mut self, changes: &[Change], commit: bool) -> Result<()> {
            let mut t = self.0.begin_write()?;
            t.set_durability(Durability::Immediate);
            {
                let mut table = t.open_table(TABLE)?;
                for c in changes {
                    match c {
                        Change::Put(i, bytes) => {
                            table.insert(i.0, bytes.as_slice())?;
                        }
                        Change::Delete(i) => {
                            table.remove(i.0)?;
                        }
                    }
                }
            }
            if commit {
                t.commit()?;
            } else {
                t.abort()?;
            }
            Ok(())
        }
        fn get(&self, i: GameId) -> Result<Option<Bytes>> {
            let t = self.0.begin_read()?;
            let table = t.open_table(TABLE)?;
            let v = table.get(i.0)?.map(|g| g.value().to_vec());
            Ok(v)
        }
        fn scan(&self, visitor: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()> {
            let t = self.0.begin_read()?;
            let table = t.open_table(TABLE)?;
            for entry in table.iter()? {
                let (k, v) = entry?;
                visitor(GameId(k.value()), v.value())?;
            }
            Ok(())
        }
    }
}

#[cfg(feature = "lmdb")]
mod lmdb_store {
    use super::*;
    use heed::{types::Bytes as RawBytes, Database, Env, EnvOpenOptions};
    pub struct Lmdb {
        env: Env,
        db: Database<RawBytes, RawBytes>,
    }
    impl Lmdb {
        pub fn open(path: &Path) -> Result<Self> {
            std::fs::create_dir_all(path)?;
            // SAFETY: the benchmark exclusively owns this directory; it never
            // truncates/replaces LMDB files while any handle is open.
            // Default flags: no NO_SYNC, NO_META_SYNC, or MAP_ASYNC.
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(512 * 1024 * 1024)
                    .max_dbs(2)
                    .open(path)?
            };
            let mut t = env.write_txn()?;
            let db = env.create_database(&mut t, Some("games"))?;
            t.commit()?;
            Ok(Self { env, db })
        }
    }
    impl Store for Lmdb {
        fn apply(&mut self, changes: &[Change], commit: bool) -> Result<()> {
            let mut t = self.env.write_txn()?;
            for c in changes {
                match c {
                    Change::Put(i, bytes) => self.db.put(&mut t, &key(*i), bytes)?,
                    Change::Delete(i) => {
                        self.db.delete(&mut t, &key(*i))?;
                    }
                }
            }
            if commit {
                t.commit()?;
            } else {
                t.abort();
            }
            Ok(())
        }
        fn get(&self, i: GameId) -> Result<Option<Bytes>> {
            let t = self.env.read_txn()?;
            Ok(self.db.get(&t, &key(i))?.map(<[u8]>::to_vec))
        }
        fn scan(&self, visitor: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()> {
            let t = self.env.read_txn()?;
            for row in self.db.iter(&t)? {
                let (k, v) = row?;
                visitor(id(k)?, v)?;
            }
            Ok(())
        }
    }
}
pub fn open(engine: &str, path: &Path) -> Result<Box<dyn Store>> {
    match engine {
        #[cfg(feature = "sqlite")]
        "sqlite-normal" | "sqlite-full" | "sqlite-optimized" => {
            let c = rusqlite::Connection::open(path)?;
            c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;")?;
            if engine == "sqlite-normal" {
                c.execute_batch("PRAGMA synchronous=NORMAL;")?;
            } else {
                c.execute_batch("PRAGMA synchronous=FULL;")?;
            }
            if engine == "sqlite-optimized" {
                c.execute_batch("PRAGMA cache_size=-32768; CREATE TABLE IF NOT EXISTS games(id BLOB PRIMARY KEY, payload BLOB NOT NULL) WITHOUT ROWID;")?;
            } else {
                c.execute_batch(
                    "CREATE TABLE IF NOT EXISTS games(id BLOB PRIMARY KEY, payload BLOB NOT NULL);",
                )?;
            }
            Ok(Box::new(sqlite::Sqlite(c)))
        }
        #[cfg(feature = "duckdb-engine")]
        "duckdb" => {
            let c = duckdb::Connection::open(path)?;
            c.execute_batch("SET threads=1; SET memory_limit='256MB'; CREATE TABLE IF NOT EXISTS games(id BLOB PRIMARY KEY, payload BLOB NOT NULL);")?;
            Ok(Box::new(duck::Duck(c)))
        }
        #[cfg(feature = "redb-engine")]
        "redb" => Ok(Box::new(redb_store::Redb::open(path)?)),
        #[cfg(feature = "lmdb")]
        "lmdb" => Ok(Box::new(lmdb_store::Lmdb::open(path)?)),
        _ => Err(format!("unsupported engine/feature: {engine}").into()),
    }
}
