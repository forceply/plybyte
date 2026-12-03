//! Single-owner experimental semantic adapter. Materialized snapshots are a
//! correctness control, not the final native snapshot or indexing strategy.
use crate::{decode, encode, Change, Store};
use plybyte_conformance::{aggregate, position_hits, query};
use plybyte_core::*;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    sync::{Mutex, MutexGuard},
};
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
fn corrupt(e: impl std::fmt::Display) -> Error {
    Error::Corrupt(e.to_string())
}
const META: GameId = GameId(0);
type Meta = (SnapshotId, u64);
pub struct ExperimentalDb {
    store: Mutex<Box<dyn Store>>,
    durable: bool,
}
impl ExperimentalDb {
    pub fn open(engine: &str, path: &Path, source: [u8; 16]) -> Result<Self> {
        let mut store = crate::open(engine, path).map_err(io)?;
        if store.get(META).map_err(io)?.is_none() {
            let mut empty = true;
            store
                .scan(&mut |_, _| {
                    empty = false;
                    Ok(())
                })
                .map_err(io)?;
            if !empty {
                return Err(Error::Invalid("not a semantic experiment database".into()));
            }
            let m = (
                SnapshotId {
                    source,
                    generation: 0,
                },
                1u64,
            );
            store
                .apply(
                    &[Change::Put(META, bincode::serialize(&m).map_err(io)?)],
                    true,
                )
                .map_err(io)?;
        }
        Ok(Self {
            store: Mutex::new(store),
            durable: engine != "sqlite-normal",
        })
    }
    fn lock(&self) -> Result<MutexGuard<'_, Box<dyn Store>>> {
        self.store.lock().map_err(io)
    }
}
fn meta(s: &dyn Store) -> Result<Meta> {
    bincode::deserialize(
        &s.get(META)
            .map_err(io)?
            .ok_or(Error::Corrupt("missing metadata".into()))?,
    )
    .map_err(corrupt)
}
fn validate(g: &Game, c: &Cancel) -> Result<()> {
    position_hits(
        g,
        &PositionQuery {
            position: Position::Partial {
                masks: vec![],
                turn: None,
            },
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        },
        c,
    )?;
    Ok(())
}
impl Database for ExperimentalDb {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            writable: true,
            durable: self.durable,
            seal: false,
            variations: true,
            partial_positions: true,
        }
    }
    fn snapshot(&self) -> Result<Box<dyn Snapshot>> {
        let s = self.lock()?;
        let (id, _) = meta(s.as_ref())?;
        let mut games = Vec::new();
        s.scan(&mut |k, b| {
            if k != META {
                let g = decode(b)?;
                if g.header.id != k {
                    return Err("key mismatch".into());
                }
                games.push(g);
            }
            Ok(())
        })
        .map_err(corrupt)?;
        Ok(Box::new(Snap { id, games }))
    }
    fn begin_write(&self) -> Result<Box<dyn Transaction + '_>> {
        let guard = self.lock()?;
        let (id, _) = meta(guard.as_ref())?;
        Ok(Box::new(Tx {
            guard,
            id,
            changes: BTreeMap::new(),
        }))
    }
}
struct Snap {
    id: SnapshotId,
    games: Vec<Game>,
}
impl Snapshot for Snap {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn header(&self, id: GameId) -> Result<Header> {
        Ok(self.game(id, &Cancel::default())?.header)
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.games
            .binary_search_by_key(&id, |g| g.header.id)
            .map(|i| self.games[i].clone())
            .map_err(|_| Error::NotFound)
    }
    fn query(&self, q: &Query, p: &PageRequest, c: &Cancel) -> Result<Page> {
        c.check()?;
        if p.limit == 0 {
            return Err(Error::Invalid("zero limit".into()));
        }
        let rows = query(&self.games, q, c)?;
        let offset = if let Some(cur) = &p.after {
            if cur.snapshot != self.id {
                return Err(Error::StaleCursor);
            }
            let (saved, n): (Query, usize) =
                bincode::deserialize(&cur.opaque).map_err(|_| Error::StaleCursor)?;
            if saved != *q || n == 0 || n >= rows.len() {
                return Err(Error::StaleCursor);
            }
            n
        } else {
            0
        };
        let end = offset.saturating_add(p.limit as usize).min(rows.len());
        let next = if end < rows.len() {
            Some(Cursor {
                snapshot: self.id,
                opaque: bincode::serialize(&(q, end)).map_err(io)?,
            })
        } else {
            None
        };
        Ok(Page {
            rows: rows[offset..end].to_vec(),
            next,
            exact_total: p.exact_total.then_some(rows.len() as u64),
        })
    }
    fn stream(&self, c: &Cancel, v: &mut dyn FnMut(Game) -> Result<()>) -> Result<()> {
        for g in &self.games {
            c.check()?;
            v(g.clone())?;
        }
        c.check()
    }
    fn aggregate(&self, q: &Query, c: &Cancel) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        if q.position.is_none() {
            return Err(Error::Invalid("position required".into()));
        }
        Ok(aggregate(&query(&self.games, q, c)?))
    }
    fn export(&self, f: ExchangeFormat, out: &mut dyn Write, c: &Cancel) -> Result<()> {
        if f != ExchangeFormat::CanonicalV1 {
            return Err(Error::Unsupported("PGN"));
        }
        self.stream(c, &mut |g| {
            serde_json::to_writer(&mut *out, &g).map_err(io)?;
            out.write_all(b"\n").map_err(io)
        })
    }
    fn verify(&self, c: &Cancel) -> Result<VerifyReport> {
        let mut issues = vec![];
        for g in &self.games {
            c.check()?;
            if let Err(e) = validate(g, c) {
                if e == Error::Cancelled {
                    return Err(e);
                }
                issues.push(e.to_string());
            }
        }
        Ok(VerifyReport {
            games: self.games.len() as u64,
            issues,
        })
    }
}
struct Tx<'a> {
    guard: MutexGuard<'a, Box<dyn Store>>,
    id: SnapshotId,
    changes: BTreeMap<GameId, Option<Vec<u8>>>,
}
impl Tx<'_> {
    fn exists(&self, id: GameId) -> Result<bool> {
        if id == META {
            return Ok(false);
        }
        if let Some(v) = self.changes.get(&id) {
            Ok(v.is_some())
        } else {
            Ok(self.guard.get(id).map_err(io)?.is_some())
        }
    }
}
impl Transaction for Tx<'_> {
    fn insert(&mut self, mut g: Game) -> Result<GameId> {
        validate(&g, &Cancel::default())?;
        let (id, next) = meta(self.guard.as_ref())?;
        let new = next
            .checked_add(1)
            .ok_or(Error::Invalid("id overflow".into()))?;
        // Reserve before returning an ID, including if this transaction aborts.
        self.guard
            .apply(
                &[Change::Put(
                    META,
                    bincode::serialize(&(id, new)).map_err(io)?,
                )],
                true,
            )
            .map_err(io)?;
        g.header.id = GameId(next);
        self.changes
            .insert(g.header.id, Some(encode(&g).map_err(io)?));
        Ok(g.header.id)
    }
    fn update(&mut self, g: Game) -> Result<()> {
        if !self.exists(g.header.id)? {
            return Err(Error::NotFound);
        }
        validate(&g, &Cancel::default())?;
        self.changes
            .insert(g.header.id, Some(encode(&g).map_err(io)?));
        Ok(())
    }
    fn delete(&mut self, id: GameId) -> Result<()> {
        if !self.exists(id)? {
            return Err(Error::NotFound);
        }
        self.changes.insert(id, None);
        Ok(())
    }
    fn import(&mut self, f: ExchangeFormat, input: &mut dyn Read, c: &Cancel) -> Result<u64> {
        if f != ExchangeFormat::CanonicalV1 {
            return Err(Error::Unsupported("PGN"));
        }
        let saved = self.changes.clone();
        let r = (|| {
            let mut n = 0;
            for line in BufReader::new(input).lines() {
                c.check()?;
                self.insert(serde_json::from_str(&line.map_err(io)?).map_err(corrupt)?)?;
                n += 1;
            }
            c.check()?;
            Ok(n)
        })();
        if r.is_err() {
            self.changes = saved;
        }
        r
    }
    fn commit(mut self: Box<Self>) -> Result<SnapshotId> {
        let (id, next) = meta(self.guard.as_ref())?;
        if id != self.id {
            return Err(Error::Conflict);
        }
        let id = SnapshotId {
            source: id.source,
            generation: id
                .generation
                .checked_add(1)
                .ok_or(Error::Invalid("generation overflow".into()))?,
        };
        let mut changes: Vec<_> = std::mem::take(&mut self.changes)
            .into_iter()
            .map(|(k, v)| match v {
                Some(b) => Change::Put(k, b),
                None => Change::Delete(k),
            })
            .collect();
        changes.push(Change::Put(
            META,
            bincode::serialize(&(id, next)).map_err(io)?,
        ));
        self.guard.apply(&changes, true).map_err(io)?;
        Ok(id)
    }
    fn rollback(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}
