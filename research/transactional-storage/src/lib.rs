mod codec_guard;
#[cfg(feature = "consolidation")]
pub mod position_keys;
macro_rules! idx_sql {
    ($q:literal,$pos:literal) => {{
        #[cfg(feature = "consolidation")]
        {
            $pos
        }
        #[cfg(not(feature = "consolidation"))]
        {
            $q
        }
    }};
}
#[cfg(feature = "consolidation")]
const INDEX_TABLE: &str = "meta_pos_idx_v1";
#[cfg(not(feature = "consolidation"))]
const INDEX_TABLE: &str = "meta_idx";
pub mod runtime_guard;
#[cfg(all(feature = "lmdb", feature = "consolidation"))]
#[path = "../../../crates/plybyte-native/src/unified_api.rs"]
pub mod unified_api;
use bincode::Options;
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
    /// Input IDs must be fresh and unique; used only by the empty-store import benchmark.
    fn import_fresh(&mut self, changes: &[Change]) -> Result<()> {
        self.apply(changes, true)
    }
    /// Optional post-import optimizer maintenance, separately timed.
    fn finish_import(&mut self) -> Result<()> {
        Ok(())
    }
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
    /// Read multiple records from one native generation, not one transaction per key.
    fn read_batch(&self, _ids: &[GameId]) -> Result<Vec<Option<Bytes>>> {
        Err("native batched read unsupported".into())
    }
    /// Independently usable reader of the same live database. This does not
    /// promise native read-only file open (redb and DuckDB shared handles).
    fn fork_reader(&self) -> Result<Box<dyn Store>> {
        Err("native reader fork unsupported".into())
    }
    fn reclaim(&mut self) -> Result<bool> {
        Ok(false)
    }
    fn compact_backup(&self, _destination: &Path) -> Result<bool> {
        Ok(false)
    }
    /// Optional exact native metadata plan, ordered by year DESC, Elo DESC, ID ASC.
    /// None delegates to the common query layer.
    fn native_query(&self, _filter: &plybyte_core::Filter) -> Result<Option<Vec<GameId>>> {
        Ok(None)
    }
    #[cfg(feature = "consolidation")]
    fn native_header_page(
        &self,
        _q: &plybyte_core::Query,
        _limit: usize,
    ) -> Result<Option<(usize, Vec<Header>)>> {
        Ok(None)
    }
    fn native_duplicates(&self, _record: &[u8]) -> Result<Option<Vec<GameId>>> {
        Ok(None)
    }
    fn indexed(&self) -> bool {
        false
    }
    #[cfg(feature = "consolidation")]
    fn visit_index_keys(
        &self,
        _low: &[u8],
        _high: &[u8],
        _visit: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        Err("native index key visitor unsupported".into())
    }
    fn index_range(&self, _low: &[u8], _high: &[u8]) -> Result<Vec<GameId>> {
        Err("no metadata index".into())
    }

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
    let (h, b) = split(&out)?;
    codec_guard::header(h)?;
    codec_guard::body(b)?;
    Ok(out)
}
fn split(bytes: &[u8]) -> Result<(&[u8], &[u8])> {
    if bytes.len() > codec_guard::MAX_RECORD_BYTES {
        return Err("PBX2 record too large".into());
    }
    if bytes.len() < 8 || &bytes[..4] != MAGIC {
        return Err("bad record magic".into());
    }
    let len = u32::from_le_bytes(bytes[4..8].try_into()?) as usize;
    if len > bytes.len() - 8 {
        return Err("truncated record".into());
    }
    Ok(bytes[8..].split_at(len))
}
/// Fixed-field projection of our own trusted, validated PBX2 header table.
/// Does not replace full header decoding or validation of imported records.
#[cfg(test)]
#[cfg(all(feature = "lmdb", feature = "consolidation"))]
pub(crate) fn header_identity(bytes: &[u8]) -> Result<(GameId, u32)> {
    let (h, rest) = split(bytes)?;
    if h.len() < 12 || !rest.is_empty() {
        return Err("bad split header projection".into());
    }
    Ok((
        GameId(u64::from_le_bytes(h[..8].try_into()?)),
        u32::from_le_bytes(h[h.len() - 4..].try_into()?),
    ))
}
pub fn decode_header(bytes: &[u8]) -> Result<Header> {
    let (h, _) = split(bytes)?;
    codec_guard::header(h)?;
    Ok(bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .reject_trailing_bytes()
        .deserialize(h)?)
}
pub fn decode(bytes: &[u8]) -> Result<Game> {
    let (h, b) = split(bytes)?;
    codec_guard::header(h)?;
    codec_guard::body(b)?;
    let opts = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .reject_trailing_bytes();
    let header: Header = opts.deserialize(h)?;
    let (start, words, initial_comments, sparse): Body = opts.deserialize(b)?;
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
    ($mod:ident, $driver:ident, $name:ident, $compact_sql:literal $(, $extra:item)*) => {
        mod $mod {
            use super::*;
            use $driver::{params, Connection};
            pub struct $name(pub Connection,pub bool);
            impl Store for $name {
                $($extra)*
                fn apply_observed(&mut self, changes: &[Change], commit: bool, before_commit: &mut dyn FnMut()) -> Result<()> {
                    let tx = self.0.transaction()?;
                    {
                        let mut up = tx.prepare("INSERT INTO games (id, payload) VALUES (?, ?) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload")?;
                        let mut del = tx.prepare("DELETE FROM games WHERE id=?")?;
                        let mut statements=if self.1 {Some((
                            tx.prepare("SELECT payload FROM games WHERE id=?")?,
                            tx.prepare(idx_sql!("DELETE FROM meta_idx WHERE k=?","DELETE FROM meta_pos_idx_v1 WHERE k=?"))?,
                            tx.prepare(idx_sql!("INSERT INTO meta_idx VALUES (?)","INSERT INTO meta_pos_idx_v1 VALUES (?)"))?
                        ))}else{None};
                        for change in changes {
                            if let Some((q,d,a))=statements.as_mut() {
                                let (i,new)=match change {Change::Put(i,b)=>(*i,Some(b.as_slice())),Change::Delete(i)=>(*i,None)};
                                let old:Option<Bytes>={
                                    let mut rows=q.query(params![&key(i)[..]])?;
                                    match rows.next()?{Some(r)=>Some(r.get(0)?),None=>None}
                                };
                                let (removed,added)=crate::metadata_index::diff(i,old.as_deref(),new)?;
                                for k in removed{d.execute(params![k])?;}
                                for k in added{a.execute(params![k])?;}
                            }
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
                fn reclaim(&mut self)->Result<bool>{self.0.execute_batch($compact_sql)?;Ok(true)}
                fn indexed(&self)->bool{self.1}
                #[cfg(feature="consolidation")]
                fn visit_index_keys(&self,low:&[u8],high:&[u8],visit:&mut dyn FnMut(&[u8])->Result<()>)->Result<()>{
                    if !self.1{return Err("position index missing".into());}
                    let mut q=self.0.prepare(idx_sql!("SELECT k FROM meta_idx WHERE k>=? AND k<? ORDER BY k","SELECT k FROM meta_pos_idx_v1 WHERE k>=? AND k<? ORDER BY k"))?;
                    let mut rows=q.query(params![low,high])?;
                    while let Some(r)=rows.next()?{let k:Bytes=r.get(0)?;visit(&k)?;}Ok(())
                }
                fn index_range(&self,low:&[u8],high:&[u8])->Result<Vec<GameId>>{
                    let mut q=self.0.prepare(idx_sql!("SELECT k FROM meta_idx WHERE k>=? AND k<? ORDER BY k","SELECT k FROM meta_pos_idx_v1 WHERE k>=? AND k<? ORDER BY k"))?;
                    let mut rows=q.query(params![low,high])?;
                    let mut out=Vec::new();
                    while let Some(r)=rows.next()?{let k:Bytes=r.get(0)?;out.push(crate::metadata_index::key_id(&k)?);}
                    Ok(out)
                }
                fn get(&self, i: GameId) -> Result<Option<Bytes>> {
                    let mut s = self.0.prepare("SELECT payload FROM games WHERE id=?")?;
                    let mut rows = s.query(params![&key(i)[..]])?;
                    Ok(match rows.next()? { Some(r) => Some(r.get(0)?), None => None })
                }
                fn read_batch(&self, ids: &[GameId]) -> Result<Vec<Option<Bytes>>> {
                    let tx = self.0.unchecked_transaction()?;
                    let out = {
                        let mut q = tx.prepare("SELECT payload FROM games WHERE id=?")?;
                        let mut out = Vec::with_capacity(ids.len());
                        for i in ids {
                            let mut rows = q.query(params![&key(*i)[..]])?;
                            out.push(match rows.next()? { Some(r) => Some(r.get(0)?), None => None });
                        }
                        out
                    };
                    tx.commit()?;
                    Ok(out)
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
sql_store!(
    sqlite,
    rusqlite,
    Sqlite,
    "VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
    fn fork_reader(&self) -> Result<Box<dyn Store>> {
        let conn = rusqlite::Connection::open_with_flags(
            self.0.path().ok_or("not a file")?,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        conn.execute_batch("PRAGMA busy_timeout=5000;")?;
        Ok(Box::new(ReadOnly(Box::new(Sqlite(conn, self.1)))))
    }
);
#[cfg(feature = "duckdb-engine")]
sql_store!(
    duck,
    duckdb,
    Duck,
    "CHECKPOINT;",
    fn fork_reader(&self) -> Result<Box<dyn Store>> {
        Ok(Box::new(ReadOnly(Box::new(Duck(
            self.0.try_clone()?,
            self.1,
        )))))
    },
    fn import_fresh(&mut self, changes: &[Change]) -> Result<()> {
        let tx = self.0.transaction()?;
        {
            let mut app = tx.appender("games")?;
            for c in changes {
                let Change::Put(i, b) = c else {
                    return Err("fresh import requires inserts".into());
                };
                app.append_row(params![&key(*i)[..], b])?;
            }
            app.flush()?;
        }
        if self.1 {
            let mut app = tx.appender(INDEX_TABLE)?;
            for c in changes {
                let Change::Put(i, b) = c else { unreachable!() };
                for k in crate::metadata_index::keys(*i, Some(b))? {
                    app.append_row(params![k])?;
                }
            }
            app.flush()?;
        }
        tx.commit()?;
        Ok(())
    }
);

#[cfg(feature = "redb-engine")]
mod redb_store {
    use super::*;
    use redb::{Database, Durability, ReadableTable, ReadableTableMetadata, TableDefinition};
    const TABLE: TableDefinition<u64, &[u8]> = TableDefinition::new("games");
    const IDX: TableDefinition<&[u8], u8> = TableDefinition::new(INDEX_TABLE);
    pub struct Redb(pub std::sync::Arc<Database>, pub bool);
    impl Redb {
        pub fn open(path: &Path, indexed: bool) -> Result<Self> {
            let exists = path.exists();
            let db = Database::create(path)?;
            let mut t = db.begin_write()?;
            t.set_durability(Durability::Immediate);
            let found = t
                .list_tables()?
                .any(|h| redb::TableHandle::name(&h) == INDEX_TABLE);
            {
                let games = t.open_table(TABLE)?;
                if indexed && !found && exists && !games.is_empty()? {
                    return Err("cannot enable metadata index on populated store".into());
                }
            }
            if indexed || found {
                t.open_table(IDX)?;
            }
            t.commit()?;
            Ok(Self(std::sync::Arc::new(db), indexed || found))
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
                let mut idx = if self.1 {
                    Some(t.open_table(IDX)?)
                } else {
                    None
                };
                for c in changes {
                    if let Some(idx) = idx.as_mut() {
                        let (i, new) = match c {
                            Change::Put(i, b) => (*i, Some(b.as_slice())),
                            Change::Delete(i) => (*i, None),
                        };
                        let (removed, added) = {
                            let old = table.get(i.0)?;
                            crate::metadata_index::diff(i, old.as_ref().map(|v| v.value()), new)?
                        };
                        for k in removed {
                            idx.remove(k.as_slice())?;
                        }
                        for k in added {
                            idx.insert(k.as_slice(), 0)?;
                        }
                    }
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
        fn reclaim(&mut self) -> Result<bool> {
            std::sync::Arc::get_mut(&mut self.0)
                .ok_or("active readers")?
                .compact()?;
            Ok(true)
        }
        fn indexed(&self) -> bool {
            self.1
        }
        fn index_range(&self, low: &[u8], high: &[u8]) -> Result<Vec<GameId>> {
            let t = self.0.begin_read()?;
            let idx = t.open_table(IDX)?;
            let mut out = Vec::new();
            for row in idx.range(low..high)? {
                let (k, _) = row?;
                out.push(crate::metadata_index::key_id(k.value())?);
            }
            Ok(out)
        }
        fn get(&self, i: GameId) -> Result<Option<Bytes>> {
            let t = self.0.begin_read()?;
            let table = t.open_table(TABLE)?;
            let v = table.get(i.0)?.map(|g| g.value().to_vec());
            Ok(v)
        }
        fn fork_reader(&self) -> Result<Box<dyn Store>> {
            Ok(Box::new(ReadOnly(Box::new(Self(self.0.clone(), self.1)))))
        }
        fn read_batch(&self, ids: &[GameId]) -> Result<Vec<Option<Bytes>>> {
            let t = self.0.begin_read()?;
            let table = t.open_table(TABLE)?;
            let mut out = Vec::with_capacity(ids.len());
            for i in ids {
                out.push(table.get(i.0)?.map(|v| v.value().to_vec()));
            }
            Ok(out)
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
        idx: Option<Database<RawBytes, RawBytes>>,
    }
    impl Lmdb {
        pub fn open(path: &Path, indexed: bool) -> Result<Self> {
            std::fs::create_dir_all(path)?;
            // SAFETY: the benchmark exclusively owns this directory; it never
            // truncates/replaces LMDB files while any handle is open.
            // Default flags: no NO_SYNC, NO_META_SYNC, or MAP_ASYNC.
            let map_size = match std::env::var("P1_LMDB_MAP_BYTES") {
                Ok(value) => value.parse::<usize>()?,
                Err(std::env::VarError::NotPresent) => {
                    usize::try_from(8u64 * 1024 * 1024 * 1024).unwrap_or(512 * 1024 * 1024)
                }
                Err(e) => return Err(e.into()),
            };
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(map_size)
                    .max_dbs(3)
                    .open(path)?
            };
            let mut t = env.write_txn()?;
            if env
                .open_database::<RawBytes, RawBytes>(&t, Some("p3_reference_v1"))?
                .is_some()
            {
                return Err("sealed reference cannot be opened writable".into());
            }
            #[cfg(not(feature = "consolidation"))]
            if env
                .open_database::<RawBytes, RawBytes>(&t, Some("meta_pos_idx_v1"))?
                .is_some()
            {
                return Err("incompatible transactional posting schema".into());
            }
            #[cfg(feature = "consolidation")]
            if env
                .open_database::<RawBytes, RawBytes>(&t, Some("meta_idx"))?
                .is_some()
            {
                return Err("incompatible non-position schema".into());
            }
            let db: Database<RawBytes, RawBytes> = env.create_database(&mut t, Some("games"))?;
            let found: Option<Database<RawBytes, RawBytes>> =
                env.open_database(&t, Some(INDEX_TABLE))?;
            let idx = if indexed && found.is_none() {
                if !db.is_empty(&t)? {
                    return Err("cannot enable metadata index on populated store".into());
                }
                Some(env.create_database(&mut t, Some(INDEX_TABLE))?)
            } else {
                found
            };
            t.commit()?;
            Ok(Self { env, db, idx })
        }
    }
    impl Lmdb {
        pub fn open_readonly(path: &Path) -> Result<Self> {
            // SAFETY: immutable/exclusively-owned snapshot; no truncation or replacement.
            let env = unsafe {
                EnvOpenOptions::new()
                    .max_dbs(3)
                    .flags(heed::EnvFlags::READ_ONLY)
                    .open(path)?
            };
            let t = env.read_txn()?;
            let db = env
                .open_database(&t, Some("games"))?
                .ok_or("missing games")?;
            let idx = env.open_database(&t, Some(INDEX_TABLE))?;
            t.commit()?;
            Ok(Self { env, db, idx })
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
                if let Some(idx) = self.idx {
                    let (i, new) = match c {
                        Change::Put(i, b) => (*i, Some(b.as_slice())),
                        Change::Delete(i) => (*i, None),
                    };
                    let (removed, added) = {
                        let old = self.db.get(&t, &key(i))?;
                        crate::metadata_index::diff(i, old, new)?
                    };
                    for k in removed {
                        idx.delete(&mut t, &k)?;
                    }
                    for k in added {
                        idx.put(&mut t, &k, &[])?;
                    }
                }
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
        fn compact_backup(&self, destination: &Path) -> Result<bool> {
            std::fs::create_dir(destination)?;
            let file = self.env.copy_to_path(
                destination.join("data.mdb"),
                heed::CompactionOption::Enabled,
            )?;
            file.sync_all()?;
            Ok(true)
        }
        fn indexed(&self) -> bool {
            self.idx.is_some()
        }
        #[cfg(feature = "consolidation")]
        fn visit_index_keys(
            &self,
            low: &[u8],
            high: &[u8],
            visit: &mut dyn FnMut(&[u8]) -> Result<()>,
        ) -> Result<()> {
            let t = self.env.read_txn()?;
            let idx = self.idx.ok_or("missing position index")?;
            for row in idx.range(
                &t,
                &(
                    std::ops::Bound::Included(low),
                    std::ops::Bound::Excluded(high),
                ),
            )? {
                let (k, _) = row?;
                visit(k)?;
            }
            Ok(())
        }
        fn index_range(&self, low: &[u8], high: &[u8]) -> Result<Vec<GameId>> {
            let t = self.env.read_txn()?;
            let idx = self.idx.ok_or("missing index")?;
            let mut out = Vec::new();
            for row in idx.range(
                &t,
                &(
                    std::ops::Bound::Included(low),
                    std::ops::Bound::Excluded(high),
                ),
            )? {
                let (k, _) = row?;
                out.push(crate::metadata_index::key_id(k)?);
            }
            Ok(out)
        }
        fn get(&self, i: GameId) -> Result<Option<Bytes>> {
            let t = self.env.read_txn()?;
            Ok(self.db.get(&t, &key(i))?.map(<[u8]>::to_vec))
        }
        fn fork_reader(&self) -> Result<Box<dyn Store>> {
            Ok(Box::new(ReadOnly(Box::new(Self {
                env: self.env.clone(),
                db: self.db,
                idx: self.idx,
            }))))
        }
        fn read_batch(&self, ids: &[GameId]) -> Result<Vec<Option<Bytes>>> {
            let t = self.env.read_txn()?;
            let mut out = Vec::with_capacity(ids.len());
            for i in ids {
                out.push(self.db.get(&t, &key(*i))?.map(<[u8]>::to_vec));
            }
            Ok(out)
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
#[cfg(feature = "sqlite")]
mod sqlite_native;
pub fn open(engine: &str, path: &Path) -> Result<Box<dyn Store>> {
    let (engine, indexed) = engine
        .strip_suffix("+idx")
        .map_or((engine, false), |e| (e, true));
    match engine {
        #[cfg(feature = "sqlite")]
        "sqlite-native" => Ok(Box::new(sqlite_native::Native::open(path, false)?)),
        #[cfg(feature = "sqlite")]
        "sqlite-normal" | "sqlite-full" | "sqlite-optimized" => {
            let c = rusqlite::Connection::open(path)?;
            let sealed: i64 = c.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='p3_reference_v1'",
                [],
                |r| r.get(0),
            )?;
            if sealed != 0 {
                return Err("sealed reference cannot be opened writable".into());
            }
            let incompatible:i64=c.query_row(idx_sql!("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='meta_pos_idx_v1'","SELECT count(*) FROM sqlite_master WHERE type='table' AND name='meta_idx'"),[],|r|r.get(0))?;
            if incompatible != 0 {
                return Err("incompatible transactional index schema".into());
            }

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
            let found: i64 = c.query_row(
                idx_sql!("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='meta_idx'","SELECT count(*) FROM sqlite_master WHERE type='table' AND name='meta_pos_idx_v1'"),
                [],
                |r| r.get(0),
            )?;
            if indexed && found == 0 {
                let games: i64 = c.query_row("SELECT count(*) FROM games", [], |r| r.get(0))?;
                if games != 0 {
                    return Err("cannot enable metadata index on populated store".into());
                }
                c.execute_batch(idx_sql!(
                    "CREATE TABLE meta_idx(k BLOB PRIMARY KEY) WITHOUT ROWID;",
                    "CREATE TABLE meta_pos_idx_v1(k BLOB PRIMARY KEY) WITHOUT ROWID;"
                ))?;
            }
            Ok(Box::new(sqlite::Sqlite(c, indexed || found != 0)))
        }
        #[cfg(feature = "duckdb-engine")]
        "duckdb" => {
            let c = duckdb::Connection::open(path)?;
            c.execute_batch("SET threads=1; SET memory_limit='256MB'; CREATE TABLE IF NOT EXISTS games(id BLOB PRIMARY KEY, payload BLOB NOT NULL);")?;
            let found: i64 = c.query_row(
                idx_sql!("SELECT count(*) FROM information_schema.tables WHERE table_name='meta_idx'","SELECT count(*) FROM information_schema.tables WHERE table_name='meta_pos_idx_v1'"),
                [],
                |r| r.get(0),
            )?;
            if indexed && found == 0 {
                let games: i64 = c.query_row("SELECT count(*) FROM games", [], |r| r.get(0))?;
                if games != 0 {
                    return Err("cannot enable metadata index on populated store".into());
                }
                c.execute_batch(idx_sql!(
                    "CREATE TABLE meta_idx(k BLOB PRIMARY KEY);",
                    "CREATE TABLE meta_pos_idx_v1(k BLOB PRIMARY KEY);"
                ))?;
            }
            Ok(Box::new(duck::Duck(c, indexed || found != 0)))
        }
        #[cfg(feature = "redb-engine")]
        "redb" => Ok(Box::new(redb_store::Redb::open(path, indexed)?)),
        #[cfg(feature = "lmdb")]
        "lmdb" => Ok(Box::new(lmdb_store::Lmdb::open(path, indexed)?)),
        _ => Err(format!("unsupported engine/feature: {engine}").into()),
    }
}

pub mod metadata_index;
pub mod semantic;

struct ReadOnly(Box<dyn Store>);
impl Store for ReadOnly {
    fn apply_observed(&mut self, _: &[Change], _: bool, _: &mut dyn FnMut()) -> Result<()> {
        Err("read-only snapshot".into())
    }
    fn get(&self, id: GameId) -> Result<Option<Bytes>> {
        self.0.get(id)
    }
    fn read_batch(&self, ids: &[GameId]) -> Result<Vec<Option<Bytes>>> {
        self.0.read_batch(ids)
    }
    fn native_query(&self, f: &plybyte_core::Filter) -> Result<Option<Vec<GameId>>> {
        self.0.native_query(f)
    }
    #[cfg(feature = "consolidation")]
    fn native_header_page(
        &self,
        q: &plybyte_core::Query,
        limit: usize,
    ) -> Result<Option<(usize, Vec<Header>)>> {
        self.0.native_header_page(q, limit)
    }
    fn native_duplicates(&self, record: &[u8]) -> Result<Option<Vec<GameId>>> {
        self.0.native_duplicates(record)
    }
    fn scan(&self, v: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()> {
        self.0.scan(v)
    }
    fn indexed(&self) -> bool {
        self.0.indexed()
    }
    #[cfg(feature = "consolidation")]
    fn visit_index_keys(
        &self,
        low: &[u8],
        high: &[u8],
        visit: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        self.0.visit_index_keys(low, high, visit)
    }
    fn index_range(&self, a: &[u8], b: &[u8]) -> Result<Vec<GameId>> {
        self.0.index_range(a, b)
    }
}
/// Returns a guard and whether the native engine opened its data read-only.
/// redb 2.6 has no native read-only file open; its guarded open is explicitly
/// not suitable as a physically immutable production storage format.
pub fn open_readonly(engine: &str, path: &Path) -> Result<(Box<dyn Store>, bool)> {
    let base = engine.strip_suffix("+idx").unwrap_or(engine);
    let (s, native): (Box<dyn Store>, bool) = match base {
        #[cfg(feature = "sqlite")]
        "sqlite-native" => (Box::new(sqlite_native::Native::open(path, true)?), true),
        #[cfg(feature = "sqlite")]
        "sqlite-full" | "sqlite-optimized" | "sqlite-normal" => {
            let c = rusqlite::Connection::open_with_flags(
                path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            let indexed: i64 = c.query_row(
                idx_sql!("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='meta_idx'","SELECT count(*) FROM sqlite_master WHERE type='table' AND name='meta_pos_idx_v1'"),
                [],
                |r| r.get(0),
            )?;
            (Box::new(sqlite::Sqlite(c, indexed != 0)), true)
        }
        #[cfg(feature = "duckdb-engine")]
        "duckdb" => {
            let c = duckdb::Connection::open_with_flags(
                path,
                duckdb::Config::default().access_mode(duckdb::AccessMode::ReadOnly)?,
            )?;
            let indexed: i64 = c.query_row(
                idx_sql!("SELECT count(*) FROM information_schema.tables WHERE table_name='meta_idx'","SELECT count(*) FROM information_schema.tables WHERE table_name='meta_pos_idx_v1'"),
                [],
                |r| r.get(0),
            )?;
            (Box::new(duck::Duck(c, indexed != 0)), true)
        }
        #[cfg(feature = "lmdb")]
        "lmdb" => (Box::new(lmdb_store::Lmdb::open_readonly(path)?), true),
        #[cfg(feature = "redb-engine")]
        "redb" => (open(engine, path)?, false),
        _ => return Err("unsupported engine".into()),
    };
    Ok((Box::new(ReadOnly(s)), native))
}
pub mod maintenance;

pub mod concurrent_corpus;
