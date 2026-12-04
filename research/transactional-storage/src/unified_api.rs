//! Bounded, single-native-environment qualification API. This is NOT the final
//! incremental writable index: it rebuilds P3 in the same native transaction.
//! No mapped bytes, cursor or transaction can leave the scoped reader.
use crate::{
    decode, decode_header, encode,
    runtime_guard::{Gate, Limits},
};
use heed::{types::Bytes, Database as Kv, Env, EnvFlags, EnvOpenOptions, RoTxn, RwTxn};
use plybyte_core::*;
use plybyte_index_lab::{
    disk::{build_disk_hybrid_with_options, DiskBuildOptions, DiskIndex},
    disk_readers::Lmdb,
    BuildLimits, Source,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
type Table = Kv<Bytes, Bytes>;
const MAP_BYTES: usize = 64 * 1024 * 1024;
const MAX_GAMES: usize = 2048;
const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const SCHEMA: &[u8] = b"P0LAB01\x00checksum-off-4k";
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
fn bad(e: impl std::fmt::Display) -> Error {
    Error::Corrupt(e.to_string())
}
fn key(id: GameId) -> [u8; 8] {
    id.0.to_be_bytes()
}
fn meta_bytes(sid: SnapshotId, next: u64, digest: [u8; 32]) -> Vec<u8> {
    let mut b = SCHEMA.to_vec();
    b.extend(sid.source);
    b.extend(sid.generation.to_le_bytes());
    b.extend(next.to_le_bytes());
    b.extend(digest);
    b
}
fn parse_meta(b: &[u8]) -> Result<(SnapshotId, u64, [u8; 32])> {
    if b.len() != SCHEMA.len() + 64 || !b.starts_with(SCHEMA) {
        return Err(bad("schema/integrity mode"));
    }
    let b = &b[SCHEMA.len()..];
    let next = u64::from_le_bytes(b[24..32].try_into().unwrap());
    if next == 0 {
        return Err(bad("ID high water"));
    }
    Ok((
        SnapshotId {
            source: b[..16].try_into().unwrap(),
            generation: u64::from_le_bytes(b[16..24].try_into().unwrap()),
        },
        next,
        b[32..64].try_into().unwrap(),
    ))
}
/// The same split PBX2 record codec used by the physical layout qualification.
pub fn split_game(g: &Game) -> Result<[Vec<u8>; 3]> {
    let full = encode(g).map_err(io)?;
    let hlen = u32::from_le_bytes(full[4..8].try_into().unwrap()) as usize;
    let h = full[..8 + hlen].to_vec();
    let words = g.line.moves.iter().map(|n| n.word).collect::<Vec<_>>();
    let moves = bincode::serialize(&(&g.start, words)).map_err(io)?;
    let off = h.len() + moves.len();
    if full.get(h.len()..off) != Some(moves.as_slice()) {
        return Err(bad("split codec mismatch"));
    }
    let ann = full[off..].to_vec();
    Ok([h, moves, ann])
}
#[derive(Clone, Copy)]
struct Tables {
    meta: Table,
    header: Table,
    moves: Table,
    ann: Table,
    index: Table,
}
impl Tables {
    fn create(env: &Env, t: &mut RwTxn) -> Result<Self> {
        let mut table = |n| env.create_database::<Bytes, Bytes>(t, Some(n)).map_err(io);
        Ok(Self {
            meta: table("meta")?,
            header: table("headers")?,
            moves: table("moves")?,
            ann: table("annotations")?,
            index: table("position-index")?,
        })
    }
    fn open(env: &Env, t: &RoTxn) -> Result<Self> {
        let table = |n| {
            env.open_database::<Bytes, Bytes>(t, Some(n))
                .map_err(io)?
                .ok_or_else(|| bad("missing table"))
        };
        Ok(Self {
            meta: table("meta")?,
            header: table("headers")?,
            moves: table("moves")?,
            ann: table("annotations")?,
            index: table("position-index")?,
        })
    }
    fn state(self, t: &RoTxn) -> Result<(SnapshotId, u64, [u8; 32])> {
        parse_meta(
            self.meta
                .get(t, b"state")
                .map_err(io)?
                .ok_or_else(|| bad("missing state"))?,
        )
    }
    fn game(self, t: &RoTxn, id: GameId) -> Result<Game> {
        let k = key(id);
        let mut bytes = Vec::new();
        for (i, table) in [self.header, self.moves, self.ann].into_iter().enumerate() {
            let v = table.get(t, &k).map_err(io)?.ok_or_else(|| {
                if i == 0 {
                    Error::NotFound
                } else {
                    bad("missing split record")
                }
            })?;
            if bytes.len().saturating_add(v.len()) > MAX_PAYLOAD {
                return Err(bad("record limit"));
            }
            bytes.extend(v);
        }
        let g = decode(&bytes).map_err(bad)?;
        if g.header.id != id {
            return Err(bad("game ID"));
        }
        Ok(g)
    }
    fn header(self, t: &RoTxn, id: GameId) -> Result<Header> {
        let v = self
            .header
            .get(t, &key(id))
            .map_err(io)?
            .ok_or(Error::NotFound)?;
        let h = decode_header(v).map_err(bad)?;
        if h.id != id {
            return Err(bad("header ID"));
        }
        Ok(h)
    }
    fn ids(self, t: &RoTxn) -> Result<Vec<GameId>> {
        let mut ids = Vec::new();
        for row in self.header.iter(t).map_err(io)? {
            let (k, _) = row.map_err(io)?;
            if ids.len() >= MAX_GAMES {
                return Err(bad("qualification game limit"));
            }
            ids.push(GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)));
        }
        Ok(ids)
    }
}
pub struct Pinned<'a> {
    tables: Tables,
    tx: &'a RoTxn<'a>,
    sid: SnapshotId,
}
impl Source for Pinned<'_> {
    fn id(&self) -> SnapshotId {
        self.sid
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.tables.game(self.tx, id)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.tables.header(self.tx, id)
    }
}
impl Pinned<'_> {
    pub fn games(&self, c: &Cancel) -> Result<Vec<Game>> {
        self.tables
            .ids(self.tx)?
            .into_iter()
            .map(|id| self.game(id, c))
            .collect()
    }
    pub fn query(&self, q: &Query, c: &Cancel) -> Result<Vec<Row>> {
        if q.position.is_none() {
            let mut rows = Vec::new();
            for id in self.tables.ids(self.tx)? {
                c.check()?;
                let header = self.header(id)?;
                if plybyte_index_lab::header_matches(&header, &q.filter) {
                    rows.push(Row {
                        header,
                        hits: vec![],
                    });
                }
            }
            plybyte_index_lab::order_rows(&mut rows, q.sort);
            return Ok(rows);
        }
        let read = Lmdb {
            table: self.tables.index,
            tx: self.tx,
        };
        DiskIndex::open(&read, self.sid, c)?.query(self, q, c)
    }
    pub fn aggregate(
        &self,
        q: &Query,
        c: &Cancel,
    ) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        let read = Lmdb {
            table: self.tables.index,
            tx: self.tx,
        };
        DiskIndex::open(&read, self.sid, c)?.aggregate(self, q, c)
    }
    pub fn verify(&self, c: &Cancel) -> Result<usize> {
        let read = Lmdb {
            table: self.tables.index,
            tx: self.tx,
        };
        DiskIndex::open_verified(&read, self.sid, c)?;
        let mut n = 0;
        let mut digest = Sha256::new();
        for id in self.tables.ids(self.tx)? {
            let game = self.game(id, c)?;
            projection::validate_game(&game, c)?;
            digest_game(&mut digest, &game)?;
            n += 1;
        }
        let (_, _, expected) = self.tables.state(self.tx)?;
        if <[u8; 32]>::from(digest.finalize()) != expected {
            return Err(bad("game content digest mismatch"));
        }
        for table in [self.tables.moves, self.tables.ann] {
            if table.stat(self.tx).map_err(io)?.entries != n {
                return Err(bad("split table count"));
            }
        }
        Ok(n)
    }
}
pub enum Mutation {
    Insert(Game),
    Replace(Game),
    Delete(GameId),
}
pub struct UnifiedLab {
    env: Env,
    tables: Tables,
    gate: Gate,
    scratch: PathBuf,
}
impl UnifiedLab {
    /// Trusted lab fixtures only. Checksummed files are explicitly rejected
    /// before native open. No arbitrary/untrusted database file parsing claim.
    pub fn open(path: &Path, scratch: &Path, create: Option<[u8; 16]>) -> Result<Self> {
        Self::open_inner(path, scratch, create, false)
    }
    /// The caller exclusively created an empty, correctly configured native
    /// environment, e.g. using official mdb_env_set_pagesize before open.
    pub fn initialize_precreated_empty(
        path: &Path,
        scratch: &Path,
        source: [u8; 16],
    ) -> Result<Self> {
        Self::open_inner(path, scratch, Some(source), true)
    }
    fn open_inner(
        path: &Path,
        scratch: &Path,
        create: Option<[u8; 16]>,
        precreated: bool,
    ) -> Result<Self> {
        if create.is_some() && !precreated {
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path)
                .map_err(io)?;
        } else {
            let mut f = std::fs::File::open(path).map_err(io)?;
            f.seek(SeekFrom::Start(4094)).map_err(io)?;
            let mut marker = [0; 2];
            f.read_exact(&mut marker).map_err(io)?;
            if marker != [0, 0] {
                return Err(bad("checksummed file not qualified"));
            }
        }
        let gate = Gate::new(Limits {
            readers: 16,
            queued_writers: 8,
            max_read_age: Duration::from_secs(5),
            max_retained_growth: 8 * 1024 * 1024,
        })
        .map_err(|e| io(format!("{e:?}")))?;
        // Exclusive generation file ownership by application; no truncation while mapped.
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(MAP_BYTES)
                .max_dbs(8)
                .max_readers(32)
                .flags(EnvFlags::NO_SUB_DIR)
                .open(path)
        }
        .map_err(io)?;
        if env.stat().page_size != 4096 {
            return Err(bad("not a qualified 4 KiB native file"));
        }
        let tables = if let Some(source) = create {
            if env.stat().entries != 0 {
                return Err(bad("precreated database is not empty"));
            }
            let mut t = env.write_txn().map_err(io)?;
            let tables = Tables::create(&env, &mut t)?;
            let sid = SnapshotId {
                source,
                generation: 0,
            };
            rebuild(tables, &mut t, sid, &[], scratch, &Cancel::default())?;
            tables
                .meta
                .put(
                    &mut t,
                    b"state",
                    &meta_bytes(sid, 1, Sha256::digest([]).into()),
                )
                .map_err(io)?;
            t.commit().map_err(io)?;
            tables
        } else {
            let t = env.read_txn().map_err(io)?;
            let tables = Tables::open(&env, &t)?;
            tables.state(&t)?;
            t.commit().map_err(io)?;
            tables
        };
        Ok(Self {
            env,
            tables,
            gate,
            scratch: scratch.into(),
        })
    }
    fn allocated(&self) -> u64 {
        (self.env.info().last_page_number as u64 + 1) * u64::from(self.env.stat().page_size)
    }
    pub fn read<T>(&self, f: impl FnOnce(&Pinned<'_>, &Cancel) -> Result<T>) -> Result<T> {
        // Acquire lease before native transaction, drop native transaction first.
        let mut lease = self
            .gate
            .read(
                SnapshotId {
                    source: [0; 16],
                    generation: 0,
                },
                self.allocated(),
                Instant::now(),
            )
            .map_err(|e| io(format!("{e:?}")))?;
        let t = self.env.read_txn().map_err(io)?;
        let (sid, _, _) = self.tables.state(&t)?;
        lease.snapshot = sid;
        let cancel = lease.cancellation();
        let result = f(
            &Pinned {
                tables: self.tables,
                tx: &t,
                sid,
            },
            &cancel,
        );
        lease.check(Instant::now()).map_err(|_| Error::Cancelled)?;
        drop(t);
        drop(lease);
        result
    }
    pub fn apply(
        &self,
        expected: SnapshotId,
        changes: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<(SnapshotId, Vec<GameId>)> {
        if changes.is_empty() || changes.len() > MAX_GAMES {
            return Err(Error::Invalid("batch size".into()));
        }
        let ticket = self.gate.enqueue().map_err(|e| io(format!("{e:?}")))?;
        // Rebuild is intentionally conservative; reserve the full map. Native
        // write lock is still authoritative, including other processes.
        ticket
            .try_start(self.allocated(), MAP_BYTES as u64, Instant::now())
            .map_err(|e| io(format!("{e:?}")))?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, mut next, _) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let mut inserted = Vec::new();
        for change in changes {
            cancel.check()?;
            let mut g = match change {
                Mutation::Insert(mut g) => {
                    g.header.id = GameId(next);
                    next = next
                        .checked_add(1)
                        .ok_or_else(|| Error::Invalid("ID exhaustion".into()))?;
                    inserted.push(g.header.id);
                    g
                }
                Mutation::Replace(g) => {
                    self.tables.header(&t, g.header.id)?;
                    g
                }
                Mutation::Delete(id) => {
                    self.tables.header(&t, id)?;
                    for table in [self.tables.header, self.tables.moves, self.tables.ann] {
                        if !table.delete(&mut t, &key(id)).map_err(io)? {
                            return Err(bad("missing split record"));
                        }
                    }
                    continue;
                }
            };
            projection::validate_game(&g, cancel)?;
            let id = key(g.header.id);
            let parts = split_game(&g)?;
            // Only change the record components whose bytes differ.
            for (table, part) in [self.tables.header, self.tables.moves, self.tables.ann]
                .into_iter()
                .zip(parts)
            {
                if table.get(&t, &id).map_err(io)? != Some(part.as_slice()) {
                    table.put(&mut t, &id, &part).map_err(io)?;
                }
            }
            // Do not retain decoded bodies across mutations.
            g.line.moves.clear();
        }
        let mut games = Vec::new();
        let mut bytes = 0usize;
        let mut digest = Sha256::new();
        for id in self.tables.ids(&t)? {
            cancel.check()?;
            let g = self.tables.game(&t, id)?;
            bytes = bytes.saturating_add(encode(&g).map_err(io)?.len());
            if bytes > MAX_PAYLOAD {
                return Err(Error::Invalid("qualification payload limit".into()));
            }
            digest_game(&mut digest, &g)?;
            games.push(g);
        }
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("generation exhaustion".into()))?;
        rebuild(self.tables, &mut t, sid, &games, &self.scratch, cancel)?;
        self.tables
            .meta
            .put(
                &mut t,
                b"state",
                &meta_bytes(sid, next, digest.finalize().into()),
            )
            .map_err(io)?;
        cancel.check()?;
        t.commit().map_err(io)?;
        drop(ticket);
        Ok((sid, inserted))
    }
    pub fn close(self) {
        self.env.prepare_for_closing().wait();
    }
}
fn digest_game(d: &mut Sha256, g: &Game) -> Result<()> {
    let bytes = encode(g).map_err(io)?;
    d.update((bytes.len() as u64).to_le_bytes());
    d.update(bytes);
    Ok(())
}
fn rebuild(
    tables: Tables,
    t: &mut RwTxn,
    sid: SnapshotId,
    games: &[Game],
    scratch: &Path,
    c: &Cancel,
) -> Result<()> {
    tables.index.clear(t).map_err(io)?;
    build_disk_hybrid_with_options(
        sid,
        games.iter().cloned(),
        scratch,
        BuildLimits {
            max_scratch_bytes: 32 * 1024 * 1024,
            max_partition_records: 200_000,
        },
        DiskBuildOptions {
            partitions: 64,
            fingerprint_bits: 48,
            singleton_page_entries: 128,
        },
        c,
        |k, v| tables.index.put(t, k, v).map_err(io),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_atomic_split_records_and_pinned_scope() {
        let root =
            plybyte_index_lab::create_scratch_dir(&std::env::temp_dir(), "unified-api").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let path = root.join("fixture.pbtest");
        let db = UnifiedLab::open(&path, &root, Some([5; 16])).unwrap();
        let initial = db
            .read(|p, c| {
                assert_eq!(p.verify(c)?, 0);
                Ok(p.id())
            })
            .unwrap();
        let mut games = plybyte_conformance::fixtures::semantic_games().unwrap();
        let (sid, ids) = db
            .apply(
                initial,
                games.iter().cloned().map(Mutation::Insert).collect(),
                &Cancel::default(),
            )
            .unwrap();
        for (g, id) in games.iter_mut().zip(ids) {
            g.header.id = id;
        }
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(p.games(c)?, games);
            assert_eq!(p.verify(c)?, games.len());
            for q in plybyte_conformance::suite::standard_queries()
                .into_iter()
                .chain(
                    plybyte_conformance::workload::professional_opening_queries(
                        &games.iter().collect::<Vec<_>>(),
                    )
                    .into_iter()
                    .map(|(_, q)| q),
                )
            {
                let expected = plybyte_conformance::query(&games, &q, c)?;
                assert_eq!(p.query(&q, c)?, expected);
                if q.position.is_some() {
                    assert_eq!(
                        p.aggregate(&q, c)?,
                        plybyte_conformance::aggregate(&expected)
                    );
                }
            }
            // The native reader is actually pinned; full-map write reservation
            // refuses a concurrent rebuild in this owner before native admission.
            assert!(db
                .apply(sid, vec![Mutation::Delete(games[0].header.id)], c)
                .is_err());
            assert_eq!(p.games(c)?, games);
            Ok(())
        })
        .unwrap();
        let mut changed = games[0].clone();
        changed.header.event.name = Some("edited Ω".into());
        changed.line.initial_comments.push("annotation edit".into());
        assert!(db
            .apply(
                sid,
                vec![
                    Mutation::Replace(changed.clone()),
                    Mutation::Delete(GameId(u64::MAX))
                ],
                &Cancel::default()
            )
            .is_err());
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(p.games(c)?, games);
            Ok(())
        })
        .unwrap();
        let (sid2, _) = db
            .apply(
                sid,
                vec![
                    Mutation::Replace(changed.clone()),
                    Mutation::Delete(games[1].header.id),
                ],
                &Cancel::default(),
            )
            .unwrap();
        assert!(db
            .apply(
                sid,
                vec![Mutation::Delete(changed.header.id)],
                &Cancel::default()
            )
            .is_err());
        games[0] = changed;
        games.remove(1);
        db.close();
        for _ in 0..3 {
            let db = UnifiedLab::open(&path, &root, None).unwrap();
            db.read(|p, c| {
                assert_eq!(p.id(), sid2);
                assert_eq!(p.games(c)?, games);
                assert_eq!(p.verify(c)?, games.len());
                Ok(())
            })
            .unwrap();
            db.close();
        }
    }
}
