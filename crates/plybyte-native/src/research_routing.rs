//! Research cold routing: exact hashed membership, conservative chess candidates.
use super::*;
const PREFIX: &[u8] = b"research-hybrid-v6/f/";
const DELTA: &[u8] = b"research-hybrid-v6/d/";
const MAX_DELTA: usize = 64;
type Edit = (u32, u64, bool);
fn delta_key(p: u32) -> Vec<u8> {
    let mut k = DELTA.to_vec();
    k.extend(p.to_be_bytes());
    k
}
fn delta_bucket(k: &[u8]) -> Result<u32> {
    if !k.starts_with(DELTA) || k.len() != DELTA.len() + 4 {
        return Err(bad("routing delta key"));
    }
    let p = u32::from_be_bytes(k[DELTA.len()..].try_into().unwrap());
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
    for &(s, id, add) in edits {
        match (base.binary_search(&(s, id)), add) {
            (Err(i), true) => base.insert(i, (s, id)),
            (Ok(i), false) => {
                base.remove(i);
            }
            _ => return Err(bad("routing delta contradicts base")),
        }
    }
    Ok(())
}
const SUFFIX: usize = 10;
const SLOTS: usize = 1 << SUFFIX;
const FP_BITS: usize = 22;
const MAX_PAIRS: usize = 25_000_000;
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
fn row_key(p: u32) -> Vec<u8> {
    let mut k = PREFIX.to_vec();
    k.extend(p.to_be_bytes());
    k
}
fn row_bucket(k: &[u8]) -> Result<u32> {
    if !k.starts_with(PREFIX) || k.len() != PREFIX.len() + 4 {
        return Err(bad("routing key"));
    }
    let p = u32::from_be_bytes(k[PREFIX.len()..].try_into().unwrap());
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
    out: &mut Vec<Pair>,
    id: GameId,
    keys: &BTreeSet<Key>,
    hot: &BTreeSet<Key>,
) -> Result<()> {
    for f in fingerprints(Some(keys), hot) {
        if out.len() >= MAX_PAIRS {
            return Err(Error::Invalid(
                "research routing 25M membership build bound".into(),
            ));
        }
        out.push((f, id.0));
    }
    Ok(())
}
pub(super) fn build(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    mut pairs: Vec<Pair>,
    c: &Cancel,
) -> Result<()> {
    pairs.sort_unstable();
    if !pairs.windows(2).all(|w| w[0] < w[1]) {
        return Err(bad("routing duplicate pair"));
    }
    for block in pairs.chunk_by(|a, b| bucket(a.0) == bucket(b.0)) {
        c.check()?;
        let rows: Vec<_> = block.iter().map(|&(f, id)| (suffix(f), id)).collect();
        let v = encode(&rows)?;
        write_row(tables, t, s, &row_key(bucket(block[0].0)), Some(&v))?;
    }
    Ok(())
}
pub(super) fn update(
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
    let mut changes: BTreeMap<u32, Vec<(u32, bool)>> = BTreeMap::new();
    for (f, add) in a
        .difference(&b)
        .map(|f| (*f, false))
        .chain(b.difference(&a).map(|f| (*f, true)))
    {
        changes.entry(bucket(f)).or_default().push((suffix(f), add));
    }
    for (p, edits) in changes {
        c.check()?;
        let k = row_key(p);
        let dk = delta_key(p);
        let prior = tables
            .meta
            .get(t, &k)
            .map_err(io)?
            .map(Route::new)
            .transpose()?;
        let old_delta = tables.meta.get(t, &dk).map_err(io)?;
        let had_delta = old_delta.is_some();
        let mut delta = old_delta.map(decode_delta).transpose()?.unwrap_or_default();
        for (f, add) in edits {
            let pos = delta.binary_search_by_key(&(f, id.0), |e| (e.0, e.1));
            match pos {
                Ok(i) => {
                    if delta[i].2 == add {
                        return Err(bad("routing repeated delta edit"));
                    }
                    delta.remove(i);
                }
                Err(i) => {
                    let present = prior
                        .as_ref()
                        .map(|r| r.contains(f, id.0))
                        .transpose()?
                        .unwrap_or(false);
                    if present == add {
                        return Err(bad("routing edit membership"));
                    }
                    delta.insert(i, (f, id.0, add));
                }
            }
        }
        if delta.len() > MAX_DELTA {
            let mut rows = prior.map(|r| r.decode()).transpose()?.unwrap_or_default();
            merge(&mut rows, &delta)?;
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
        } else if delta.is_empty() {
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
pub(super) fn candidates(
    p: &Pinned<'_>,
    k: &Key,
    limit: usize,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    c.check()?;
    let f = fp(k);
    let prefix = bucket(f);
    let suf = suffix(f);
    let base = p
        .tables
        .meta
        .get(p.tx, &row_key(prefix))
        .map_err(io)?
        .map(Route::new)
        .transpose()?;
    let delta = p
        .tables
        .meta
        .get(p.tx, &delta_key(prefix))
        .map_err(io)?
        .map(decode_delta)
        .transpose()?
        .unwrap_or_default();
    let range = base
        .as_ref()
        .map(|r| r.range(suf as usize))
        .transpose()?
        .unwrap_or(0..0);
    if range.len() > limit.saturating_add(delta.len()) {
        return Ok(None);
    }
    let mut ids = Vec::with_capacity(range.len() + delta.len());
    if let Some(r) = base {
        for i in range {
            c.check()?;
            ids.push(GameId(r.id(i)));
        }
    }
    for (s, id, add) in delta {
        if s != suf {
            continue;
        }
        let id = GameId(id);
        match (ids.binary_search(&id), add) {
            (Err(i), true) => ids.insert(i, id),
            (Ok(i), false) => {
                ids.remove(i);
            }
            _ => return Err(bad("routing delta membership")),
        }
    }
    if ids.len() > limit {
        return Ok(None);
    }
    if !ids.windows(2).all(|w| w[0] < w[1]) {
        return Err(bad("routing candidate order"));
    }
    Ok(Some(ids))
}
pub(super) fn verify(
    p: &Pinned<'_>,
    mut expected: Vec<Pair>,
    digest: &mut [u8; 32],
    c: &Cancel,
) -> Result<()> {
    expected.sort_unstable();
    let mut overlays = BTreeMap::new();
    for row in p.tables.meta.prefix_iter(p.tx, DELTA).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        overlays.insert(delta_bucket(k)?, decode_delta(v)?);
        xor_record(digest, 66, k, v);
    }
    let mut at = 0;
    let mut check = |prefix: u32, rows: Vec<Pair>| -> Result<()> {
        for (s, id) in rows {
            if expected.get(at) != Some(&((prefix << SUFFIX) | s, id)) {
                return Err(bad("routing reconstruction mismatch"));
            }
            at += 1;
        }
        Ok(())
    };
    for row in p.tables.meta.prefix_iter(p.tx, PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let prefix = row_bucket(k)?;
        // Overlay-only buckets can appear between existing base buckets.
        while overlays.first_key_value().is_some_and(|(p, _)| *p < prefix) {
            let (p, edits) = overlays.pop_first().unwrap();
            let mut rows = Vec::new();
            merge(&mut rows, &edits)?;
            check(p, rows)?;
        }
        let mut rows = Route::new(v)?.decode()?;
        if let Some(edits) = overlays.remove(&prefix) {
            merge(&mut rows, &edits)?;
        }
        check(prefix, rows)?;
        xor_record(digest, 66, k, v);
    }
    for (p, edits) in overlays {
        let mut rows = Vec::new();
        merge(&mut rows, &edits)?;
        check(p, rows)?;
    }
    if at != expected.len() {
        return Err(bad("routing missing pairs"));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
            generation: 0,
            keys: BTreeSet::new(),
            row_keys: BTreeSet::new(),
            routed: true,
            digest: [0; 32],
        };
        let c = Cancel::default();
        let k = [0; 40];
        let positions = BTreeSet::from([k]);
        let p = bucket(fp(&k));
        let f = suffix(fp(&k));
        build(tables, &mut tx, &mut s, vec![(fp(&k), 1)], &c).unwrap();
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
            decode_delta(tables.meta.get(&tx, &delta_key(p)).unwrap().unwrap())
                .unwrap()
                .len(),
            64
        );
        assert_eq!(
            Route::new(tables.meta.get(&tx, &row_key(p)).unwrap().unwrap())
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
        assert!(tables.meta.get(&tx, &delta_key(p)).unwrap().is_none());
        assert_eq!(
            Route::new(tables.meta.get(&tx, &row_key(p)).unwrap().unwrap())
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
            decode_delta(tables.meta.get(&tx, &delta_key(p)).unwrap().unwrap()).unwrap(),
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
        assert!(tables.meta.get(&tx, &delta_key(p)).unwrap().is_none());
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
        assert!(tables.meta.get(&tx, &delta_key(p)).unwrap().is_none());
        assert!(
            Route::new(tables.meta.get(&tx, &row_key(p)).unwrap().unwrap())
                .unwrap()
                .contains(f, 1)
                .unwrap()
        );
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
