//! Optional exact opening aggregates. Fixed selected keys, full-game semantics.
//! Stored in the existing native meta table with an independent generation
//! seal. An older writer advances the authoritative generation but not this
//! seal, so a newer reader must fall back rather than trust stale values.
use super::*;
use bincode::Options;
use plybyte_index_lab::Index;
use std::collections::BTreeSet;

type Key = [u8; 40];
type Stats = BTreeMap<Option<MoveWord>, OpeningStats>;
type Four = [Stats; 4];
const PREFIX: &[u8] = b"opening-cache-v1/";
const MANIFEST: &[u8] = b"opening-cache-v1-state";
const MAX_KEYS: usize = 4096;
const MAX_VALUE: usize = 1024 * 1024;
const MAX_BUCKETS: usize = 200_000;
const BUDGET: &[u8] = b"opening-cache-v1-budget";
const MAX_BUDGET_BYTES: u64 = 64 * 1024 * 1024;

/// Bound discovery work per record and persistent encoded key/value payload.
/// Frequency ranking is a bounded heuristic; every stored aggregate is exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpeningCachePolicy {
    pub max_ply: u32,
    pub max_positions: usize,
    pub max_payload_bytes: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpeningCacheBuild {
    pub snapshot: SnapshotId,
    pub positions: usize,
    pub payload_bytes: u64,
}

#[derive(Clone, Copy)]
struct Budget {
    limit: u64,
    used: u64,
}
fn read_budget(tables: Tables, t: &RoTxn) -> Result<Option<(u64, Budget)>> {
    let Some(b) = tables.meta.get(t, BUDGET).map_err(io)? else {
        return Ok(None);
    };
    if b.len() != 24 {
        return Err(bad("opening cache budget size"));
    }
    let generation = u64::from_le_bytes(b[..8].try_into().unwrap());
    let limit = u64::from_le_bytes(b[8..16].try_into().unwrap());
    let used = u64::from_le_bytes(b[16..].try_into().unwrap());
    if limit == 0 || limit > MAX_BUDGET_BYTES || used == 0 || used > limit {
        return Err(bad("opening cache budget"));
    }
    Ok(Some((generation, Budget { limit, used })))
}

// Space-Saving heavy-hitter selection, with deterministic tie order.
// At most 4 * max_positions counters; no corpus-sized histogram.
struct Ranking {
    counts: BTreeMap<Key, u64>,
    ordered: BTreeSet<(u64, Key)>,
    capacity: usize,
}
impl Ranking {
    fn new(capacity: usize) -> Self {
        Self {
            counts: BTreeMap::new(),
            ordered: BTreeSet::new(),
            capacity,
        }
    }
    fn observe(&mut self, key: Key) -> Result<()> {
        let prior = if let Some(count) = self.counts.get(&key).copied() {
            self.ordered.remove(&(count, key));
            count
        } else if self.counts.len() == self.capacity {
            let (count, victim) = self
                .ordered
                .pop_first()
                .ok_or_else(|| bad("empty opening ranking"))?;
            self.counts.remove(&victim);
            count
        } else {
            0
        };
        let count = prior
            .checked_add(1)
            .ok_or_else(|| bad("opening ranking overflow"))?;
        self.counts.insert(key, count);
        self.ordered.insert((count, key));
        Ok(())
    }
    fn top(self, limit: usize) -> Vec<Key> {
        self.ordered
            .into_iter()
            .rev()
            .take(limit)
            .map(|(_, k)| k)
            .collect()
    }
}
fn discover(tables: Tables, t: &RoTxn, policy: OpeningCachePolicy, c: &Cancel) -> Result<Vec<Key>> {
    if policy.max_ply > 64
        || policy.max_positions == 0
        || policy.max_positions > MAX_KEYS
        || policy.max_payload_bytes == 0
        || policy.max_payload_bytes > MAX_BUDGET_BYTES
    {
        return Err(Error::Invalid(
            "opening cache policy limits: depth 0..64, positions 1..4096, payload 1..64 MiB".into(),
        ));
    }
    let mut ranking = Ranking::new(policy.max_positions * 4);
    for row in tables.header.iter(t).map_err(io)? {
        c.check()?;
        let (key, header) = row.map_err(io)?;
        let id = GameId(u64::from_be_bytes(key.try_into().map_err(bad)?));
        let (actual, plies) = compact_record::header_identity(header)?;
        if actual != id {
            return Err(bad("opening discovery header ID"));
        }
        let (start, words) = tables.borrowed_moves(t, id, plies)?;
        let mut unique = BTreeSet::new();
        Index::visit_mainline_prefix_keys(&start, words, policy.max_ply, c, |k| {
            if unique.insert(k) {
                ranking.observe(k)?;
            }
            Ok(())
        })?;
    }
    Ok(ranking.top(policy.max_positions))
}

