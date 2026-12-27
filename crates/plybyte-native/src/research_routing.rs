//! Research cold routing: exact hashed membership, conservative chess candidates.
use super::*;
const MAX_DELTA: usize = 64;
type Edit = (u32, u64, bool);
fn delta_key(lane: AccelLane, p: u32) -> Vec<u8> {
    let mut k = lane.route_delta().to_vec();
    k.extend(p.to_be_bytes());
    k
}
fn delta_bucket(lane: AccelLane, k: &[u8]) -> Result<u32> {
    let delta = lane.route_delta();
    if !k.starts_with(delta) || k.len() != delta.len() + 4 {
        return Err(bad("routing delta key"));
    }
    let p = u32::from_be_bytes(k[delta.len()..].try_into().unwrap());
    if p >= 1 << (FP_BITS - SUFFIX) {
        return Err(bad("routing delta prefix"));
    }
    Ok(p)
}
fn encode_delta(rows: &[Edit]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rows.len() * 11);
    for &(s, id, add) in rows {
        out.extend((s as u16).to_le_bytes());
        out.extend(id.to_le_bytes());
        out.push(u8::from(add));
    }
    out
}
fn decode_delta(v: &[u8]) -> Result<Vec<Edit>> {
    if v.is_empty() || v.len() % 11 != 0 || v.len() / 11 > MAX_DELTA {
        return Err(bad("routing delta shape"));
    }
    let mut rows = Vec::new();
    for r in v.chunks_exact(11) {
        let s = u16::from_le_bytes(r[..2].try_into().unwrap()) as u32;
        let id = u64::from_le_bytes(r[2..10].try_into().unwrap());
        if s >= SLOTS as u32
            || r[10] > 1
            || rows.last().is_some_and(|x: &Edit| (x.0, x.1) >= (s, id))
        {
            return Err(bad("routing delta order"));
        }
        rows.push((s, id, r[10] != 0));
    }
    Ok(rows)
}
fn merge(base: &mut Vec<Pair>, edits: &[Edit]) -> Result<()> {
    if !edits
        .windows(2)
        .all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1))
    {
        return Err(bad("routing merge order"));
    }
    let mut out = Vec::with_capacity(base.len().saturating_add(edits.len()));
    let mut at = 0;
    for &(s, id, add) in edits {
        let key = (s, id);
        while at < base.len() && base[at] < key {
            out.push(base[at]);
            at += 1;
        }
        let present = base.get(at) == Some(&key);
        if present == add {
            return Err(bad("routing delta contradicts base"));
        }
        if add {
            out.push(key);
        } else {
            at += 1;
        }
    }
    out.extend_from_slice(&base[at..]);
    *base = out;
    Ok(())
}
const SUFFIX: usize = 10;
const SLOTS: usize = 1 << SUFFIX;
const FP_BITS: usize = 22;
// Fixed fanout and per-bucket memory, independent of total memberships.
const BUCKETS: usize = 1 << (FP_BITS - SUFFIX);
const BUFFER_BYTES: usize = 4092;
const MAX_SCRATCH_BYTES: u64 = 16 * 1024 * 1024 * 1024;
use std::{
    fs::{self, OpenOptions},
    io::{BufReader, Write},
    path::PathBuf,
};
pub(super) struct Spool {
    root: PathBuf,
    buffers: Vec<Vec<u8>>,
    counts: Vec<usize>,
    bytes: u64,
    peak_records: usize,
}
impl Drop for Spool {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
impl Spool {
    pub(super) fn new() -> Result<Self> {
        let root = plybyte_index::create_scratch_dir(&std::env::temp_dir(), "plybyte-routing")
            .map_err(io)?;
        Ok(Self {
            root,
            buffers: (0..BUCKETS).map(|_| Vec::new()).collect(),
            counts: vec![0; BUCKETS],
            bytes: 0,
            peak_records: 0,
        })
    }
    fn path(&self, p: usize) -> PathBuf {
        self.root.join(format!("{p:04x}.pairs"))
    }
    fn flush(&mut self, p: usize) -> Result<()> {
        if self.buffers[p].is_empty() {
            return Ok(());
        }
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path(p))
            .map_err(io)?;
        f.write_all(&self.buffers[p]).map_err(io)?;
        self.buffers[p].clear();
        Ok(())
    }
    fn push(&mut self, f: u32, id: u64) -> Result<()> {
        let p = bucket(f) as usize;
        if self.counts[p] >= MAX_BUCKET {
            return Err(Error::Invalid(
                "research routing per-bucket format bound".into(),
            ));
        }
        self.bytes = self
            .bytes
            .checked_add(12)
            .ok_or_else(|| bad("routing scratch overflow"))?;
        if self.bytes > MAX_SCRATCH_BYTES {
            return Err(Error::Invalid(
                "research routing scratch byte budget".into(),
            ));
        }
        self.counts[p] += 1;
        self.peak_records = self.peak_records.max(self.counts[p]);
        if self.buffers[p].capacity() == 0 {
            self.buffers[p] = Vec::with_capacity(BUFFER_BYTES);
        }
        self.buffers[p].extend(suffix(f).to_le_bytes());
        self.buffers[p].extend(id.to_le_bytes());
        if self.buffers[p].len() >= BUFFER_BYTES {
            self.flush(p)?;
        }
        Ok(())
    }
    fn finish(&mut self, c: &Cancel) -> Result<()> {
        for p in 0..BUCKETS {
            c.check()?;
            self.flush(p)?;
        }
        Ok(())
    }
    fn take(&mut self, p: usize, c: &Cancel) -> Result<Vec<Pair>> {
        c.check()?;
        let n = self.counts[p];
        if n == 0 {
            return Ok(Vec::new());
        }
        let path = self.path(p);
        let file = fs::File::open(&path).map_err(io)?;
        if file.metadata().map_err(io)?.len() != n as u64 * 12 {
            return Err(bad("routing scratch length"));
        }
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut rows = Vec::with_capacity(n);
        let mut raw = [0u8; 12];
        for i in 0..n {
            if i % 4096 == 0 {
                c.check()?;
            }
            reader.read_exact(&mut raw).map_err(io)?;
            let s = u32::from_le_bytes(raw[..4].try_into().unwrap());
            if s >= SLOTS as u32 {
                return Err(bad("routing scratch suffix"));
            }
            rows.push((s, u64::from_le_bytes(raw[4..].try_into().unwrap())));
        }
        drop(reader);
        fs::remove_file(path).map_err(io)?;
        rows.sort_unstable();
        if !rows.windows(2).all(|w| w[0] < w[1]) {
            return Err(bad("routing scratch duplicate pair"));
        }
        Ok(rows)
    }
    fn report(&self, lane: AccelLane, phase: &str) {
        if lane == AccelLane::Research {
            eprintln!("routing-spool phase={phase} partitions={} peak_scratch_bytes={} peak_sort_records={} buffer_budget_bytes={} peak_sort_payload_bytes={}",self.counts.iter().filter(|&&n|n!=0).count(),self.bytes,self.peak_records,BUCKETS*BUFFER_BYTES,self.peak_records*std::mem::size_of::<Pair>());
        }
    }
}
const MAX_BUCKET: usize = 1_048_576;
type Pair = (u32, u64);
pub(super) fn fingerprints(keys: Option<&BTreeSet<Key>>, hot: &BTreeSet<Key>) -> BTreeSet<u32> {
    keys.into_iter()
        .flat_map(|k| k.difference(hot))
        .map(fp)
        .collect()
}
fn fp(k: &Key) -> u32 {
    (hash(k) >> (64 - FP_BITS)) as u32
}
fn bucket(f: u32) -> u32 {
    f >> SUFFIX
}
fn suffix(f: u32) -> u32 {
    f & ((1 << SUFFIX) - 1)
}
fn row_key(lane: AccelLane, p: u32) -> Vec<u8> {
    let mut k = lane.route_prefix().to_vec();
    k.extend(p.to_be_bytes());
    k
}
fn row_bucket(lane: AccelLane, k: &[u8]) -> Result<u32> {
    let prefix = lane.route_prefix();
    if !k.starts_with(prefix) || k.len() != prefix.len() + 4 {
        return Err(bad("routing key"));
    }
    let p = u32::from_be_bytes(k[prefix.len()..].try_into().unwrap());
    if p >= 1 << (FP_BITS - SUFFIX) {
        return Err(bad("routing prefix"));
    }
    Ok(p)
}
fn encode(rows: &[Pair]) -> Result<Vec<u8>> {
    if rows.is_empty()
        || rows.len() > MAX_BUCKET
        || !rows.windows(2).all(|w| w[0] < w[1])
        || rows.iter().any(|r| r.0 >= SLOTS as u32)
    {
        return Err(bad("routing row order/size"));
    }
    let width = (64 - rows.iter().map(|r| r.1).max().unwrap().leading_zeros()).max(1) as usize;
    let n = rows.len();
    let unary = (SLOTS + n).div_ceil(8);
    let mut out = vec![0; 5 + unary + (n * width).div_ceil(8)];
    out[..4].copy_from_slice(&(n as u32).to_le_bytes());
    out[4] = width as u8;
    for (i, &(s, id)) in rows.iter().enumerate() {
        let bit = s as usize + i;
        out[5 + bit / 8] |= 1 << (bit % 8);
        let p = i * width;
        let shift = p % 8;
        let at = 5 + unary + p / 8;
        let bytes = (u128::from(id) << shift).to_le_bytes();
        for j in 0..(width + shift).div_ceil(8) {
            out[at + j] |= bytes[j];
        }
    }
    Ok(out)
}
struct Route<'a> {
    n: usize,
    width: usize,
    unary: &'a [u8],
    ids: &'a [u8],
}
impl<'a> Route<'a> {
    fn new(v: &'a [u8]) -> Result<Self> {
        if v.len() < 5 {
            return Err(bad("routing shape"));
        }
        let n = u32::from_le_bytes(v[..4].try_into().unwrap()) as usize;
        let width = v[4] as usize;
        if n == 0 || n > MAX_BUCKET || !(1..=64).contains(&width) {
            return Err(bad("routing bounds"));
        }
        let u = (n + SLOTS).div_ceil(8);
        if v.len() != 5 + u + (n * width).div_ceil(8) {
            return Err(bad("routing length"));
        }
        Ok(Self {
            n,
            width,
            unary: &v[5..5 + u],
            ids: &v[5 + u..],
        })
    }
    fn zero(&self, mut rank: usize) -> Result<usize> {
        for (i, chunk) in self.unary.chunks(8).enumerate() {
            let mut b = [0; 8];
            b[..chunk.len()].copy_from_slice(chunk);
            let mut zeros = !u64::from_le_bytes(b);
            let count = zeros.count_ones() as usize;
            if rank >= count {
                rank -= count;
                continue;
            }
            for _ in 0..rank {
                zeros &= zeros - 1;
            }
            let bit = i * 64 + zeros.trailing_zeros() as usize;
            if bit >= SLOTS + self.n {
                return Err(bad("routing delimiter"));
            }
            return Ok(bit);
        }
        Err(bad("routing delimiter missing"))
    }
    fn range(&self, s: usize) -> Result<std::ops::Range<usize>> {
        if s >= SLOTS {
            return Err(bad("routing suffix"));
        }
        let end = self
            .zero(s)?
            .checked_sub(s)
            .ok_or_else(|| bad("routing delimiter rank"))?;
        let start = if s == 0 {
            0
        } else {
            self.zero(s - 1)?
                .checked_sub(s - 1)
                .ok_or_else(|| bad("routing delimiter rank"))?
        };
        if start > end || end > self.n {
            return Err(bad("routing range"));
        }
        Ok(start..end)
    }
    fn id(&self, i: usize) -> u64 {
        let p = i * self.width;
        let at = p / 8;
        let shift = p % 8;
        let n = (self.width + shift).div_ceil(8);
        let mut buf = [0; 16];
        buf[..n].copy_from_slice(&self.ids[at..at + n]);
        ((u128::from_le_bytes(buf) >> shift) & ((1u128 << self.width) - 1)) as u64
    }
    fn contains(&self, s: u32, id: u64) -> Result<bool> {
        let r = self.range(s as usize)?;
        let mut lo = r.start;
        let mut hi = r.end;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.id(mid).cmp(&id) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok(true),
            }
        }
        Ok(false)
    }
    fn decode(&self) -> Result<Vec<Pair>> {
        // Decode whole bucket in one linear pass, not repeated rank/select.
        let mut rows = Vec::with_capacity(self.n);
        let mut s = 0u32;
        for bit in 0..SLOTS + self.n {
            if self.unary[bit / 8] & (1 << (bit % 8)) != 0 {
                if s >= SLOTS as u32 || rows.len() >= self.n {
                    return Err(bad("routing unary"));
                }
                rows.push((s, self.id(rows.len())));
            } else {
                s += 1;
            }
        }
        if s != SLOTS as u32 || rows.len() != self.n || !rows.windows(2).all(|w| w[0] < w[1]) {
            return Err(bad("routing decode order"));
        }
        Ok(rows)
    }
}
pub(super) fn append(
    out: &mut Spool,
    id: GameId,
    keys: &BTreeSet<Key>,
    hot: &BTreeSet<Key>,
) -> Result<()> {
    for f in fingerprints(Some(keys), hot) {
        out.push(f, id.0)?;
    }
    Ok(())
}
pub(super) fn build(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    mut spool: Spool,
    c: &Cancel,
) -> Result<()> {
    spool.finish(c)?;
    spool.report(s.lane, "build");
    for p in 0..BUCKETS {
        let rows = spool.take(p, c)?;
        if !rows.is_empty() {
            let v = encode(&rows)?;
            write_row(tables, t, s, &row_key(s.lane, p as u32), Some(&v))?;
        }
    }
    Ok(())
}
// Bound transient transaction changes independently of import batch length.
// Keys are (full fingerprint, stable game ID), not exact-position identity.
const MAX_PENDING: usize = 32768;
pub(super) fn queue(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    id: GameId,
    old: Option<&BTreeSet<Key>>,
    new: Option<&BTreeSet<Key>>,
    c: &Cancel,
) -> Result<()> {
    let a = fingerprints(old, &s.keys);
    let b = fingerprints(new, &s.keys);
    for (f, add) in a
        .difference(&b)
        .map(|f| (*f, false))
        .chain(b.difference(&a).map(|f| (*f, true)))
    {
        c.check()?;
        match s.pending.entry((f, id.0)) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(add);
            }
            std::collections::btree_map::Entry::Occupied(e) => {
                if *e.get() == add {
                    return Err(bad("routing repeated queued edit"));
                }
                e.remove();
            }
        }
        if s.pending.len() >= MAX_PENDING {
            flush(tables, t, s, c)?;
        }
    }
    Ok(())
}
pub(super) fn flush(tables: Tables, t: &mut RwTxn, s: &mut Seal, c: &Cancel) -> Result<()> {
    if s.pending.is_empty() {
        return Ok(());
    }
    let changes: Vec<_> = std::mem::take(&mut s.pending)
        .into_iter()
        .map(|((f, id), add)| (f, id, add))
        .collect();
    for block in changes.chunk_by(|a, b| bucket(a.0) == bucket(b.0)) {
        c.check()?;
        let p = bucket(block[0].0);
        let edits: Vec<Edit> = block
            .iter()
            .map(|&(f, id, add)| (suffix(f), id, add))
            .collect();
        apply_bucket(tables, t, s, p, &edits)?;
    }
    Ok(())
}
#[cfg(test)]
fn update(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    id: GameId,
    old: Option<&BTreeSet<Key>>,
    new: Option<&BTreeSet<Key>>,
    c: &Cancel,
) -> Result<()> {
    queue(tables, t, s, id, old, new, c)?;
    flush(tables, t, s, c)
}
fn apply_bucket(tables: Tables, t: &mut RwTxn, s: &mut Seal, p: u32, edits: &[Edit]) -> Result<()> {
    let k = row_key(s.lane, p);
    let dk = delta_key(s.lane, p);
    let prior = tables
        .meta
        .get(t, &k)
        .map_err(io)?
        .map(Route::new)
        .transpose()?;
    let old_delta = tables.meta.get(t, &dk).map_err(io)?;
    let had_delta = old_delta.is_some();
    let mut delta = old_delta.map(decode_delta).transpose()?.unwrap_or_default();
    if delta.len().saturating_add(edits.len()) > MAX_DELTA {
        // A large transaction merges each affected bucket once per bounded
        // pending batch. Both merges are linear, no per-pair vector shifting.
        let mut rows = prior.map(|r| r.decode()).transpose()?.unwrap_or_default();
        merge(&mut rows, &delta)?;
        merge(&mut rows, edits)?;
        let next = if rows.is_empty() {
            None
        } else {
            Some(encode(&rows)?)
        };
        if next.is_some() || tables.meta.get(t, &k).map_err(io)?.is_some() {
            write_row(tables, t, s, &k, next.as_deref())?;
        }
        if had_delta {
            write_row(tables, t, s, &dk, None)?;
        }
    } else {
        for &(f, id, add) in edits {
            match delta.binary_search_by_key(&(f, id), |e| (e.0, e.1)) {
                Ok(i) => {
                    if delta[i].2 == add {
                        return Err(bad("routing repeated delta edit"));
                    }
                    delta.remove(i);
                }
                Err(i) => {
                    let present = prior
                        .as_ref()
                        .map(|r| r.contains(f, id))
                        .transpose()?
                        .unwrap_or(false);
                    if present == add {
                        return Err(bad("routing edit membership"));
                    }
                    delta.insert(i, (f, id, add));
                }
            }
        }
        if delta.is_empty() {
            if had_delta {
                write_row(tables, t, s, &dk, None)?;
            }
        } else {
            let v = encode_delta(&delta);
            write_row(tables, t, s, &dk, Some(&v))?;
        }
    }
    Ok(())
}
// Sorted merge of one borrowed base posting with at most 64 delta edits.
fn visit_merged(
    base: Option<&Route<'_>>,
    range: std::ops::Range<usize>,
    delta: &[Edit],
    suf: u32,
    mut visit: impl FnMut(GameId) -> Result<bool>,
) -> Result<bool> {
    let mut base = range.map(|i| base.unwrap().id(i)).peekable();
    let mut delta = delta.iter().filter(|r| r.0 == suf).peekable();
    let mut last = None;
    loop {
        let id = match (base.peek().copied(), delta.peek().copied()) {
            (None, None) => break,
            (Some(id), None) => {
                base.next();
                Some(id)
            }
            (None, Some(&(_, id, add))) => {
                delta.next();
                if !add {
                    return Err(bad("routing orphan removal"));
                }
                Some(id)
            }
            (Some(id), Some(&(_, d, _))) if id < d => {
                base.next();
                Some(id)
            }
            (Some(id), Some(&(_, d, add))) if id == d => {
                base.next();
                delta.next();
                if add {
                    return Err(bad("routing duplicate addition"));
                }
                None
            }
            (Some(_), Some(&(_, d, add))) => {
                delta.next();
                if !add {
                    return Err(bad("routing orphan removal"));
                }
                Some(d)
            }
        };
        if let Some(id) = id {
            if last.is_some_and(|old| old >= id) {
                return Err(bad("routing candidate order"));
            }
            last = Some(id);
            if !visit(GameId(id))? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
// Scheduling estimate only: the merged visitor remains the membership authority.
pub(super) fn candidate_hint(
    p: &Pinned<'_>,
    lane: AccelLane,
    k: &Key,
    c: &impl QueryCancel,
) -> Result<usize> {
    c.check()?;
    let f = fp(k);
    let prefix = bucket(f);
    let suf = suffix(f);
    let base = p
        .tables
        .meta
        .get(p.tx, &row_key(lane, prefix))
        .map_err(io)?
        .map(Route::new)
        .transpose()?;
    let mut n = base
        .as_ref()
        .map(|r| r.range(suf as usize))
        .transpose()?
        .map_or(0, |r| r.len());
    if let Some(v) = p
        .tables
        .meta
        .get(p.tx, &delta_key(lane, prefix))
        .map_err(io)?
    {
        for (s, _, add) in decode_delta(v)? {
            if s == suf {
                n = if add {
                    n.saturating_add(1)
                } else {
                    n.saturating_sub(1)
                };
            }
        }
    }
    Ok(n)
}
pub(super) fn visit_candidates(
    p: &Pinned<'_>,
    lane: AccelLane,
    k: &Key,
    c: &impl QueryCancel,
    mut visit: impl FnMut(GameId) -> Result<bool>,
) -> Result<bool> {
    c.check()?;
    let f = fp(k);
    let prefix = bucket(f);
    let suf = suffix(f);
    let base = p
        .tables
        .meta
        .get(p.tx, &row_key(lane, prefix))
        .map_err(io)?
        .map(Route::new)
        .transpose()?;
    let delta = p
        .tables
        .meta
        .get(p.tx, &delta_key(lane, prefix))
        .map_err(io)?
        .map(decode_delta)
        .transpose()?
        .unwrap_or_default();
    let range = base
        .as_ref()
        .map(|r| r.range(suf as usize))
        .transpose()?
        .unwrap_or(0..0);
    visit_merged(base.as_ref(), range, &delta, suf, |id| {
        c.check()?;
        visit(id)
    })
}
pub(super) fn candidates(
    p: &Pinned<'_>,
    lane: AccelLane,
    k: &Key,
    limit: usize,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    let mut ids = Vec::new();
    if !visit_candidates(p, lane, k, c, |id| {
        if ids.len() >= limit {
            return Ok(false);
        }
        ids.push(id);
        Ok(true)
    })? {
        return Ok(None);
    }
    Ok(Some(ids))
}
pub(super) fn verify(
    p: &Pinned<'_>,
    lane: AccelLane,
    mut expected: Spool,
    digest: &mut [u8; 32],
    c: &Cancel,
) -> Result<()> {
    expected.finish(c)?;
    expected.report(lane, "verify");
    // Check keys as well as all merged per-bucket memberships. No orphan row
    // can hide outside the fixed directory. Digest covers both namespaces.
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, lane.route_prefix())
        .map_err(io)?
    {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        row_bucket(lane, k)?;
        xor_record(digest, 66, k, v);
    }
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, lane.route_delta())
        .map_err(io)?
    {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        delta_bucket(lane, k)?;
        xor_record(digest, 66, k, v);
    }
    for prefix in 0..BUCKETS {
        c.check()?;
        let mut rows = p
            .tables
            .meta
            .get(p.tx, &row_key(lane, prefix as u32))
            .map_err(io)?
            .map(|v| Route::new(v)?.decode())
            .transpose()?
            .unwrap_or_default();
        if let Some(v) = p
            .tables
            .meta
            .get(p.tx, &delta_key(lane, prefix as u32))
            .map_err(io)?
        {
            merge(&mut rows, &decode_delta(v)?)?;
        }
        if expected.take(prefix, c)? != rows {
            return Err(bad("routing reconstruction mismatch"));
        }
    }
    Ok(())
}
pub(super) fn verify_empty(p: &Pinned<'_>, lane: AccelLane) -> Result<()> {
    for prefix in [lane.route_prefix(), lane.route_delta()] {
        if p.tables
            .meta
            .prefix_iter(p.tx, prefix)
            .map_err(io)?
            .next()
            .transpose()
            .map_err(io)?
            .is_some()
        {
            return Err(bad("routing rows in Bloom layout"));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merged_candidate_stream() {
        let bytes = encode(&[(0, 1), (0, 3), (0, 7), (1, 2)]).unwrap();
        let r = Route::new(&bytes).unwrap();
        let edits = [(0, 1, false), (0, 2, true), (0, 8, true), (1, 2, false)];
        let mut ids = Vec::new();
        assert!(
            visit_merged(Some(&r), r.range(0).unwrap(), &edits, 0, |id| {
                ids.push(id.0);
                Ok(true)
            })
            .unwrap()
        );
        assert_eq!(ids, vec![2, 3, 7, 8]);
        assert!(!visit_merged(Some(&r), r.range(0).unwrap(), &edits, 0, |_| Ok(false)).unwrap());
        assert!(
            visit_merged(Some(&r), r.range(0).unwrap(), &[(0, 4, false)], 0, |_| Ok(
                true
            ))
            .is_err()
        );
        assert!(
            visit_merged(Some(&r), r.range(0).unwrap(), &[(0, 3, true)], 0, |_| Ok(
                true
            ))
            .is_err()
        );
        let mut ids = Vec::new();
        assert!(visit_merged(None, 0..0, &[(0, 5, true)], 0, |id| {
            ids.push(id.0);
            Ok(true)
        })
        .unwrap());
        assert_eq!(ids, vec![5]);
    }
    #[test]
    fn spool_partition_and_cleanup() {
        let mut s = Spool::new().unwrap();
        let root = s.root.clone();
        let c = Cancel::default();
        for id in (1..=2000).rev() {
            s.push(1024, id).unwrap();
        }
        s.push((1 << FP_BITS) - 1, u64::MAX).unwrap();
        s.finish(&c).unwrap();
        assert_eq!(s.bytes, 2001 * 12);
        assert_eq!(
            s.take(1, &c).unwrap(),
            (1..=2000).map(|id| (0, id)).collect::<Vec<_>>()
        );
        assert_eq!(s.take(BUCKETS - 1, &c).unwrap(), vec![(1023, u64::MAX)]);
        drop(s);
        assert!(!root.exists());
    }
    #[test]
    fn transactional_overlay_threshold_and_rollback() {
        let dir =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "routing-overlay").unwrap();
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(32 * 1024 * 1024)
                .max_dbs(10)
                .flags(EnvFlags::NO_SUB_DIR)
                .open(dir.join("db"))
        }
        .unwrap();
        let mut tx = env.write_txn().unwrap();
        let tables = Tables::create(&env, &mut tx).unwrap();
        let mut s = Seal {
            lane: AccelLane::Research,
            generation: 0,
            keys: BTreeSet::new(),
            row_keys: BTreeSet::new(),
            routed: true,
            pending: BTreeMap::new(),
            digest: [0; 32],
        };
        let c = Cancel::default();
        let k = [0; 40];
        let positions = BTreeSet::from([k]);
        let p = bucket(fp(&k));
        let f = suffix(fp(&k));
        let mut spool = Spool::new().unwrap();
        spool.push(fp(&k), 1).unwrap();
        build(tables, &mut tx, &mut s, spool, &c).unwrap();
        for i in 2..=65 {
            update(
                tables,
                &mut tx,
                &mut s,
                GameId(i),
                None,
                Some(&positions),
                &c,
            )
            .unwrap();
        }
        assert_eq!(
            decode_delta(
                tables
                    .meta
                    .get(&tx, &delta_key(AccelLane::Research, p))
                    .unwrap()
                    .unwrap()
            )
            .unwrap()
            .len(),
            64
        );
        assert_eq!(
            Route::new(
                tables
                    .meta
                    .get(&tx, &row_key(AccelLane::Research, p))
                    .unwrap()
                    .unwrap()
            )
            .unwrap()
            .decode()
            .unwrap(),
            vec![(f, 1)]
        );
        update(
            tables,
            &mut tx,
            &mut s,
            GameId(66),
            None,
            Some(&positions),
            &c,
        )
        .unwrap();
        assert!(tables
            .meta
            .get(&tx, &delta_key(AccelLane::Research, p))
            .unwrap()
            .is_none());
        assert_eq!(
            Route::new(
                tables
                    .meta
                    .get(&tx, &row_key(AccelLane::Research, p))
                    .unwrap()
                    .unwrap()
            )
            .unwrap()
            .decode()
            .unwrap(),
            (1..=66).map(|id| (f, id)).collect::<Vec<_>>()
        );
        update(
            tables,
            &mut tx,
            &mut s,
            GameId(1),
            Some(&positions),
            None,
            &c,
        )
        .unwrap();
        assert_eq!(
            decode_delta(
                tables
                    .meta
                    .get(&tx, &delta_key(AccelLane::Research, p))
                    .unwrap()
                    .unwrap()
            )
            .unwrap(),
            vec![(f, 1, false)]
        );
        update(
            tables,
            &mut tx,
            &mut s,
            GameId(1),
            None,
            Some(&positions),
            &c,
        )
        .unwrap();
        assert!(tables
            .meta
            .get(&tx, &delta_key(AccelLane::Research, p))
            .unwrap()
            .is_none());
        for id in 100..356 {
            queue(
                tables,
                &mut tx,
                &mut s,
                GameId(id),
                None,
                Some(&positions),
                &c,
            )
            .unwrap();
        }
        queue(
            tables,
            &mut tx,
            &mut s,
            GameId(100),
            Some(&positions),
            None,
            &c,
        )
        .unwrap();
        assert_eq!(s.pending.len(), 255);
        flush(tables, &mut tx, &mut s, &c).unwrap();
        let base = Route::new(
            tables
                .meta
                .get(&tx, &row_key(AccelLane::Research, p))
                .unwrap()
                .unwrap(),
        )
        .unwrap()
        .decode()
        .unwrap();
        assert_eq!(
            base,
            (1..=66)
                .chain(101..356)
                .map(|id| (f, id))
                .collect::<Vec<_>>()
        );
        assert!(tables
            .meta
            .get(&tx, &delta_key(AccelLane::Research, p))
            .unwrap()
            .is_none());
        tx.commit().unwrap();
        let mut tx = env.write_txn().unwrap();
        update(
            tables,
            &mut tx,
            &mut s,
            GameId(1),
            Some(&positions),
            None,
            &c,
        )
        .unwrap();
        drop(tx);
        let tx = env.read_txn().unwrap();
        assert!(tables
            .meta
            .get(&tx, &delta_key(AccelLane::Research, p))
            .unwrap()
            .is_none());
        assert!(Route::new(
            tables
                .meta
                .get(&tx, &row_key(AccelLane::Research, p))
                .unwrap()
                .unwrap()
        )
        .unwrap()
        .contains(f, 1)
        .unwrap());
        drop(tx);
        drop(env);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn delta_roundtrip_and_merge() {
        let delta = vec![(0, 1, false), (1, 3, true), (1023, u64::MAX, true)];
        assert_eq!(decode_delta(&encode_delta(&delta)).unwrap(), delta);
        let mut base = vec![(0, 1), (0, 2)];
        merge(&mut base, &delta).unwrap();
        assert_eq!(base, vec![(0, 2), (1, 3), (1023, u64::MAX)]);
        assert!(merge(&mut base, &delta).is_err());
        assert!(decode_delta(&encode_delta(&[(1, 1, true), (1, 1, false)])).is_err());
        assert!(decode_delta(&encode_delta(&vec![(0, 1, true); 65])).is_err());
    }
    #[test]
    fn codec_sparse_and_wide() {
        let rows = vec![(0, 1), (0, u64::MAX), (1, 4), (511, 1 << 43), (1023, 2)];
        let v = encode(&rows).unwrap();
        let r = Route::new(&v).unwrap();
        assert_eq!(r.decode().unwrap(), rows);
        for s in 0..SLOTS {
            let actual: Vec<_> = r.range(s).unwrap().map(|i| r.id(i)).collect();
            assert_eq!(
                actual,
                rows.iter()
                    .filter(|x| x.0 == s as u32)
                    .map(|x| x.1)
                    .collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn collision_dedup_before_mutation() {
        // Membership is a set of fingerprints, not a per-position count.
        let mut seen = BTreeMap::new();
        let mut collision = None;
        for i in 0..20000u64 {
            let mut k = [0; 40];
            k[..8].copy_from_slice(&i.to_le_bytes());
            if let Some(old) = seen.insert(fp(&k), k) {
                collision = Some((old, k));
                break;
            }
        }
        let (a, b) = collision.expect("deterministic collision fixture");
        let both = BTreeSet::from([a, b]);
        let one = BTreeSet::from([b]);
        assert_eq!(
            fingerprints(Some(&both), &BTreeSet::new()),
            fingerprints(Some(&one), &BTreeSet::new())
        );
        assert_eq!(
            fingerprints(Some(&both), &BTreeSet::from([a])),
            fingerprints(Some(&one), &BTreeSet::new())
        );
    }
}
