//! Sealed reference experiment: P1 game tables and P3 compact postings in
//! the SAME native LMDB environment or SQLite file, one index build txn.
//! No production sealing or crash-safe external publication claim.
use super::disk_runner::{evaluate, stats, Run};
use super::*;
use heed::types::Bytes;
use heed::{Database as HDb, EnvFlags, EnvOpenOptions, RoTxn};
use plybyte_index_lab::disk::{DiskBuildStats, DiskRead, RecordVisitor};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::cell::RefCell;
const TABLE: &str = "p3_reference_v1";
struct SqlSource<'a> {
    conn: &'a Connection,
    sid: SnapshotId,
}
impl SqlSource<'_> {
    fn get_game(&self, id: GameId) -> Result<Vec<u8>> {
        self.conn
            .query_row(
                "SELECT payload FROM games WHERE id=?",
                params![&id.0.to_be_bytes()[..]],
                |r| r.get(0),
            )
            .optional()
            .map_err(io)?
            .ok_or(Error::NotFound)
    }
}
impl Source for SqlSource<'_> {
    fn id(&self) -> SnapshotId {
        self.sid
    }
    fn header(&self, id: GameId) -> Result<Header> {
        p1::decode_header(&self.get_game(id)?).map_err(io)
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        p1::decode(&self.get_game(id)?).map_err(io)
    }
}
impl DiskRead for SqlSource<'_> {
    fn get(&self, k: &[u8], max_bytes: usize) -> Result<Option<Vec<u8>>> {
        let mut q = self
            .conn
            .prepare_cached("SELECT v FROM p3_reference_v1 WHERE k=?")
            .map_err(io)?;
        let mut rows = q.query(params![k]).map_err(io)?;
        let Some(row) = rows.next().map_err(io)? else {
            return Ok(None);
        };
        let value = row.get_ref(0).map_err(io)?.as_blob().map_err(io)?;
        if value.len() > max_bytes {
            return Err(Error::Corrupt("index record size limit".into()));
        }
        Ok(Some(value.to_vec()))
    }
    fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
        let mut q = self
            .conn
            .prepare_cached("SELECT k,v FROM p3_reference_v1 ORDER BY k")
            .map_err(io)?;
        let mut rows = q.query([]).map_err(io)?;
        while let Some(row) = rows.next().map_err(io)? {
            let k = row.get_ref(0).map_err(io)?.as_blob().map_err(io)?;
            let v = row.get_ref(1).map_err(io)?.as_blob().map_err(io)?;
            if !visit(k, v)? {
                break;
            }
        }
        Ok(())
    }
    fn scan(&self, lo: &[u8], hi: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
        let mut q = self
            .conn
            .prepare_cached("SELECT k,v FROM p3_reference_v1 WHERE k>=? AND k<? ORDER BY k")
            .map_err(io)?;
        let mut rows = q.query(params![lo, hi]).map_err(io)?;
        while let Some(r) = rows.next().map_err(io)? {
            let k: Vec<u8> = r.get(0).map_err(io)?;
            let v: Vec<u8> = r.get(1).map_err(io)?;
            if !visit(&k, &v)? {
                break;
            }
        }
        Ok(())
    }
}
struct LmdbSource<'a> {
    games: HDb<Bytes, Bytes>,
    tx: &'a RoTxn<'a>,
    sid: SnapshotId,
}
impl LmdbSource<'_> {
    fn get_game(&self, id: GameId) -> Result<&[u8]> {
        self.games
            .get(self.tx, &id.0.to_be_bytes())
            .map_err(io)?
            .ok_or(Error::NotFound)
    }
}
impl Source for LmdbSource<'_> {
    fn id(&self) -> SnapshotId {
        self.sid
    }
    fn header(&self, id: GameId) -> Result<Header> {
        p1::decode_header(self.get_game(id)?).map_err(io)
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        p1::decode(self.get_game(id)?).map_err(io)
    }
}
fn build(
    n: u64,
    sid: SnapshotId,
    scratch: &Path,
    c: &Cancel,
    mut read: impl FnMut(GameId) -> Result<Game>,
    put: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> R<DiskBuildStats> {
    let games = (1..=n).map(|id| {
        let g = read(GameId(id))?;
        if g.header.id != GameId(id) {
            return Err(Error::Corrupt("stored game ID mismatch".into()));
        }
        Ok(g)
    });
    Ok(super::disk_runner::stream_build(
        sid, games, scratch, c, put,
    )?)
}
pub(super) fn run(
    engine: &str,
    index_mode: &str,
    scratch: &Path,
    corpus: &Path,
    sid: SnapshotId,
    n: u64,
    c: &Cancel,
    case: &Value,
    metric: &str,
    corpus_sha: &str,
    plan_sha: &str,
) -> R<()> {
    if engine != "lmdb+idx" && engine != "sqlite-native" {
        return Err("unified sealed control requires LMDB or native SQLite".into());
    }
    let q: Query = serde_json::from_value(case["query"].clone())?;
    if !matches!(
        q.position,
        Some(PositionQuery {
            position: Position::Exact(_),
            ..
        })
    ) || q.sort != Sort::Id && metric != "aggregate"
    {
        return Err("unsupported unified reference case".into());
    }
    let t = Instant::now();
    if !scratch.exists() {
        // Existing P1 import path creates the exact same game payloads.
        drop(prepare(engine, scratch, corpus, sid, n, c)?);
    }
    if fs::read_to_string(scratch.join("identity"))? != format!("{engine}:{sid:?}:{n}") {
        return Err("scratch identity mismatch".into());
    }
    let prepare_ns = ns(t);
    let path = scratch.join("data");
    let stat_path = scratch.join("unified-build.json");
    let mut build_ns = 0;
    if !stat_path.exists() {
        let game_bytes = bytes(&path)?;
        let t = Instant::now();
        let s = if engine == "sqlite-native" {
            let mut conn = Connection::open(&path)?;
            conn.execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA cache_size=-32768;",
            )?;
            let tx = conn.transaction()?;
            tx.execute_batch(
                "CREATE TABLE p3_reference_v1(k BLOB PRIMARY KEY,v BLOB NOT NULL) WITHOUT ROWID;",
            )?;
            let source = SqlSource { conn: &tx, sid };
            let mut insert = tx.prepare_cached("INSERT INTO p3_reference_v1(k,v) VALUES(?,?)")?;
            let s = build(
                n,
                sid,
                scratch,
                c,
                |id| source.game(id, c),
                |k, v| {
                    insert.execute(params![k, v]).map_err(io)?;
                    Ok(())
                },
            )?;
            drop(insert);
            tx.commit()?;
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            s
        } else {
            // Existing P1 game environment, no concurrent writer or resize.
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(8 * 1024 * 1024 * 1024)
                    .max_dbs(4)
                    .open(&path)?
            };
            let mut tx = env.write_txn()?;
            let games: HDb<Bytes, Bytes> = env
                .open_database(&tx, Some("games"))?
                .ok_or("missing game DB")?;
            let prior: Option<HDb<Bytes, Bytes>> = env.open_database(&tx, Some(TABLE))?;
            if prior.is_some() {
                return Err("unified index already exists without completion record".into());
            }
            let index: HDb<Bytes, Bytes> = env.create_database(&mut tx, Some(TABLE))?;
            let tx = RefCell::new(tx);
            let s = build(
                n,
                sid,
                scratch,
                c,
                |id| {
                    let t = tx.borrow();
                    let b = games
                        .get(&t, &id.0.to_be_bytes())
                        .map_err(io)?
                        .ok_or(Error::NotFound)?;
                    p1::decode(b).map_err(io)
                },
                |k, v| index.put(&mut tx.borrow_mut(), k, v).map_err(io),
            )?;
            tx.into_inner().commit()?;
            env.force_sync()?;
            env.prepare_for_closing().wait();
            s
        };
        build_ns = ns(t);
        let mut metrics = stats(s);
        metrics["game_bytes_before_index"] = json!(game_bytes);
        metrics["combined_native_bytes"] = json!(bytes(&path)?);
        fs::write(&stat_path, serde_json::to_vec(&metrics)?)?;
    }
    let metrics: Value = serde_json::from_reader(fs::File::open(stat_path)?)?;
    if p1::open(engine, &path).is_ok() {
        return Err("sealed reference allowed writable reopen".into());
    }

    let t = Instant::now();
    if engine == "sqlite-native" {
        let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.execute_batch("PRAGMA query_only=ON; PRAGMA cache_size=-32768;")?;
        let tx = conn.unchecked_transaction()?;
        let source = SqlSource { conn: &tx, sid };
        let r = Run {
            data: &source,
            scratch,
            mode: index_mode,
            storage: engine,
            case,
            metric,
            corpus_sha,
            plan_sha,
            n,
            prepare_ns,
            c,
        };
        evaluate(&source, &r, build_ns, ns(t), &metrics)?;
        tx.commit()?;
    } else {
        let env = unsafe {
            EnvOpenOptions::new()
                .flags(EnvFlags::READ_ONLY)
                .max_dbs(4)
                .open(&path)?
        };
        assert!(env.write_txn().is_err());
        let tx = env.read_txn()?;
        let games = env
            .open_database(&tx, Some("games"))?
            .ok_or("missing games")?;
        let index = env
            .open_database(&tx, Some(TABLE))?
            .ok_or("missing reference index")?;
        let source = LmdbSource {
            games,
            tx: &tx,
            sid,
        };
        let read = plybyte_index_lab::disk_readers::Lmdb {
            table: index,
            tx: &tx,
        };
        let r = Run {
            data: &source,
            scratch,
            mode: index_mode,
            storage: engine,
            case,
            metric,
            corpus_sha,
            plan_sha,
            n,
            prepare_ns,
            c,
        };
        evaluate(&read, &r, build_ns, ns(t), &metrics)?;
        drop(tx);
        env.prepare_for_closing().wait();
    }
    Ok(())
}
