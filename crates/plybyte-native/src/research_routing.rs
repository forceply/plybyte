//! Research cold routing: exact hashed membership, conservative chess candidates.
use super::*;
const PREFIX: &[u8] = b"research-hybrid-v5/f/";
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
        let mut rows = tables
            .meta
            .get(t, &k)
            .map_err(io)?
            .map(|v| Route::new(v)?.decode())
            .transpose()?
            .unwrap_or_default();
        for (f, add) in edits {
            let pair = (f, id.0);
            match (rows.binary_search(&pair), add) {
                (Err(i), true) => rows.insert(i, pair),
                (Ok(i), false) => {
                    rows.remove(i);
                }
                _ => return Err(bad("routing edit membership")),
            }
        }
        let next = if rows.is_empty() {
            None
        } else {
            Some(encode(&rows)?)
        };
        write_row(tables, t, s, &k, next.as_deref())?;
    }
    Ok(())
}
// Allocation-free, ordered, checked candidate streaming for prepared rows.
// Admission and hot-key exclusion are checked by the caller.
pub(super) fn visit_candidates(
    p: &Pinned<'_>,
    k: &Key,
    c: &Cancel,
    mut visit: impl FnMut(GameId) -> Result<()>,
) -> Result<()> {
    c.check()?;
    let f = fp(k);
    let Some(v) = p.tables.meta.get(p.tx, &row_key(bucket(f))).map_err(io)? else {
        return Ok(());
    };
    let r = Route::new(v)?;
    let range = r.range(suffix(f) as usize)?;
    let mut prev = None;
    for i in range {
        c.check()?;
        let id = GameId(r.id(i));
        if id.0 == 0 || prev.is_some_and(|x| x >= id) {
            return Err(bad("routing candidate order"));
        }
        prev = Some(id);
        visit(id)?;
    }
    c.check()
}

pub(super) fn candidates(
    p: &Pinned<'_>,
    k: &Key,
    limit: usize,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    c.check()?;
    let f = fp(k);
    let Some(v) = p.tables.meta.get(p.tx, &row_key(bucket(f))).map_err(io)? else {
        return Ok(Some(Vec::new()));
    };
    let r = Route::new(v)?;
    let range = r.range(suffix(f) as usize)?;
    if range.len() > limit {
        return Ok(None);
    }
    let mut ids = Vec::with_capacity(range.len());
    for i in range {
        c.check()?;
        ids.push(GameId(r.id(i)));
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
    let mut at = 0;
    for row in p.tables.meta.prefix_iter(p.tx, PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let prefix = row_bucket(k)?;
        let rows = Route::new(v)?.decode()?;
        for (s, id) in rows {
            if expected.get(at) != Some(&((prefix << SUFFIX) | s, id)) {
                return Err(bad("routing reconstruction mismatch"));
            }
            at += 1;
        }
        xor_record(digest, 66, k, v);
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
