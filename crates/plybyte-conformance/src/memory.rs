//! Ephemeral reference adapter, not a persistent storage candidate.
use crate::{aggregate, query};
use plybyte_core::*;
use std::{
    collections::BTreeMap,
    io::{BufReader, Read, Write},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

#[derive(Clone)]
struct State {
    id: Snapshot,
    games: BTreeMap<GameId, Game>,
}

pub struct MemoryReference {
    state: Mutex<State>,
    next: AtomicU64,
}
impl MemoryReference {
    pub fn new(source: [u8; 16]) -> Self {
        Self {
            state: Mutex::new(State {
                id: Snapshot {
                    source,
                    generation: 0,
                },
                games: BTreeMap::new(),
            }),
            next: AtomicU64::new(1),
        }
    }
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| Error::Corrupt("reference lock poisoned".into()))
    }
}
impl Database for MemoryReference {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            writable: true,
            durable: false,
            seal: false,
            variations: true,
            partial_positions: true,
        }
    }
    fn snapshot(&self) -> Result<Box<dyn StorageSnapshot>> {
        Ok(Box::new(self.lock()?.clone()))
    }
    fn begin_write(&self) -> Result<Box<dyn Transaction + '_>> {
        Ok(Box::new(Tx {
            db: self,
            working: self.lock()?.clone(),
        }))
    }
}
fn validate(g: &Game, c: &Cancel) -> Result<()> {
    projection::validate_game(g, c)
}
impl StorageSnapshot for State {
    fn id(&self) -> Snapshot {
        self.id
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.games
            .get(&id)
            .map(|g| g.header.clone())
            .ok_or(Error::NotFound)
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.games.get(&id).cloned().ok_or(Error::NotFound)
    }
    fn query(&self, q: &Query, p: &PageRequest, c: &Cancel) -> Result<Page> {
        c.check()?;
        if p.limit == 0 {
            return Err(Error::Invalid("zero page limit".into()));
        }
        let rows = query(&self.games.values().cloned().collect::<Vec<_>>(), q, c)?;
        let offset = if let Some(cursor) = &p.after {
            if cursor.snapshot != self.id {
                return Err(Error::StaleCursor);
            }
            let (saved, n): (Query, usize) =
                serde_json::from_slice(&cursor.opaque).map_err(|_| Error::StaleCursor)?;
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
                opaque: serde_json::to_vec(&(q, end)).map_err(|e| Error::Corrupt(e.to_string()))?,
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
        c.check()?;
        for g in self.games.values() {
            c.check()?;
            v(g.clone())?;
        }
        c.check()
    }
    fn aggregate(&self, q: &Query, c: &Cancel) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        if q.position.is_none() {
            return Err(Error::Invalid("aggregate requires position".into()));
        }
        Ok(aggregate(&query(
            &self.games.values().cloned().collect::<Vec<_>>(),
            q,
            c,
        )?))
    }
    fn export(&self, format: ExchangeFormat, out: &mut dyn Write, c: &Cancel) -> Result<()> {
        self.stream(c, &mut |g| match format {
            ExchangeFormat::CanonicalV1 => crate::canonical::write_record(&mut *out, &g),
            ExchangeFormat::Pgn => pgn::write_pgn(&g, &mut *out, c),
        })
    }
    fn verify(&self, c: &Cancel) -> Result<VerifyReport> {
        c.check()?;
        let mut issues = Vec::new();
        for g in self.games.values() {
            c.check()?;
            if let Err(e) = validate(g, c) {
                if e == Error::Cancelled {
                    return Err(e);
                }
                issues.push(format!("{:?}: {e}", g.header.id));
            }
        }
        Ok(VerifyReport {
            games: self.games.len() as u64,
            issues,
        })
    }
}
struct Tx<'a> {
    db: &'a MemoryReference,
    working: State,
}
impl Transaction for Tx<'_> {
    fn insert(&mut self, mut g: Game) -> Result<GameId> {
        validate(&g, &Cancel::default())?;
        let id = self
            .db
            .next
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map(GameId)
            .map_err(|_| Error::Invalid("ID overflow".into()))?;
        g.header.id = id;
        self.working.games.insert(id, g);
        Ok(id)
    }
    fn update(&mut self, g: Game) -> Result<()> {
        if !self.working.games.contains_key(&g.header.id) {
            return Err(Error::NotFound);
        }
        validate(&g, &Cancel::default())?;
        self.working.games.insert(g.header.id, g);
        Ok(())
    }
    fn delete(&mut self, id: GameId) -> Result<()> {
        self.working
            .games
            .remove(&id)
            .map(|_| ())
            .ok_or(Error::NotFound)
    }
    fn import(&mut self, format: ExchangeFormat, input: &mut dyn Read, c: &Cancel) -> Result<u64> {
        let before = self.working.clone();
        let mut visit = |g| self.insert(g).map(|_| ());
        let result = match format {
            ExchangeFormat::CanonicalV1 => {
                crate::canonical::read_records(BufReader::new(input), c, &mut visit)
            }
            ExchangeFormat::Pgn => pgn::read_pgn(BufReader::new(input), c, &mut visit),
        };
        if result.is_err() {
            self.working = before;
        }
        result
    }
    fn commit(mut self: Box<Self>) -> Result<Snapshot> {
        let mut state = self.db.lock()?;
        if state.id != self.working.id {
            return Err(Error::Conflict);
        }
        self.working.id.generation = self
            .working
            .id
            .generation
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("generation overflow".into()))?;
        let id = self.working.id;
        *state = self.working;
        Ok(id)
    }
    fn rollback(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}
