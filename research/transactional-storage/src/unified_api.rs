//! Single-native-environment qualification API, using incremental P3 posting deltas.
//! Experimental exact-key adaptive layout; no stable physical format.
//! No mapped bytes, cursor or transaction can leave the scoped reader.
use crate::{
    decode, decode_header, encode,
    runtime_guard::{Gate, Limits},
};
use heed::{
    types::Bytes, CompactionOption, Database as Kv, Env, EnvFlags, EnvOpenOptions, RoTxn, RwTxn,
};
use plybyte_core::*;
use plybyte_index_lab::{
    advanced::{records::CompiledMetadata, CompiledFragment, FragmentSummary, Work},
    disk::{mutable, DiskRead, RecordVisitor},
    disk_readers::Lmdb,
    Source,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::{Duration, Instant},
};
type Table = Kv<Bytes, Bytes>;
const MAP_BYTES: usize = 64 * 1024 * 1024;
const MAX_BATCH: usize = 2048;
const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const SCHEMA: &[u8] = b"P0LAB03\x00checksum-off-4k-fp48-fragment1";
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
fn bad(e: impl std::fmt::Display) -> Error {
    Error::Corrupt(e.to_string())
}
fn key(id: GameId) -> [u8; 8] {
    id.0.to_be_bytes()
}
fn meta_bytes(sid: SnapshotId, next: u64, digest: [u8; 32], index_digest: [u8; 32]) -> Vec<u8> {
    let mut b = SCHEMA.to_vec();
    b.extend(sid.source);
    b.extend(sid.generation.to_le_bytes());
    b.extend(next.to_le_bytes());
    b.extend(digest);
    b.extend(index_digest);
    b
}
fn parse_meta(b: &[u8]) -> Result<(SnapshotId, u64, [u8; 32], [u8; 32])> {
    if b.len() != SCHEMA.len() + 96 || !b.starts_with(SCHEMA) {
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
        b[64..96].try_into().unwrap(),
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
    secondary: Table,
    summary: Table,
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
            secondary: table("secondary")?,
            summary: table("fragment-summary")?,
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
            secondary: table("secondary")?,
            summary: table("fragment-summary")?,
        })
    }
    fn state(self, t: &RoTxn) -> Result<(SnapshotId, u64, [u8; 32], [u8; 32])> {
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
    // Mainline fragment/ending replay never needs the sparse annotation
    // payload. Variations currently share the annotation representation and
    // therefore still use full decode. Both execution plans share this path.
    fn mainline(self, t: &RoTxn, h: Header) -> Result<Game> {
        use bincode::Options;
        let b = self
            .moves
            .get(t, &key(h.id))
            .map_err(io)?
            .ok_or_else(|| bad("missing moves"))?;
        if b.len() > MAX_PAYLOAD {
            return Err(bad("moves limit"));
        }
        let (start, words): (Start, Vec<MoveWord>) = bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(MAX_PAYLOAD as u64)
            .reject_trailing_bytes()
            .deserialize(b)
            .map_err(bad)?;
        if words.len() != h.mainline_plies as usize {
            return Err(bad("mainline ply count"));
        }
        let line = Line {
            initial_comments: vec![],
            moves: words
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
                .collect(),
        };
        Ok(Game {
            header: h,
            start,
            line,
        })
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

            ids.push(GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)));
        }
        Ok(ids)
    }
}
/// Hash independent logical records, domain-separated by table. XOR permits
/// incremental replacement without rescanning the database. Integrity check,
/// not authentication against a writer who can change the state record.
fn xor_record(d: &mut [u8; 32], domain: u8, k: &[u8], v: &[u8]) {
    let mut h = Sha256::new();
    h.update([domain]);
    h.update((k.len() as u64).to_le_bytes());
    h.update(k);
    h.update((v.len() as u64).to_le_bytes());
    h.update(v);
    for (a, b) in d.iter_mut().zip(h.finalize()) {
        *a ^= b;
    }
}
struct Writer<'a, 'env> {
    tables: Tables,
    t: &'a mut RwTxn<'env>,
    digest: &'a mut [u8; 32],
}
impl DiskRead for Writer<'_, '_> {
    fn get(&self, k: &[u8], max: usize) -> Result<Option<Vec<u8>>> {
        Lmdb {
            table: self.tables.index,
            tx: self.t,
        }
        .get(k, max)
    }
    fn scan(&self, a: &[u8], b: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
        Lmdb {
            table: self.tables.index,
            tx: self.t,
        }
        .scan(a, b, visit)
    }
    fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
        Lmdb {
            table: self.tables.index,
            tx: self.t,
        }
        .scan_all(visit)
    }
}
impl mutable::Write for Writer<'_, '_> {
    fn put(&mut self, k: &[u8], v: &[u8]) -> Result<()> {
        if let Some(old) = self.tables.index.get(self.t, k).map_err(io)? {
            xor_record(self.digest, 1, k, old);
        }
        xor_record(self.digest, 1, k, v);
        self.tables.index.put(self.t, k, v).map_err(io)
    }
    fn remove(&mut self, k: &[u8]) -> Result<()> {
        let old = self
            .tables
            .index
            .get(self.t, k)
            .map_err(io)?
            .ok_or_else(|| bad("missing index deletion"))?;
        xor_record(self.digest, 1, k, old);
        if !self.tables.index.delete(self.t, k).map_err(io)? {
            return Err(bad("missing index deletion"));
        }
        Ok(())
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.tables.header(self.t, id)
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.tables.game(self.t, id)
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct MutationStats {
    pub changed_games: u64,
    pub header_writes: u64,
    pub move_writes: u64,
    pub annotation_writes: u64,
    pub secondary_writes: u64,
    pub summary_builds: u64,
    pub summary_writes: u64,
    pub index: mutable::EditStats,
}
impl MutationStats {
    fn add(&mut self, s: mutable::EditStats) {
        self.index.positions_changed += s.positions_changed;
        self.index.posting_writes += s.posting_writes;
        self.index.aggregate_writes += s.aggregate_writes;
        self.index.promotions += s.promotions;
        self.index.demotions += s.demotions;
    }
}
#[derive(Debug, Default, Clone, Copy)]
pub struct FragmentDiagnostics {
    pub candidates: u64,
    pub headers: u64,
    pub summaries: u64,
    pub bodies: u64,
    pub matches: u64,
    pub work: Work,
}
pub struct Pinned<'a> {
    tables: Tables,
    tx: &'a RoTxn<'a>,
    sid: SnapshotId,
    summaries: bool,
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
    fn candidates(
        &self,
        q: &Query,
        c: &Cancel,
    ) -> Result<Option<std::collections::BTreeSet<GameId>>> {
        use std::ops::Bound;
        crate::metadata_index::candidates_from(
            &mut |lo, hi| {
                let mut out = Vec::new();
                for row in self
                    .tables
                    .secondary
                    .range(self.tx, &(Bound::Included(lo), Bound::Excluded(hi)))?
                {
                    c.check()?;
                    let (k, _) = row?;
                    out.push(crate::metadata_index::key_id(k)?);
                }
                Ok(out)
            },
            &q.filter,
        )
        .map_err(io)
    }
    fn scan_ids(
        &self,
        q: &Query,
        allowed: Option<&std::collections::BTreeSet<GameId>>,
    ) -> Result<Vec<GameId>> {
        if matches!(
            q.position.as_ref().map(|p| &p.position),
            Some(Position::Exact(_))
        ) {
            return Ok(vec![]);
        }
        match allowed {
            Some(a) => Ok(a.iter().copied().collect()),
            None => self.tables.ids(self.tx),
        }
    }
    pub fn query(&self, q: &Query, c: &Cancel) -> Result<Vec<Row>> {
        let allowed = self.candidates(q, c)?;
        let ids = self.scan_ids(q, allowed.as_ref())?;
        mutable::query(
            &Lmdb {
                table: self.tables.index,
                tx: self.tx,
            },
            self,
            q,
            ids,
            allowed.as_ref(),
            c,
        )
    }
    pub fn page(&self, q: &Query, p: &PageRequest, c: &Cancel) -> Result<Page> {
        let allowed = self.candidates(q, c)?;
        let ids = self.scan_ids(q, allowed.as_ref())?;
        mutable::page_bits(
            &Lmdb {
                table: self.tables.index,
                tx: self.tx,
            },
            self,
            q,
            p,
            ids,
            allowed.as_ref(),
            mutable::DEFAULT_BITS,
            c,
        )
    }
    pub fn aggregate(
        &self,
        q: &Query,
        c: &Cancel,
    ) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        let allowed = self.candidates(q, c)?;
        let ids = self.scan_ids(q, allowed.as_ref())?;
        mutable::aggregate(
            &Lmdb {
                table: self.tables.index,
                tx: self.tx,
            },
            self,
            q,
            ids,
            allowed.as_ref(),
            c,
        )
    }
    /// Experimental native fragment path. Existing exact paths are untouched.
    /// This fixture source explicitly contains live games only. Other record
    /// kinds and native-only metadata require the typed record-aware importer.
    pub fn fragment_visit(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        endings: &[plybyte_index_lab::advanced::records::Ending],
        occurrences: Occurrences,
        prune: bool,
        c: &Cancel,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        if prune && !self.summaries {
            return Err(Error::Unsupported("fragment summaries not built"));
        }
        let ending = CompiledMetadata::new(plybyte_index_lab::advanced::records::Criteria {
            endings: endings.to_vec(),
            ..Default::default()
        })?;
        let q = Query {
            filter: filter.clone(),
            position: None,
            sort: Sort::Id,
        };
        let allowed = self.candidates(&q, c)?;
        let mut d = FragmentDiagnostics::default();
        let mut run = |id| -> Result<()> {
            c.check()?;
            d.candidates += 1;
            let h = self.header(id)?;
            d.headers += 1;
            if !plybyte_conformance::filter(&h, filter) {
                return Ok(());
            }
            if prune {
                let bytes = self
                    .tables
                    .summary
                    .get(self.tx, &key(id))
                    .map_err(io)?
                    .ok_or_else(|| bad("missing fragment summary"))?;
                d.summaries += 1;
                if !FragmentSummary::decode(bytes)?.may_match(fragment) {
                    return Ok(());
                }
            }
            let g = if fragment.scope() == Scope::Mainline {
                self.tables.mainline(self.tx, h)?
            } else {
                self.game(id, c)?
            };
            d.bodies += 1;
            let mut hits = Vec::new();
            fragment.visit_hits(&g, occurrences, c, &mut d.work, |h| {
                hits.push(h);
                Ok(())
            })?;
            if !hits.is_empty() && ending.ending_matches(&g, c)? {
                d.matches += 1;
                visit(id, hits)?;
            }
            Ok(())
        };
        if let Some(ids) = allowed {
            for id in ids {
                run(id)?;
            }
        } else {
            for row in self.tables.header.iter(self.tx).map_err(io)? {
                let (k, _) = row.map_err(io)?;
                run(GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)))?;
            }
        }
        c.check()?;
        Ok(d)
    }
    pub fn summary_bytes(&self) -> Result<u64> {
        Ok(
            self.tables.summary.stat(self.tx).map_err(io)?.entries as u64
                * FragmentSummary::BYTES as u64,
        )
    }
    pub fn duplicates(&self, g: &Game, c: &Cancel) -> Result<Vec<GameId>> {
        use std::ops::Bound;
        let mut normalized = g.clone();
        normalized.header.id = GameId(0);
        let prefix =
            crate::metadata_index::duplicate_prefix(&encode(g).map_err(io)?).map_err(io)?;
        let mut hi = prefix.clone();
        while let Some(b) = hi.pop() {
            if b != 255 {
                hi.push(b + 1);
                break;
            }
        }
        let mut out = Vec::new();
        for row in self
            .tables
            .secondary
            .range(
                self.tx,
                &(
                    Bound::Included(prefix.as_slice()),
                    Bound::Excluded(hi.as_slice()),
                ),
            )
            .map_err(io)?
        {
            c.check()?;
            let (k, _) = row.map_err(io)?;
            let id = crate::metadata_index::key_id(k).map_err(io)?;
            let mut candidate = self.game(id, c)?;
            candidate.header.id = GameId(0);
            if candidate == normalized {
                out.push(id);
            }
        }
        Ok(out)
    }
    pub fn verify(&self, c: &Cancel) -> Result<usize> {
        let mut n = 0;
        let mut digest = [0u8; 32];
        for id in self.tables.ids(self.tx)? {
            c.check()?;
            let g = self.game(id, c)?;
            projection::validate_game(&g, c)?;
            if self.summaries {
                let expected = FragmentSummary::build(&g, c)?.encode();
                if self.tables.summary.get(self.tx, &key(id)).map_err(io)?
                    != Some(expected.as_slice())
                {
                    return Err(bad("fragment summary semantic mismatch"));
                }
            }
            let encoded = encode(&g).map_err(io)?;
            xor_record(&mut digest, 0, &key(id), &encoded);
            n += 1;
        }
        let (_, _, expected, expected_index) = self.tables.state(self.tx)?;
        if digest != expected {
            return Err(bad("game content digest mismatch"));
        }
        let mut index_digest = [0u8; 32];
        for (domain, table) in [
            (1, self.tables.index),
            (2, self.tables.secondary),
            (3, self.tables.summary),
        ] {
            for row in table.iter(self.tx).map_err(io)? {
                c.check()?;
                let (k, v) = row.map_err(io)?;
                xor_record(&mut index_digest, domain, k, v);
            }
        }
        if index_digest != expected_index {
            return Err(bad("index content digest mismatch"));
        }
        for table in [self.tables.moves, self.tables.ann] {
            if table.stat(self.tx).map_err(io)?.entries != n {
                return Err(bad("split table count"));
            }
        }
        if self.tables.summary.stat(self.tx).map_err(io)?.entries
            != if self.summaries { n } else { 0 }
        {
            return Err(bad("fragment summary count"));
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
    map_bytes: usize,
    read_only: bool,
    summaries: bool,
}
impl UnifiedLab {
    /// Trusted lab fixtures only. Checksummed files are explicitly rejected
    /// before native open. No arbitrary/untrusted database file parsing claim.
    pub fn open(path: &Path, scratch: &Path, create: Option<[u8; 16]>) -> Result<Self> {
        Self::open_inner(path, scratch, create, false, MAP_BYTES, false, true)
    }
    /// The caller exclusively created an empty, correctly configured native
    /// environment, e.g. using official mdb_env_set_pagesize before open.
    pub fn initialize_precreated_empty(
        path: &Path,
        scratch: &Path,
        source: [u8; 16],
    ) -> Result<Self> {
        Self::open_inner(path, scratch, Some(source), true, MAP_BYTES, false, true)
    }
    pub fn open_with_map(
        path: &Path,
        scratch: &Path,
        create: Option<[u8; 16]>,
        map_bytes: usize,
    ) -> Result<Self> {
        Self::open_inner(path, scratch, create, false, map_bytes, false, true)
    }
    /// Native read-only access to an existing, trusted qualification image.
    /// A writable lock-file directory is still required.
    pub fn open_readonly(path: &Path, scratch: &Path, map_bytes: usize) -> Result<Self> {
        Self::open_inner(path, scratch, None, false, map_bytes, true, true)
    }
    /// Explicit A/B physical baseline: create with or without summary records.
    pub fn create_profile(
        path: &Path,
        scratch: &Path,
        source: [u8; 16],
        map_bytes: usize,
        summaries: bool,
    ) -> Result<Self> {
        Self::open_inner(
            path,
            scratch,
            Some(source),
            false,
            map_bytes,
            false,
            summaries,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn open_inner(
        path: &Path,
        _scratch: &Path,
        create: Option<[u8; 16]>,
        precreated: bool,
        map_bytes: usize,
        read_only: bool,
        summaries_on_create: bool,
    ) -> Result<Self> {
        if read_only && create.is_some() {
            return Err(Error::ReadOnly);
        }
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
            max_retained_growth: 64 * 1024 * 1024,
        })
        .map_err(|e| io(format!("{e:?}")))?;
        // Exclusive generation file ownership by application; no truncation while mapped.
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(map_bytes)
                .max_dbs(8)
                .max_readers(32)
                .flags(
                    EnvFlags::NO_SUB_DIR
                        | if read_only {
                            EnvFlags::READ_ONLY
                        } else {
                            EnvFlags::empty()
                        },
                )
                .open(path)
        }
        .map_err(io)?;
        if env.stat().page_size != 4096 {
            return Err(bad("not a qualified 4 KiB native file"));
        }
        let (tables, summaries) = if let Some(source) = create {
            if env.stat().entries != 0 {
                return Err(bad("precreated database is not empty"));
            }
            let mut t = env.write_txn().map_err(io)?;
            let tables = Tables::create(&env, &mut t)?;
            let sid = SnapshotId {
                source,
                generation: 0,
            };
            tables
                .meta
                .put(&mut t, b"state", &meta_bytes(sid, 1, [0; 32], [0; 32]))
                .map_err(io)?;
            tables
                .meta
                .put(&mut t, b"summary-mode", &[u8::from(summaries_on_create)])
                .map_err(io)?;
            t.commit().map_err(io)?;
            (tables, summaries_on_create)
        } else {
            let t = env.read_txn().map_err(io)?;
            let tables = Tables::open(&env, &t)?;
            tables.state(&t)?;
            let summaries = match tables.meta.get(&t, b"summary-mode").map_err(io)? {
                Some([0]) => false,
                Some([1]) => true,
                _ => return Err(bad("summary mode")),
            };
            t.commit().map_err(io)?;
            (tables, summaries)
        };
        Ok(Self {
            env,
            tables,
            gate,
            map_bytes,
            read_only,
            summaries,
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
        let (sid, _, _, _) = self.tables.state(&t)?;
        lease.snapshot = sid;
        let cancel = lease.cancellation();
        let result = f(
            &Pinned {
                tables: self.tables,
                tx: &t,
                sid,
                summaries: self.summaries,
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
        let (sid, ids, _) = self.apply_measured(expected, changes, cancel)?;
        Ok((sid, ids))
    }
    /// Counts actual changed logical records. Native page writes are separate.
    pub fn apply_measured(
        &self,
        expected: SnapshotId,
        changes: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<(SnapshotId, Vec<GameId>, MutationStats)> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        cancel.check()?;
        if changes.is_empty() || changes.len() > MAX_BATCH {
            return Err(Error::Invalid("batch size".into()));
        }
        let ticket = self.gate.enqueue().map_err(|e| io(format!("{e:?}")))?;
        // Admission estimate, not a hard native page bound. LMDB enforces map size.
        // Large imports cannot retain old snapshots through this gate.
        let reserve = (changes.len() as u64)
            .saturating_mul(4 * 1024 * 1024)
            .min(self.map_bytes as u64);
        ticket
            .try_start(self.allocated(), reserve, Instant::now())
            .map_err(|e| io(format!("{e:?}")))?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, mut next, mut digest, mut index_digest) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let mut inserted = Vec::new();
        let mut stats = MutationStats::default();
        for change in changes {
            cancel.check()?;
            let (old, new) = match change {
                Mutation::Insert(mut g) => {
                    g.header.id = GameId(next);
                    next = next
                        .checked_add(1)
                        .ok_or_else(|| Error::Invalid("ID exhaustion".into()))?;
                    inserted.push(g.header.id);
                    (None, Some(g))
                }
                Mutation::Replace(g) => (Some(self.tables.game(&t, g.header.id)?), Some(g)),
                Mutation::Delete(id) => (Some(self.tables.game(&t, id)?), None),
            };
            if old == new {
                continue;
            }
            let id = old.as_ref().or(new.as_ref()).unwrap().header.id;
            let k = key(id);
            if let Some(g) = &new {
                projection::validate_game(g, cancel)?;
            }
            let old_encoded = old.as_ref().map(encode).transpose().map_err(io)?;
            let new_encoded = new.as_ref().map(encode).transpose().map_err(io)?;
            let old_meta =
                crate::metadata_index::metadata_keys(id, old_encoded.as_deref()).map_err(io)?;
            let new_meta =
                crate::metadata_index::metadata_keys(id, new_encoded.as_deref()).map_err(io)?;
            for k in old_meta.difference(&new_meta) {
                if !self.tables.secondary.delete(&mut t, k).map_err(io)? {
                    return Err(bad("missing secondary deletion"));
                }
                xor_record(&mut index_digest, 2, k, b"");
                stats.secondary_writes += 1;
            }
            for k in new_meta.difference(&old_meta) {
                if self.tables.secondary.get(&t, k).map_err(io)?.is_some() {
                    return Err(bad("duplicate secondary key"));
                }
                self.tables.secondary.put(&mut t, k, b"").map_err(io)?;
                xor_record(&mut index_digest, 2, k, b"");
                stats.secondary_writes += 1;
            }
            if let Some(g) = &new {
                let parts = split_game(g)?;
                for (i, (table, part)) in [self.tables.header, self.tables.moves, self.tables.ann]
                    .into_iter()
                    .zip(parts)
                    .enumerate()
                {
                    if table.get(&t, &k).map_err(io)? != Some(part.as_slice()) {
                        table.put(&mut t, &k, &part).map_err(io)?;
                        match i {
                            0 => stats.header_writes += 1,
                            1 => stats.move_writes += 1,
                            _ => stats.annotation_writes += 1,
                        }
                    }
                }
            } else {
                for table in [self.tables.header, self.tables.moves, self.tables.ann] {
                    if !table.delete(&mut t, &k).map_err(io)? {
                        return Err(bad("missing split record"));
                    }
                }
                stats.header_writes += 1;
                stats.move_writes += 1;
                stats.annotation_writes += 1;
            }
            if let Some(b) = old_encoded {
                xor_record(&mut digest, 0, &k, &b);
            }
            if let Some(b) = new_encoded {
                xor_record(&mut digest, 0, &k, &b);
            }
            // Reuse exactly the tree comparison used by the existing posting
            // update. Summary records and their seal share the native write txn.
            if self.summaries
                && !old.as_ref().zip(new.as_ref()).is_some_and(|(a, b)| {
                    a.start == b.start && mutable::same_line(&a.line, &b.line)
                })
            {
                let previous = self
                    .tables
                    .summary
                    .get(&t, &k)
                    .map_err(io)?
                    .map(|v| v.to_vec());
                if previous.is_some() != old.is_some() {
                    return Err(bad("summary mutation membership"));
                }
                let replacement = new
                    .as_ref()
                    .map(|g| FragmentSummary::build(g, cancel).map(|x| x.encode()))
                    .transpose()?;
                stats.summary_builds += u64::from(replacement.is_some());
                if previous.as_deref() != replacement.as_ref().map(|b| b.as_slice()) {
                    if let Some(v) = previous {
                        xor_record(&mut index_digest, 3, &k, &v);
                    }
                    if let Some(v) = replacement {
                        self.tables.summary.put(&mut t, &k, &v).map_err(io)?;
                        xor_record(&mut index_digest, 3, &k, &v);
                    } else if !self.tables.summary.delete(&mut t, &k).map_err(io)? {
                        return Err(bad("summary delete"));
                    }
                    stats.summary_writes += 1;
                }
            }
            stats.add(mutable::apply(
                &mut Writer {
                    tables: self.tables,
                    t: &mut t,
                    digest: &mut index_digest,
                },
                old.as_ref(),
                new.as_ref(),
                cancel,
            )?);
            stats.changed_games += 1;
        }
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("generation exhaustion".into()))?;
        self.tables
            .meta
            .put(
                &mut t,
                b"state",
                &meta_bytes(sid, next, digest, index_digest),
            )
            .map_err(io)?;
        cancel.check()?;
        t.commit().map_err(io)?;
        drop(ticket);
        Ok((sid, inserted, stats))
    }
    /// Copy a consistent native snapshot into an exclusively created file.
    /// The caller must verify the output before publishing it. Never overwrite
    /// an existing or potentially mapped image.
    pub fn compact_copy(&self, destination: &Path) -> Result<u64> {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(destination)
            .map_err(io)?;
        let result = self
            .env
            .copy_to_file(&mut file, CompactionOption::Enabled)
            .map_err(io)
            .and_then(|()| {
                file.sync_all().map_err(io)?;
                Ok(file.metadata().map_err(io)?.len())
            });
        drop(file);
        if result.is_err() {
            let _ = std::fs::remove_file(destination);
        }
        result
    }
    pub fn physical_bytes(&self) -> u64 {
        self.allocated()
    }
    pub fn close(self) {
        self.env.prepare_for_closing().wait();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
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
            // Native reader remains pinned for the entire query scope.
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
        let copy = root.join("compacted.pbtest");
        assert!(db.compact_copy(&copy).unwrap() > 0);
        assert!(db.compact_copy(&copy).is_err());
        let sealed = UnifiedLab::open_readonly(&copy, &root, MAP_BYTES).unwrap();
        sealed
            .read(|p, c| {
                assert_eq!(p.id(), sid2);
                assert_eq!(p.games(c)?, games);
                assert_eq!(p.verify(c)?, games.len());
                Ok(())
            })
            .unwrap();
        assert!(matches!(
            sealed.apply(
                sid2,
                vec![Mutation::Delete(games[0].header.id)],
                &Cancel::default()
            ),
            Err(Error::ReadOnly)
        ));
        sealed.close();
        let cancel = Cancel::default();
        cancel.cancel();
        assert!(matches!(
            db.apply(sid2, vec![Mutation::Delete(games[0].header.id)], &cancel),
            Err(Error::Cancelled)
        ));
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

    #[test]
    fn native_fragment_summary_transaction_and_direct_scan() {
        use plybyte_index_lab::advanced::{parse_fragment, FragmentQuery};
        let root = plybyte_index_lab::create_scratch_dir(&std::env::temp_dir(), "native-fragment")
            .unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::create_profile(&root.join("data"), &root, [13; 16], MAP_BYTES, true)
            .unwrap();
        let c = Cancel::default();
        let mut g = plybyte_conformance::sample_game();
        let initial = db.read(|p, _| Ok(p.id())).unwrap();
        let (sid, ids, stats) = db
            .apply_measured(initial, vec![Mutation::Insert(g.clone())], &c)
            .unwrap();
        g.header.id = ids[0];
        assert_eq!(stats.summary_builds, 1);
        assert_eq!(stats.summary_writes, 1);
        let f = CompiledFragment::new(FragmentQuery {
            look_for: parse_fragment("Pe2").unwrap(),
            last: 1,
            scope: Scope::AllVariations,
            ..Default::default()
        })
        .unwrap();
        let read = |p: &Pinned<'_>, c: &Cancel, prune| -> Result<Vec<Hit>> {
            let mut hits = vec![];
            p.fragment_visit(&f, &Filter::All, &[], Occurrences::All, prune, c, |_, v| {
                hits.extend(v);
                Ok(())
            })?;
            Ok(hits)
        };
        let mut expected = vec![];
        f.visit_hits(&g, Occurrences::All, &c, &mut Work::default(), |h| {
            expected.push(h);
            Ok(())
        })
        .unwrap();
        assert!(!expected.is_empty());
        db.read(|p, c| {
            assert_eq!(read(p, c, false)?, expected);
            assert_eq!(read(p, c, true)?, expected);
            assert_eq!(p.summary_bytes()?, 217);
            Ok(())
        })
        .unwrap();
        let mut annotation = g.clone();
        annotation.line.initial_comments.push("unrelated".into());
        let (sid, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(annotation.clone())], &c)
            .unwrap();
        assert_eq!(
            (
                stats.summary_builds,
                stats.summary_writes,
                stats.move_writes
            ),
            (0, 0, 0)
        );
        let mut changed = annotation.clone();
        changed.line.moves.clear();
        changed.header.mainline_plies = 0;
        assert!(db
            .apply(
                sid,
                vec![
                    Mutation::Replace(changed.clone()),
                    Mutation::Delete(GameId(u64::MAX))
                ],
                &c
            )
            .is_err());
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(read(p, c, true)?, expected);
            assert_eq!(p.verify(c)?, 1);
            Ok(())
        })
        .unwrap();
        // Keep a real old native read transaction alive while a writer commits.
        let old = db.env.read_txn().unwrap();
        let (next, _, stats) = std::thread::scope(|scope| {
            scope
                .spawn(|| db.apply_measured(sid, vec![Mutation::Replace(changed)], &c))
                .join()
                .unwrap()
        })
        .unwrap();
        assert_eq!(stats.summary_builds, 1);
        assert_eq!(stats.summary_writes, 1);
        let pin = Pinned {
            tables: db.tables,
            tx: &old,
            sid,
            summaries: true,
        };
        assert_eq!(read(&pin, &c, true).unwrap(), expected);
        drop(old);
        db.read(|p, c| {
            assert_eq!(p.id(), next);
            assert_eq!(read(p, c, true)?, read(p, c, false)?);
            assert_eq!(p.verify(c)?, 1);
            Ok(())
        })
        .unwrap();
        let compact = root.join("compact");
        db.compact_copy(&compact).unwrap();
        let ro = UnifiedLab::open_readonly(&compact, &root, MAP_BYTES).unwrap();
        ro.read(|p, c| {
            assert_eq!(p.verify(c)?, 1);
            assert_eq!(read(p, c, true)?, read(p, c, false)?);
            Ok(())
        })
        .unwrap();
        ro.close();
        let (_, _, stats) = db
            .apply_measured(next, vec![Mutation::Delete(g.header.id)], &c)
            .unwrap();
        assert_eq!((stats.summary_builds, stats.summary_writes), (0, 1));
        db.read(|p, c| {
            assert_eq!(p.verify(c)?, 0);
            assert_eq!(p.summary_bytes()?, 0);
            Ok(())
        })
        .unwrap();
        db.close();
    }

    #[test]
    fn incremental_mutations_and_common_position_transitions() {
        let root =
            plybyte_index_lab::create_scratch_dir(&std::env::temp_dir(), "mutable-native").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let path = root.join("db");
        let db = UnifiedLab::open(&path, &root, Some([9; 16])).unwrap();
        let c = Cancel::default();
        let mut base = plybyte_conformance::sample_game();
        base.header.white_elo = Some(2100);
        base.header.black_elo = Some(2200);
        let mut sid = db.read(|p, _| Ok(p.id())).unwrap();
        let mut games = Vec::new();
        let q = Query {
            filter: Filter::All,
            position: Some(PositionQuery {
                position: Position::Exact(base.start.clone()),
                scope: Scope::AllVariations,
                occurrences: Occurrences::All,
            }),
            sort: Sort::Id,
        };
        let check = |db: &UnifiedLab, games: &[Game], sid: SnapshotId| {
            db.read(|p, c| {
                assert_eq!(p.id(), sid);
                let rows = plybyte_conformance::query(games, &q, c)?;
                assert_eq!(p.query(&q, c)?, rows);
                let mut actual = Vec::new();
                let mut after = None;
                loop {
                    let page = p.page(
                        &q,
                        &PageRequest {
                            limit: 17,
                            after,
                            exact_total: true,
                        },
                        c,
                    )?;
                    assert_eq!(page.exact_total, Some(rows.len() as u64));
                    actual.extend(page.rows);
                    after = page.next;
                    if after.is_none() {
                        break;
                    }
                }
                assert_eq!(actual, rows);

                assert_eq!(p.aggregate(&q, c)?, plybyte_conformance::aggregate(&rows));
                assert_eq!(p.verify(c)?, games.len());
                Ok(())
            })
            .unwrap();
        };
        for i in 0..145 {
            let (next, ids, stats) = db
                .apply_measured(sid, vec![Mutation::Insert(base.clone())], &c)
                .unwrap();
            sid = next;
            let mut g = base.clone();
            g.header.id = ids[0];
            games.push(g);
            if i == 8 {
                assert!(stats.index.promotions > 0);
            }
            if i == 0 || i == 7 || i == 8 || i == 127 || i == 144 {
                check(&db, &games, sid);
            }
        }
        let mut changed = games[0].clone();
        changed.header.event.name = Some("only text".into());
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(changed.clone())], &c)
            .unwrap();
        sid = next;
        assert_eq!(
            (
                stats.move_writes,
                stats.annotation_writes,
                stats.index.posting_writes,
                stats.index.aggregate_writes
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(stats.header_writes, 1);
        games[0] = changed.clone();
        changed.line.initial_comments.push("comment only".into());
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(changed.clone())], &c)
            .unwrap();
        sid = next;
        assert_eq!(
            (
                stats.header_writes,
                stats.move_writes,
                stats.index.posting_writes,
                stats.index.aggregate_writes
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(stats.annotation_writes, 1);
        games[0] = changed.clone();
        changed.header.white_elo = Some(2490);
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(changed.clone())], &c)
            .unwrap();
        sid = next;
        assert_eq!((stats.move_writes, stats.index.posting_writes), (0, 0));
        assert!(stats.index.aggregate_writes > 0);
        games[0] = changed.clone();
        check(&db, &games, sid);
        // Verify dedup candidate replay before and after annotation edit.
        db.read(|p, c| {
            assert_eq!(p.duplicates(&base, c)?.len(), 144);
            assert_eq!(p.duplicates(&changed, c)?, vec![changed.header.id]);
            Ok(())
        })
        .unwrap();
        // Actual old snapshot remains readable while another native writer commits.
        let old = sid;
        let mut changed = games[1].clone();
        changed.header.black_elo = Some(2345);
        let next = std::thread::scope(|scope| {
            db.read(|p, c| {
                let before = p.aggregate(&q, c)?;
                let (next, _, stats) = scope
                    .spawn(|| {
                        db.apply_measured(
                            old,
                            vec![Mutation::Replace(changed.clone())],
                            &Cancel::default(),
                        )
                    })
                    .join()
                    .unwrap()?;
                assert_eq!(stats.index.posting_writes, 0);
                assert_eq!(p.id(), old);
                assert_eq!(p.aggregate(&q, c)?, before);
                Ok(next)
            })
            .unwrap()
        });
        sid = next;
        games[1] = changed;
        check(&db, &games, sid);
        // Replace a mainline and its variation tree, then restore it.
        let mut alternate = plybyte_conformance::fixtures::semantic_games()
            .unwrap()
            .into_iter()
            .find(|g| g.line.moves != base.line.moves)
            .unwrap();
        alternate.header.id = games[0].header.id;
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(alternate.clone())], &c)
            .unwrap();
        sid = next;
        assert!(stats.index.posting_writes > 0);
        games[0] = alternate;
        check(&db, &games, sid);
        while !games.is_empty() {
            let g = games.pop().unwrap();
            let (next, _, stats) = db
                .apply_measured(sid, vec![Mutation::Delete(g.header.id)], &c)
                .unwrap();
            sid = next;
            if games.len() == 8 {
                assert!(stats.index.demotions > 0);
            }
            if [128, 8, 1, 0].contains(&games.len()) {
                check(&db, &games, sid);
            }
        }
        db.close();
    }
}
