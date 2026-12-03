//! Single-owner experimental semantic adapter. Materialized snapshots are a
//! correctness control, not the final native snapshot or indexing strategy.
use crate::{decode, encode, Change, Store};
use plybyte_conformance::{aggregate, query};
use plybyte_core::*;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{BufReader, Read, Write},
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
/// Bounded one-generation handoff, stored in the very same native commit
/// as the records. This is not a WAL; missed/large generations require
/// a rebuild from a matching snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommittedChange {
    Insert(GameId),
    Replace(GameId),
    Delete(GameId),
}
impl CommittedChange {
    pub fn id(self) -> GameId {
        match self {
            Self::Insert(id) | Self::Replace(id) | Self::Delete(id) => id,
        }
    }
}
const MAX_DELTA: usize = 4096;
struct Meta {
    id: SnapshotId,
    next: u64,
    delta: Option<Vec<CommittedChange>>,
}
impl Meta {
    fn bytes(&self) -> Result<Vec<u8>> {
        let mut b = b"PBM3".to_vec();
        b.extend_from_slice(&self.id.source);
        b.extend_from_slice(&self.id.generation.to_le_bytes());
        b.extend_from_slice(&self.next.to_le_bytes());
        match &self.delta {
            None => b.extend_from_slice(&u32::MAX.to_le_bytes()),
            Some(changes) => {
                if changes.len() > MAX_DELTA {
                    return Err(Error::Invalid("delta too large".into()));
                }
                b.extend_from_slice(&(changes.len() as u32).to_le_bytes());
                for change in changes {
                    b.push(match change {
                        CommittedChange::Insert(_) => 1,
                        CommittedChange::Replace(_) => 2,
                        CommittedChange::Delete(_) => 3,
                    });
                    b.extend_from_slice(&change.id().0.to_le_bytes());
                }
            }
        }
        Ok(b)
    }
    fn parse(b: &[u8]) -> Result<Self> {
        let bad = || Error::Corrupt("invalid generation metadata".into());
        // PBM2 used a fixed bincode tuple, exactly 32 bytes, no delta.
        if b.len() == 32 {
            let (id, next): (SnapshotId, u64) = bincode::deserialize(b).map_err(corrupt)?;
            if next == 0 {
                return Err(bad());
            }
            return Ok(Self {
                id,
                next,
                delta: None,
            });
        }
        if b.len() < 40 || &b[..4] != b"PBM3" {
            return Err(bad());
        }
        let id = SnapshotId {
            source: b[4..20].try_into().map_err(|_| bad())?,
            generation: u64::from_le_bytes(b[20..28].try_into().map_err(|_| bad())?),
        };
        let next = u64::from_le_bytes(b[28..36].try_into().map_err(|_| bad())?);
        if next == 0 {
            return Err(bad());
        }
        let n = u32::from_le_bytes(b[36..40].try_into().map_err(|_| bad())?);
        let delta = if n == u32::MAX {
            if b.len() != 40 {
                return Err(bad());
            }
            None
        } else {
            let n = n as usize;
            if n > MAX_DELTA || b.len() != 40 + n * 9 {
                return Err(bad());
            }
            let mut last = 0;
            let mut changes = Vec::with_capacity(n);
            for item in b[40..].chunks_exact(9) {
                let k = u64::from_le_bytes(item[1..].try_into().map_err(|_| bad())?);
                if k <= last || k >= next {
                    return Err(bad());
                }
                last = k;
                let k = GameId(k);
                changes.push(match item[0] {
                    1 => CommittedChange::Insert(k),
                    2 => CommittedChange::Replace(k),
                    3 => CommittedChange::Delete(k),
                    _ => return Err(bad()),
                });
            }
            Some(changes)
        };
        Ok(Self { id, next, delta })
    }
}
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
            let m = Meta {
                id: SnapshotId {
                    source,
                    generation: 0,
                },
                next: 1,
                delta: Some(vec![]),
            };
            store
                .apply(&[Change::Put(META, m.bytes()?)], true)
                .map_err(io)?;
        } else if meta(store.as_ref())?.id.source != source {
            return Err(Error::Conflict);
        }
        Ok(Self {
            store: Mutex::new(store),
            durable: !engine.starts_with("sqlite-normal"),
        })
    }
    fn lock(&self) -> Result<MutexGuard<'_, Box<dyn Store>>> {
        self.store.lock().map_err(io)
    }
}
fn meta(s: &dyn Store) -> Result<Meta> {
    Meta::parse(
        &s.get(META)
            .map_err(io)?
            .ok_or(Error::Corrupt("missing metadata".into()))?,
    )
}
fn materialize(s: &dyn Store, id: SnapshotId) -> Result<Box<dyn Snapshot>> {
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
impl ExperimentalDb {
    /// Snapshot and allocator high-water captured under the same owner lock.
    /// Used by immutable publishers; aborted IDs must never be reused.
    pub fn snapshot_with_high_water(&self) -> Result<(Box<dyn Snapshot>, u64)> {
        let s = self.lock()?;
        let m = meta(s.as_ref())?;
        Ok((materialize(s.as_ref(), m.id)?, m.next - 1))
    }
    /// Return an exact matching snapshot and the committed net change set.
    /// The caller must rebuild if its source/generation is too old or a
    /// large transaction omitted the bounded delta. Never serve stale index results.
    pub fn snapshot_since(
        &self,
        previous: SnapshotId,
    ) -> Result<(Box<dyn Snapshot>, Vec<CommittedChange>)> {
        let s = self.lock()?;
        let m = meta(s.as_ref())?;
        if previous.source != m.id.source {
            return Err(Error::Conflict);
        }
        let changes = if previous == m.id {
            vec![]
        } else if previous.generation.checked_add(1) == Some(m.id.generation) {
            m.delta
                .ok_or(Error::Unsupported("delta unavailable; rebuild index"))?
        } else {
            return Err(Error::Conflict);
        };
        Ok((materialize(s.as_ref(), m.id)?, changes))
    }
}
fn validate(g: &Game, c: &Cancel) -> Result<()> {
    projection::validate_game(g, c)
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
        materialize(s.as_ref(), meta(s.as_ref())?.id)
    }
    fn begin_write(&self) -> Result<Box<dyn Transaction + '_>> {
        let guard = self.lock()?;
        let id = meta(guard.as_ref())?.id;
        Ok(Box::new(Tx {
            guard,
            id,
            changes: BTreeMap::new(),
        }))
    }
}
fn query_hash(q: &Query) -> Result<[u8; 32]> {
    Ok(Sha256::digest(bincode::serialize(q).map_err(io)?).into())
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
            if cur.opaque.len() != 40 || cur.opaque[..32] != query_hash(q)? {
                return Err(Error::StaleCursor);
            }
            let n = usize::try_from(u64::from_le_bytes(
                cur.opaque[32..]
                    .try_into()
                    .map_err(|_| Error::StaleCursor)?,
            ))
            .map_err(|_| Error::StaleCursor)?;
            if n == 0 || n >= rows.len() {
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
                opaque: [query_hash(q)?.as_slice(), &(end as u64).to_le_bytes()].concat(),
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
        self.stream(c, &mut |g| match f {
            ExchangeFormat::CanonicalV1 => {
                plybyte_conformance::canonical::write_record(&mut *out, &g)
            }
            ExchangeFormat::Pgn => pgn::write_pgn(&g, &mut *out, c),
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
        let mut m = meta(self.guard.as_ref())?;
        let next = m.next;
        m.next = next
            .checked_add(1)
            .ok_or(Error::Invalid("id overflow".into()))?;
        // Reserve before returning an ID; preserve the committed delta.
        self.guard
            .apply(&[Change::Put(META, m.bytes()?)], true)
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
        let saved = self.changes.clone();
        let mut visit = |g| self.insert(g).map(|_| ());
        let r = match f {
            ExchangeFormat::CanonicalV1 => {
                plybyte_conformance::canonical::read_records(BufReader::new(input), c, &mut visit)
            }
            ExchangeFormat::Pgn => pgn::read_pgn(BufReader::new(input), c, &mut visit),
        };
        if r.is_err() {
            self.changes = saved;
        }
        r
    }
    fn commit(mut self: Box<Self>) -> Result<SnapshotId> {
        let mut m = meta(self.guard.as_ref())?;
        if m.id != self.id {
            return Err(Error::Conflict);
        }
        m.id.generation =
            m.id.generation
                .checked_add(1)
                .ok_or(Error::Invalid("generation overflow".into()))?;
        let staged = std::mem::take(&mut self.changes);
        let mut delta = if staged.len() <= MAX_DELTA {
            Some(Vec::new())
        } else {
            None
        };
        let mut changes = Vec::with_capacity(staged.len() + 1);
        for (k, v) in staged {
            let existed = self.guard.get(k).map_err(io)?.is_some();
            match (existed, v) {
                (false, None) => {} // insert then delete in same transaction
                (true, None) => {
                    if let Some(d) = &mut delta {
                        d.push(CommittedChange::Delete(k));
                    }
                    changes.push(Change::Delete(k));
                }
                (existed, Some(b)) => {
                    if let Some(d) = &mut delta {
                        d.push(if existed {
                            CommittedChange::Replace(k)
                        } else {
                            CommittedChange::Insert(k)
                        });
                    }
                    changes.push(Change::Put(k, b));
                }
            }
        }
        m.delta = delta;
        changes.push(Change::Put(META, m.bytes()?));
        self.guard.apply(&changes, true).map_err(io)?;
        Ok(m.id)
    }
    fn rollback(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}