#[derive(Clone, Copy)]
pub(super) struct Seal {
    generation: u64,
    count: usize,
    digest: [u8; 32],
    budget: Option<Budget>,
}
fn key(k: &Key) -> Vec<u8> {
    let mut bytes = PREFIX.to_vec();
    bytes.extend(k);
    bytes
}
fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_varint_encoding()
        .with_limit(MAX_VALUE as u64)
        .reject_trailing_bytes()
}
fn encode(v: &Four) -> Result<Vec<u8>> {
    let bytes = codec().serialize(v).map_err(io)?;
    if bytes.len() > MAX_VALUE {
        return Err(Error::Invalid("opening cache value limit".into()));
    }
    Ok(bytes)
}
fn decode(bytes: &[u8]) -> Result<Four> {
    if bytes.len() > MAX_VALUE {
        return Err(bad("opening cache value limit"));
    }
    let v: Four = codec().deserialize(bytes).map_err(bad)?;
    for s in &v {
        for x in s.values() {
            let count = [x.white_wins, x.black_wins, x.draws, x.unfinished, x.unknown]
                .into_iter()
                .try_fold(0u64, |a, b| a.checked_add(b));
            if count != Some(x.count)
                || x.count == 0
                || x.rating_count > x.count.saturating_mul(2)
                || x.rating_sum > x.rating_count.saturating_mul(u16::MAX as u64)
            {
                return Err(bad("opening cache statistics"));
            }
        }
    }
    // Reject noncanonical encodings (including duplicate map keys).
    if encode(&v)? != bytes {
        return Err(bad("opening cache canonical encoding"));
    }
    Ok(v)
}
pub(super) fn seal(tables: Tables, t: &RoTxn, sid: SnapshotId) -> Result<Option<Seal>> {
    let Some(v) = tables.meta.get(t, MANIFEST).map_err(io)? else {
        return Ok(None);
    };
    if v.len() != 44 {
        return Err(bad("opening cache seal"));
    }
    let generation = u64::from_le_bytes(v[..8].try_into().unwrap());
    let count = u32::from_le_bytes(v[8..12].try_into().unwrap()) as usize;
    if count == 0 || count > MAX_KEYS {
        return Err(bad("opening cache count"));
    }
    if generation != sid.generation {
        return Ok(None);
    }
    let budget = match read_budget(tables, t)? {
        Some((g, budget)) if g == generation => Some(budget),
        // A previous writer cannot enforce this policy; do not trust the
        // budgeted cache after it advances the authoritative generation.
        Some(_) => return Ok(None),
        None => None,
    };
    Ok(Some(Seal {
        generation,
        count,
        digest: v[12..].try_into().unwrap(),
        budget,
    }))
}
fn write_seal(tables: Tables, t: &mut RwTxn, seal: Seal) -> Result<()> {
    if seal.count == 0 {
        tables.meta.delete(t, MANIFEST).map_err(io)?;
        tables.meta.delete(t, BUDGET).map_err(io)?;
        return Ok(());
    }
    if let Some(budget) = seal.budget {
        let mut bytes = Vec::with_capacity(24);
        bytes.extend(seal.generation.to_le_bytes());
        bytes.extend(budget.limit.to_le_bytes());
        bytes.extend(budget.used.to_le_bytes());
        tables.meta.put(t, BUDGET, &bytes).map_err(io)?;
    }
    let mut v = Vec::with_capacity(44);
    v.extend(seal.generation.to_le_bytes());
    v.extend((seal.count as u32).to_le_bytes());
    v.extend(seal.digest);
    tables.meta.put(t, MANIFEST, &v).map_err(io)
}
pub(super) fn advance(
    tables: Tables,
    t: &mut RwTxn,
    old: SnapshotId,
    new: SnapshotId,
) -> Result<()> {
    if let Some(mut s) = seal(tables, t, old)? {
        s.generation = new.generation;
        write_seal(tables, t, s)?;
    }
    Ok(())
}
pub(super) fn count(tables: Tables, t: &RoTxn, sid: SnapshotId) -> Result<usize> {
    Ok(seal(tables, t, sid)?.map_or(0, |s| s.count))
}
pub(super) fn cached(
    tables: Tables,
    t: &RoTxn,
    sid: SnapshotId,
    q: &Query,
    c: &Cancel,
) -> Result<Option<Stats>> {
    c.check()?;
    if q.filter != Filter::All || seal(tables, t, sid)?.is_none() {
        return Ok(None);
    }
    let Some(p) = q.position.as_ref() else {
        return Ok(None);
    };
    let Position::Exact(start) = &p.position else {
        return Ok(None);
    };
    let Some(v) = tables
        .meta
        .get(t, &key(&Index::compact_key(start)?))
        .map_err(io)?
    else {
        return Ok(None);
    };
    let mut v = decode(v)?;
    let i = usize::from(p.scope == Scope::AllVariations) * 2
        + usize::from(p.occurrences == Occurrences::All);
    c.check()?;
    Ok(Some(std::mem::take(&mut v[i])))
}
fn groups(
    g: &Game,
    c: &Cancel,
    mut selected: impl FnMut(&Key) -> Result<bool>,
) -> Result<BTreeMap<Key, Vec<Hit>>> {
    let mut out: BTreeMap<Key, Vec<Hit>> = BTreeMap::new();
    Index::visit_game_positions(g, Scope::AllVariations, c, |k, h| {
        if out.contains_key(&k) || selected(&k)? {
            out.entry(k).or_default().push(h);
        }
        Ok(())
    })?;
    Ok(out)
}
pub(super) fn update(
    tables: Tables,
    t: &mut RwTxn,
    seal: &mut Seal,
    old: Option<&Game>,
    new: Option<&Game>,
    c: &Cancel,
) -> Result<()> {
    if seal.count == 0
        || old.zip(new).is_some_and(|(a, b)| {
            a.start == b.start
                && mutable::same_line(&a.line, &b.line)
                && a.header.result == b.header.result
                && a.header.white_elo == b.header.white_elo
                && a.header.black_elo == b.header.black_elo
        })
    {
        return Ok(());
    }
    let mut selected = |k: &Key| Ok(tables.meta.get(t, &key(k)).map_err(io)?.is_some());
    let a = old
        .map(|g| groups(g, c, &mut selected))
        .transpose()?
        .unwrap_or_default();
    let b = new
        .map(|g| groups(g, c, &mut selected))
        .transpose()?
        .unwrap_or_default();
    let keys: BTreeSet<_> = a.keys().chain(b.keys()).copied().collect();
    for k in keys {
        c.check()?;
        let dbkey = key(&k);
        let prior = tables
            .meta
            .get(t, &dbkey)
            .map_err(io)?
            .ok_or_else(|| bad("missing opening cache key"))?;
        let mut v = decode(prior)?;
        if let Some(h) = a.get(&k) {
            mutable::opening_contribution(&mut v, h, &old.unwrap().header, false)?;
        }
        if let Some(h) = b.get(&k) {
            mutable::opening_contribution(&mut v, h, &new.unwrap().header, true)?;
        }
        let next = encode(&v)?;
        if prior != next.as_slice() {
            if let Some(budget) = &mut seal.budget {
                let prior_size = (dbkey.len() + prior.len()) as u64;
                let remaining = budget
                    .used
                    .checked_sub(prior_size)
                    .ok_or_else(|| bad("opening cache budget underflow"))?;
                let next_used = remaining
                    .checked_add((dbkey.len() + next.len()) as u64)
                    .ok_or_else(|| bad("opening cache budget overflow"))?;
                if next_used > budget.limit {
                    // Evict only the growing key instead of failing a game
                    // mutation. Its future exact query uses the normal fallback.
                    xor_record(&mut seal.digest, 6, &dbkey, prior);
                    if !tables.meta.delete(t, &dbkey).map_err(io)? {
                        return Err(bad("opening cache eviction"));
                    }
                    seal.count -= 1;
                    budget.used = remaining;
                    continue;
                }
                budget.used = next_used;
            }
            xor_record(&mut seal.digest, 6, &dbkey, prior);
            xor_record(&mut seal.digest, 6, &dbkey, &next);
            tables.meta.put(t, &dbkey, &next).map_err(io)?;
        }
    }
    Ok(())
}
pub(super) fn finish(
    tables: Tables,
    t: &mut RwTxn,
    seal: Option<Seal>,
    sid: SnapshotId,
) -> Result<()> {
    if let Some(mut s) = seal {
        s.generation = sid.generation;
        write_seal(tables, t, s)?;
    }
    Ok(())
}
/// Replace the selected positions. With reuse enabled, only newly selected
/// keys need a full replay; the old seal must describe the current snapshot.
pub(super) fn configure(
    tables: Tables,
    t: &mut RwTxn,
    starts: &[Start],
    previous: Option<SnapshotId>,
    sid: SnapshotId,
    c: &Cancel,
) -> Result<()> {
    if starts.len() > MAX_KEYS {
        return Err(Error::Invalid("opening cache key limit (4096)".into()));
    }
    let mut selected = BTreeSet::new();
    for start in starts {
        c.check()?;
        selected.insert(Index::compact_key(start)?);
    }
    configure_keys(
        tables,
        t,
        selected.into_iter().collect(),
        previous,
        sid,
        None,
        c,
    )?;
    Ok(())
}
pub(super) fn configure_frequent(
    tables: Tables,
    t: &mut RwTxn,
    policy: OpeningCachePolicy,
    sid: SnapshotId,
    c: &Cancel,
) -> Result<OpeningCacheBuild> {
    let ranked = discover(tables, t, policy, c)?;
    configure_keys(
        tables,
        t,
        ranked,
        None,
        sid,
        Some(policy.max_payload_bytes),
        c,
    )
}
fn configure_keys(
    tables: Tables,
    t: &mut RwTxn,
    ranked: Vec<Key>,
    previous: Option<SnapshotId>,
    sid: SnapshotId,
    limit: Option<u64>,
    c: &Cancel,
) -> Result<OpeningCacheBuild> {
    let selected: BTreeSet<_> = ranked.iter().copied().collect();
    let active = previous
        .map(|old| seal(tables, t, old))
        .transpose()?
        .flatten();
    let mut retained = BTreeSet::new();
    let mut obsolete = Vec::new();
    let mut old_digest = [0; 32];
    let mut digest = [0; 32];
    let mut buckets = 0usize;
    let mut used = 0u64;
    // Keep only the requested, verified values of a current generation.
    // If the old writer did not maintain the seal, rebuild all selected keys.
    let mut old_count = 0;
    for row in tables.meta.prefix_iter(t, PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        old_count += 1;
        if old_count > MAX_KEYS || k.len() != PREFIX.len() + 40 {
            return Err(bad("opening cache key bound"));
        }
        let k40: Key = k[PREFIX.len()..].try_into().unwrap();
        if active.is_some() {
            let decoded = decode(v)?;
            xor_record(&mut old_digest, 6, k, v);
            if selected.contains(&k40) {
                retained.insert(k40);
                used += (k.len() + v.len()) as u64;
                buckets += decoded.iter().map(BTreeMap::len).sum::<usize>();
                xor_record(&mut digest, 6, k, v);
                continue;
            }
        }
        obsolete.push(k.to_vec());
    }
    if let Some(active) = active {
        if active.count != old_count || active.digest != old_digest {
            return Err(bad("opening cache integrity mismatch"));
        }
    }
    if buckets > MAX_BUCKETS {
        return Err(Error::Invalid("opening cache build memory bound".into()));
    }
    let mut cache: BTreeMap<Key, Four> = selected
        .difference(&retained)
        .map(|k| (*k, Four::default()))
        .collect();
    // Full-game traversal, including late repetitions and all variations.
    // Text annotations are irrelevant to occurrence and opening statistics.
    if !cache.is_empty() {
        use std::ops::Bound;
        let mut last: Option<[u8; 8]> = None;
        loop {
            c.check()?;
            let batch = {
                let lo = last
                    .as_ref()
                    .map_or(Bound::Unbounded, |v| Bound::Excluded(v.as_slice()));
                let mut ids = Vec::with_capacity(256);
                for row in tables
                    .header
                    .range(t, &(lo, Bound::Unbounded))
                    .map_err(io)?
                    .take(256)
                {
                    let (k, _) = row.map_err(io)?;
                    ids.push(<[u8; 8]>::try_from(k).map_err(bad)?);
                }
                ids
            };
            if batch.is_empty() {
                break;
            }
            for k in batch {
                c.check()?;
                last = Some(k);
                let id = GameId(u64::from_be_bytes(k));
                let g = tables.game_moves(t, tables.header(t, id)?)?;
                for (k, hits) in groups(&g, c, |k| Ok(cache.contains_key(k)))? {
                    let v = cache.get_mut(&k).unwrap();
                    let before = v.iter().map(BTreeMap::len).sum::<usize>();
                    mutable::opening_contribution(v, &hits, &g.header, true)?;
                    buckets += v.iter().map(BTreeMap::len).sum::<usize>() - before;
                    if buckets > MAX_BUCKETS {
                        return Err(Error::Invalid("opening cache build memory bound".into()));
                    }
                }
            }
        }
    }
    // Retained keys are not rewritten; selection and seal publish atomically.
    for k in obsolete {
        c.check()?;
        tables.meta.delete(t, &k).map_err(io)?;
    }
    tables.meta.delete(t, MANIFEST).map_err(io)?;
    tables.meta.delete(t, BUDGET).map_err(io)?;
    let mut count = retained.len();
    for k in ranked {
        c.check()?;
        let Some(v) = cache.remove(&k) else {
            continue;
        };
        let k = key(&k);
        let bytes = encode(&v)?;
        let next_used = used
            .checked_add((k.len() + bytes.len()) as u64)
            .ok_or_else(|| bad("opening cache payload overflow"))?;
        if limit.is_some_and(|max| next_used > max) {
            continue;
        }
        used = next_used;
        count += 1;
        xor_record(&mut digest, 6, &k, &bytes);
        tables.meta.put(t, &k, &bytes).map_err(io)?;
    }
    if count != 0 {
        write_seal(
            tables,
            t,
            Seal {
                generation: sid.generation,
                count,
                digest,
                budget: limit.map(|limit| Budget { limit, used }),
            },
        )?;
    }
    Ok(OpeningCacheBuild {
        snapshot: sid,
        positions: count,
        payload_bytes: used,
    })
}
pub(super) fn verify(tables: Tables, t: &RoTxn, sid: SnapshotId, c: &Cancel) -> Result<()> {
    let Some(s) = seal(tables, t, sid)? else {
        return Ok(());
    };
    let mut digest = [0; 32];
    let mut n = 0;
    let mut used = 0u64;
    for row in tables.meta.prefix_iter(t, PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        if k.len() != PREFIX.len() + 40 || n >= s.count {
            return Err(bad("opening cache key count"));
        }
        decode(v)?;
        xor_record(&mut digest, 6, k, v);
        used += (k.len() + v.len()) as u64;
        n += 1;
    }
    if n != s.count || digest != s.digest || s.budget.is_some_and(|b| b.used != used) {
        return Err(bad("opening cache integrity mismatch"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranking_is_bounded_and_keeps_dominant_key() {
        let mut rank = Ranking::new(4);
        for i in 0..100u8 {
            rank.observe([0; 40]).unwrap();
            rank.observe([i + 1; 40]).unwrap();
            assert!(rank.counts.len() <= 4);
            assert_eq!(rank.counts.len(), rank.ordered.len());
        }
        assert_eq!(rank.top(1), vec![[0; 40]]);
    }
    #[test]
    fn cache_value_roundtrip_rejects_bad_values() {
        let mut v: Four = Default::default();
        v[0].insert(
            Some(1),
            OpeningStats {
                count: 1,
                draws: 1,
                rating_sum: 2400,
                rating_count: 1,
                ..Default::default()
            },
        );
        let b = encode(&v).unwrap();
        assert_eq!(decode(&b).unwrap(), v);
        v[0].get_mut(&Some(1)).unwrap().count = 2;
        assert!(decode(&encode(&v).unwrap()).is_err());
        let mut extra = b;
        extra.push(0);
        assert!(decode(&extra).is_err());
    }
}
