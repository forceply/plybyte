//! Ephemeral reference adapter, not a persistent storage candidate.
use crate::{aggregate, position_hits, query};
use plybyte_core::*;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

#[derive(Clone)]
struct State {
    id: SnapshotId,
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
                id: SnapshotId {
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
    fn snapshot(&self) -> Result<Box<dyn Snapshot>> {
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
impl Snapshot for State {
    fn id(&self) -> SnapshotId {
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
        if format != ExchangeFormat::CanonicalV1 {
            return Err(Error::Unsupported("PGN"));
        }
        self.stream(c, &mut |g| {
            serde_json::to_writer(&mut *out, &g).map_err(|e| Error::Io(e.to_string()))?;
            out.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))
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
        if format != ExchangeFormat::CanonicalV1 {
            return Err(Error::Unsupported("PGN"));
        }
        let before = self.working.clone();
        let result = (|| {
            let mut n = 0;
            for line in BufReader::new(input).lines() {
                c.check()?;
                let g = serde_json::from_str(&line.map_err(|e| Error::Io(e.to_string()))?)
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                self.insert(g)?;
                n += 1;
            }
            c.check()?;
            Ok(n)
        })();
        if result.is_err() {
            self.working = before;
        }
        result
    }
    fn commit(mut self: Box<Self>) -> Result<SnapshotId> {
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
