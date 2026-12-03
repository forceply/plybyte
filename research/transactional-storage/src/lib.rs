use plybyte_core::{Annotation, Game, GameId, Header, Line, Node, Start};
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
pub trait Store: Send {
    fn apply(&mut self, changes: &[Change], commit: bool) -> Result<()> {
        self.apply_observed(changes, commit, &mut || {})
    }
    fn apply_observed(
        &mut self,
        changes: &[Change],
        commit: bool,
        before_commit: &mut dyn FnMut(),
    ) -> Result<()>;
    fn get(&self, id: GameId) -> Result<Option<Bytes>>;
    fn scan(&self, visitor: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()>;
}
// Provisional compact record v2: header is independently decodable;
// the mainline is contiguous little-endian u16, with sparse annotations.
type Sparse = (u32, Annotation, Vec<Line>);
type Body = (Start, Vec<u16>, Vec<String>, Vec<Sparse>);
const MAGIC: &[u8; 4] = b"PBX2";
pub fn encode(game: &Game) -> Result<Bytes> {
    if game.header.mainline_plies as usize != game.line.moves.len() {
        return Err("ply count mismatch".into());
    }
    let header = bincode::serialize(&game.header)?;
    let words: Vec<_> = game.line.moves.iter().map(|n| n.word).collect();
    let sparse: Vec<_> = game
        .line
        .moves
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            if n.annotation.before.is_empty()
                && n.annotation.after.is_empty()
                && n.annotation.nags.is_empty()
                && n.alternatives.is_empty()
            {
                None
            } else {
                Some((i as u32, n.annotation.clone(), n.alternatives.clone()))
            }
        })
        .collect();
    let mut out = Vec::with_capacity(8 + header.len() + words.len() * 2);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&u32::try_from(header.len())?.to_le_bytes());
    out.extend_from_slice(&header);
    bincode::serialize_into(
        &mut out,
        &(&game.start, words, &game.line.initial_comments, sparse),
    )?;
    Ok(out)
}
fn split(bytes: &[u8]) -> Result<(&[u8], &[u8])> {
    if bytes.len() < 8 || &bytes[..4] != MAGIC {
        return Err("bad record magic".into());
    }
    let len = u32::from_le_bytes(bytes[4..8].try_into()?) as usize;
    if len > bytes.len() - 8 {
        return Err("truncated record".into());
    }
    Ok(bytes[8..].split_at(len))
}
pub fn decode_header(bytes: &[u8]) -> Result<Header> {
    Ok(bincode::deserialize(split(bytes)?.0)?)
}
pub fn decode(bytes: &[u8]) -> Result<Game> {
    let (h, b) = split(bytes)?;
    let header: Header = bincode::deserialize(h)?;
    let (start, words, initial_comments, sparse): Body = bincode::deserialize(b)?;
    if header.mainline_plies as usize != words.len() {
        return Err("ply count mismatch".into());
    }
    let mut moves: Vec<_> = words
        .into_iter()
        .map(|word| Node {
            word,
            annotation: Annotation {
                before: vec![],
                after: vec![],
                nags: vec![],
            },
            alternatives: vec![],
        })
        .collect();
    let mut prev = None;
    for (i, a, v) in sparse {
        if prev.is_some_and(|p| p >= i) {
            return Err("unordered sparse annotations".into());
        }
        let n = moves
            .get_mut(i as usize)
            .ok_or("sparse annotation out of range")?;
        n.annotation = a;
        n.alternatives = v;
        prev = Some(i);
    }
    Ok(Game {
        header,
        start,
        line: Line {
            initial_comments,
            moves,
        },
    })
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
                fn apply_observed(&mut self, changes: &[Change], commit: bool, before_commit: &mut dyn FnMut()) -> Result<()> {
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
                    before_commit();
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
        fn apply_observed(
            &mut self,
            changes: &[Change],
            commit: bool,
            before_commit: &mut dyn FnMut(),
        ) -> Result<()> {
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
            before_commit();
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
        pub fn open_readonly(path: &Path) -> Result<Self> {
            // SAFETY: caller owns the disposable database, writer has closed;
            // no truncation or replacement while any reader is alive.
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(
                        usize::try_from(8u64 * 1024 * 1024 * 1024).unwrap_or(512 * 1024 * 1024),
                    )
                    .max_dbs(2)
                    .flags(heed::EnvFlags::READ_ONLY)
                    .open(path)?
            };
            let t = env.read_txn()?;
            let db = env
                .open_database(&t, Some("games"))?
                .ok_or("missing games database")?;
            t.commit()?;
            Ok(Self { env, db })
        }

        pub fn open(path: &Path) -> Result<Self> {
            std::fs::create_dir_all(path)?;
            // SAFETY: the benchmark exclusively owns this directory; it never
            // truncates/replaces LMDB files while any handle is open.
            // Default flags: no NO_SYNC, NO_META_SYNC, or MAP_ASYNC.
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(
                        usize::try_from(8u64 * 1024 * 1024 * 1024).unwrap_or(512 * 1024 * 1024),
                    )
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
        fn apply_observed(
            &mut self,
            changes: &[Change],
            commit: bool,
            before_commit: &mut dyn FnMut(),
        ) -> Result<()> {
            let mut t = self.env.write_txn()?;
            for c in changes {
                match c {
                    Change::Put(i, bytes) => self.db.put(&mut t, &key(*i), bytes)?,
                    Change::Delete(i) => {
                        self.db.delete(&mut t, &key(*i))?;
                    }
                }
            }
            before_commit();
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

pub mod semantic;

pub mod p2_readonly;
