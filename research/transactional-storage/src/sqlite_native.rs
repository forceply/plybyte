//! Independently optimized SQLite control: typed, indexed metadata, exact SQL
//! predicates and ordering, normalized Unicode binary keys. Same PBX2 body.
use super::*;
use plybyte_core::{Field, Filter, TextMatch};
use rusqlite::{params, params_from_iter, types::Value, Connection, OpenFlags};

pub struct Native(Connection);
impl Native {
    pub fn open(path: &Path, readonly: bool) -> Result<Self> {
        let c = if readonly {
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?
        } else {
            Connection::open(path)?
        };
        c.execute_batch("PRAGMA busy_timeout=5000; PRAGMA cache_size=-32768;")?;
        if !readonly {
            let sealed: i64 = c.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='p3_reference_v1'",
                [],
                |r| r.get(0),
            )?;
            if sealed != 0 {
                return Err("sealed reference cannot be opened writable".into());
            }
            #[cfg(not(feature = "consolidation"))]
            {
                let other:i64=c.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='position_idx_v1'",[],|r|r.get(0))?;
                if other != 0 {
                    return Err("incompatible transactional position schema".into());
                }
            }
            c.execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
                 CREATE TABLE IF NOT EXISTS games(
                  id BLOB PRIMARY KEY, payload BLOB NOT NULL, is_game INTEGER NOT NULL,
                  white BLOB, black BLOB, event BLOB, site BLOB, eco BLOB,
                  year INTEGER, welo INTEGER, belo INTEGER, result INTEGER, duplicate BLOB
                 ) WITHOUT ROWID;
                 CREATE INDEX IF NOT EXISTS g_white ON games(white) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_black ON games(black) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_event ON games(event) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_site ON games(site) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_eco ON games(eco) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_year_elo ON games(year DESC,welo DESC,id) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_welo ON games(welo) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_belo ON games(belo) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_result ON games(result) WHERE is_game=1;
                 CREATE INDEX IF NOT EXISTS g_duplicate ON games(duplicate) WHERE is_game=1;"
            )?;
        }
        #[cfg(feature = "consolidation")]
        {
            let present: i64 = c.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='position_idx_v1'",
                [],
                |r| r.get(0),
            )?;
            if present == 0 {
                if readonly {
                    return Err("missing native position schema".into());
                }
                let rows: i64 = c.query_row("SELECT count(*) FROM games", [], |r| r.get(0))?;
                if rows != 0 {
                    return Err("cannot enable position index on populated store".into());
                }
                c.execute_batch("CREATE TABLE position_idx_v1(k BLOB PRIMARY KEY) WITHOUT ROWID;")?;
            }
        }
        Ok(Self(c))
    }
}
fn normalized(s: Option<&str>) -> Option<Vec<u8>> {
    s.map(|s| s.to_lowercase().into_bytes())
}
fn bound(args: &mut Vec<Value>, v: Value) -> String {
    args.push(v);
    format!("?{}", args.len())
}
fn successor(mut b: Vec<u8>) -> Option<Vec<u8>> {
    while let Some(last) = b.pop() {
        if last != 255 {
            b.push(last + 1);
            return Some(b);
        }
    }
    None
}
fn text(col: &str, mode: TextMatch, value: &str, args: &mut Vec<Value>) -> String {
    let b = value.to_lowercase().into_bytes();
    if mode == TextMatch::Prefix && b.is_empty() {
        return format!("{col} IS NOT NULL");
    }
    let v = bound(args, Value::Blob(b.clone()));
    let predicate = match mode {
        TextMatch::Exact => format!("{col}={v}"),
        TextMatch::Contains => format!("instr({col},{v})>0"),
        TextMatch::Prefix => {
            if let Some(high) = successor(b) {
                let h = bound(args, Value::Blob(high));
                format!("{col}>={v} AND {col}<{h}")
            } else {
                format!("{col}>={v}")
            }
        }
    };
    // Missing strings are false, also under NOT.
    format!("({col} IS NOT NULL AND {predicate})")
}
fn num(col: &str, min: u16, max: u16, args: &mut Vec<Value>) -> String {
    let a = bound(args, Value::Integer(min as i64));
    let b = bound(args, Value::Integer(max as i64));
    format!("({col} IS NOT NULL AND {col} BETWEEN {a} AND {b})")
}
fn predicate(f: &Filter, args: &mut Vec<Value>) -> String {
    match f {
        Filter::All => "1".into(),
        Filter::Text { field, mode, value } => match field {
            Field::EitherPlayer => format!(
                "({} OR {})",
                text("white", *mode, value, args),
                text("black", *mode, value, args)
            ),
            Field::White => text("white", *mode, value, args),
            Field::Black => text("black", *mode, value, args),
            Field::Event => text("event", *mode, value, args),
            Field::Site => text("site", *mode, value, args),
            Field::Eco => text("eco", *mode, value, args),
        },
        Filter::Year { min, max } => num("year", *min, *max, args),
        Filter::EloBoth { min, max } => format!(
            "({} AND {})",
            num("welo", *min, *max, args),
            num("belo", *min, *max, args)
        ),
        Filter::Result(r) => format!(
            "result={}",
            bound(
                args,
                Value::Integer(crate::metadata_index::result(*r) as i64)
            )
        ),
        Filter::And(fs) if fs.is_empty() => "1".into(),
        Filter::Or(fs) if fs.is_empty() => "0".into(),
        Filter::And(fs) | Filter::Or(fs) => {
            let op = if matches!(f, Filter::And(_)) {
                " AND "
            } else {
                " OR "
            };
            format!(
                "({})",
                fs.iter()
                    .map(|f| predicate(f, args))
                    .collect::<Vec<_>>()
                    .join(op)
            )
        }
        Filter::Not(f) => format!("NOT ({})", predicate(f, args)),
    }
}
impl Store for Native {
    fn finish_import(&mut self) -> Result<()> {
        self.0.execute_batch("ANALYZE;")?;
        Ok(())
    }
    fn apply_observed(
        &mut self,
        changes: &[Change],
        commit: bool,
        before_commit: &mut dyn FnMut(),
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        {
            let mut put = tx.prepare_cached(
                "INSERT INTO games VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET payload=excluded.payload,is_game=excluded.is_game,
             white=excluded.white,black=excluded.black,event=excluded.event,site=excluded.site,
             eco=excluded.eco,year=excluded.year,welo=excluded.welo,belo=excluded.belo,
             result=excluded.result,duplicate=excluded.duplicate",
            )?;
            let mut del = tx.prepare_cached("DELETE FROM games WHERE id=?")?;
            #[cfg(feature = "consolidation")]
            let (mut prev, mut remove, mut add) = (
                tx.prepare_cached("SELECT payload FROM games WHERE id=?")?,
                tx.prepare_cached("DELETE FROM position_idx_v1 WHERE k=?")?,
                tx.prepare_cached("INSERT INTO position_idx_v1 VALUES(?)")?,
            );
            for c in changes {
                #[cfg(feature = "consolidation")]
                {
                    let (i, new) = match c {
                        Change::Put(i, b) => (*i, Some(b.as_slice())),
                        Change::Delete(i) => (*i, None),
                    };
                    let old: Option<Bytes> = {
                        let mut rows = prev.query(params![&key(i)[..]])?;
                        match rows.next()? {
                            Some(r) => Some(r.get(0)?),
                            None => None,
                        }
                    };
                    let (removed, added) = crate::position_keys::diff(i, old.as_deref(), new)?;
                    for k in removed {
                        remove.execute(params![k])?;
                    }
                    for k in added {
                        add.execute(params![k])?;
                    }
                }
                match c {
                    Change::Put(i, b) if b.starts_with(MAGIC) => {
                        let h = decode_header(b)?;
                        if h.id != *i {
                            return Err("header ID differs from key".into());
                        }
                        put.execute(params![
                            &key(*i)[..],
                            b,
                            1,
                            normalized(h.white.name.as_deref()),
                            normalized(h.black.name.as_deref()),
                            normalized(h.event.name.as_deref()),
                            normalized(h.site.name.as_deref()),
                            normalized(h.eco.as_deref()),
                            h.date.year_opt(),
                            h.white_elo,
                            h.black_elo,
                            crate::metadata_index::result(h.result),
                            crate::metadata_index::duplicate_prefix(b)?
                        ])?;
                    }
                    Change::Put(i, b) => {
                        put.execute(params![
                            &key(*i)[..],
                            b,
                            0,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null,
                            rusqlite::types::Null
                        ])?;
                    }
                    Change::Delete(i) => {
                        del.execute(params![&key(*i)[..]])?;
                    }
                }
            }
        }
        before_commit();
        if commit {
            tx.commit()?;
        } else {
            tx.rollback()?;
        }
        Ok(())
    }
    fn get(&self, i: GameId) -> Result<Option<Bytes>> {
        let mut q = self
            .0
            .prepare_cached("SELECT payload FROM games WHERE id=?")?;
        let mut rows = q.query(params![&key(i)[..]])?;
        Ok(match rows.next()? {
            Some(r) => Some(r.get(0)?),
            None => None,
        })
    }
    fn scan(&self, visitor: &mut dyn FnMut(GameId, &[u8]) -> Result<()>) -> Result<()> {
        let mut q = self
            .0
            .prepare_cached("SELECT id,payload FROM games ORDER BY id")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let k: Bytes = r.get(0)?;
            let v: Bytes = r.get(1)?;
            visitor(id(&k)?, &v)?;
        }
        Ok(())
    }
    fn read_batch(&self, ids: &[GameId]) -> Result<Vec<Option<Bytes>>> {
        let tx = self.0.unchecked_transaction()?;
        let out = {
            let mut q = tx.prepare_cached("SELECT payload FROM games WHERE id=?")?;
            let mut out = Vec::with_capacity(ids.len());
            for i in ids {
                let mut rows = q.query(params![&key(*i)[..]])?;
                out.push(match rows.next()? {
                    Some(r) => Some(r.get(0)?),
                    None => None,
                });
            }
            out
        };
        tx.commit()?;
        Ok(out)
    }
    fn fork_reader(&self) -> Result<Box<dyn Store>> {
        Ok(Box::new(ReadOnly(Box::new(Self::open(
            Path::new(self.0.path().ok_or("not a file")?),
            true,
        )?))))
    }
    fn reclaim(&mut self) -> Result<bool> {
        self.0
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(true)
    }
    fn indexed(&self) -> bool {
        true
    }
    #[cfg(feature = "consolidation")]
    fn visit_index_keys(
        &self,
        low: &[u8],
        high: &[u8],
        visit: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        let mut q = self
            .0
            .prepare_cached("SELECT k FROM position_idx_v1 WHERE k>=? AND k<? ORDER BY k")?;
        let mut rows = q.query(params![low, high])?;
        while let Some(r) = rows.next()? {
            let k: Bytes = r.get(0)?;
            visit(&k)?;
        }
        Ok(())
    }
    #[cfg(feature = "consolidation")]
    fn native_header_page(
        &self,
        q: &plybyte_core::Query,
        limit: usize,
    ) -> Result<Option<(usize, Vec<Header>)>> {
        use plybyte_core::Sort;
        if q.position.is_some() {
            return Ok(None);
        }
        let mut args = Vec::new();
        let pred = predicate(&q.filter, &mut args);
        let order = match q.sort {
            Sort::Id => "id",
            Sort::YearAscending => "year IS NULL,year ASC,id",
            Sort::YearDescending => "year DESC,id",
            Sort::WhiteEloDescending => "welo DESC,id",
        };
        let tx = self.0.unchecked_transaction()?;
        let count: i64 = tx.query_row(
            &format!("SELECT count(*) FROM games WHERE is_game=1 AND ({pred})"),
            params_from_iter(args.iter()),
            |r| r.get(0),
        )?;
        let mut headers = Vec::new();
        {
            let mut st=tx.prepare_cached(&format!("SELECT payload FROM games WHERE is_game=1 AND ({pred}) ORDER BY {order} LIMIT {limit}"))?;
            let mut rows = st.query(params_from_iter(args.iter()))?;
            while let Some(row) = rows.next()? {
                let b: Bytes = row.get(0)?;
                headers.push(decode_header(&b)?);
            }
        }
        tx.commit()?;
        Ok(Some((usize::try_from(count)?, headers)))
    }
    fn native_query(&self, f: &Filter) -> Result<Option<Vec<GameId>>> {
        let mut args = Vec::new();
        let sql = match f {
            Filter::All => {
                "SELECT id FROM games WHERE is_game=1 ORDER BY year DESC,welo DESC,id".to_string()
            }
            Filter::Text {
                field: Field::EitherPlayer,
                mode,
                value,
            } if *mode != TextMatch::Contains => {
                let w = text("white", *mode, value, &mut args);
                let b = text("black", *mode, value, &mut args);
                format!("WITH matched AS MATERIALIZED (SELECT id,year,welo FROM games INDEXED BY g_white WHERE is_game=1 AND {w} UNION SELECT id,year,welo FROM games INDEXED BY g_black WHERE is_game=1 AND {b}) SELECT id FROM matched ORDER BY year DESC,welo DESC,id")
            }
            Filter::Text { field, mode, value } if *mode != TextMatch::Contains => {
                let col = match field {
                    Field::White => "white",
                    Field::Black => "black",
                    Field::Event => "event",
                    Field::Site => "site",
                    Field::Eco => "eco",
                    Field::EitherPlayer => unreachable!(),
                };
                let expr = text(col, *mode, value, &mut args);
                format!("WITH matched AS MATERIALIZED (SELECT id,year,welo FROM games INDEXED BY g_{col} WHERE is_game=1 AND {expr}) SELECT id FROM matched ORDER BY year DESC,welo DESC,id")
            }
            _ => {
                // Separate selective access from ordering.
                format!("WITH matched AS MATERIALIZED (SELECT id,year,welo FROM games WHERE is_game=1 AND ({})) SELECT id FROM matched ORDER BY year DESC,welo DESC,id",predicate(f,&mut args))
            }
        };
        let mut stmt = self.0.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(args))?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let b: Bytes = r.get(0)?;
            out.push(id(&b)?);
        }
        Ok(Some(out))
    }
    fn native_duplicates(&self, b: &[u8]) -> Result<Option<Vec<GameId>>> {
        let mut q = self
            .0
            .prepare_cached("SELECT id FROM games WHERE is_game=1 AND duplicate=? ORDER BY id")?;
        let mut rows = q.query(params![crate::metadata_index::duplicate_prefix(b)?])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let b: Bytes = r.get(0)?;
            out.push(id(&b)?);
        }
        Ok(Some(out))
    }
}
