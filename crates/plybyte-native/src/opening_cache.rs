//! Optional exact opening aggregates. Fixed selected keys, full-game semantics.
//! Stored in the existing native meta table with an independent generation
//! seal. An older writer advances the authoritative generation but not this
//! seal, so a newer reader must fall back rather than trust stale values.
use super::*;
use bincode::Options;
use plybyte_index::Index;
use std::collections::BTreeSet;

type Key = [u8; 40];
type Stats = BTreeMap<Option<MoveWord>, OpeningStats>;
type Four = [Stats; 4];
const PREFIX: &[u8] = b"opening-cache-v1/";
const MANIFEST: &[u8] = b"opening-cache-v1-state";
const MAX_KEYS: usize = 4096;
const MAX_VALUE: usize = 1024 * 1024;
const MAX_BUCKETS: usize = 200_000;

#[derive(Clone, Copy)]
pub(super) struct Seal {
    generation: u64,
    count: usize,
    digest: [u8; 32],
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
pub(super) fn seal(tables: Tables, t: &RoTxn, sid: Snapshot) -> Result<Option<Seal>> {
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
    Ok(Some(Seal {
        generation,
        count,
        digest: v[12..].try_into().unwrap(),
    }))
}
fn write_seal(tables: Tables, t: &mut RwTxn, seal: Seal) -> Result<()> {
    let mut v = Vec::with_capacity(44);
    v.extend(seal.generation.to_le_bytes());
    v.extend((seal.count as u32).to_le_bytes());
    v.extend(seal.digest);
    tables.meta.put(t, MANIFEST, &v).map_err(io)
}
pub(super) fn advance(tables: Tables, t: &mut RwTxn, old: Snapshot, new: Snapshot) -> Result<()> {
    if let Some(mut s) = seal(tables, t, old)? {
        s.generation = new.generation;
        write_seal(tables, t, s)?;
    }
    Ok(())
}
pub(super) fn count(tables: Tables, t: &RoTxn, sid: Snapshot) -> Result<usize> {
    Ok(seal(tables, t, sid)?.map_or(0, |s| s.count))
}
#[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
pub(super) fn cached(
    tables: Tables,
    t: &RoTxn,
    sid: Snapshot,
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
    if old.zip(new).is_some_and(|(a, b)| {
        a.start == b.start
            && mutable::same_line(&a.line, &b.line)
            && a.header.result == b.header.result
            && a.header.white_elo == b.header.white_elo
            && a.header.black_elo == b.header.black_elo
    }) {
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
    sid: Snapshot,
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
    previous: Option<Snapshot>,
    sid: Snapshot,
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
    let active = previous
        .map(|old| seal(tables, t, old))
        .transpose()?
        .flatten();
    let mut retained = BTreeSet::new();
    let mut obsolete = Vec::new();
    let mut old_digest = [0; 32];
    let mut digest = [0; 32];
    let mut buckets = 0usize;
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
    if !selected.is_empty() {
        for (k, v) in cache {
            c.check()?;
            let k = key(&k);
            let bytes = encode(&v)?;
            xor_record(&mut digest, 6, &k, &bytes);
            tables.meta.put(t, &k, &bytes).map_err(io)?;
        }
        write_seal(
            tables,
            t,
            Seal {
                generation: sid.generation,
                count: selected.len(),
                digest,
            },
        )?;
    }
    Ok(())
}
pub(super) fn verify(tables: Tables, t: &RoTxn, sid: Snapshot, c: &Cancel) -> Result<()> {
    let Some(s) = seal(tables, t, sid)? else {
        return Ok(());
    };
    let mut digest = [0; 32];
    let mut n = 0;
    for row in tables.meta.prefix_iter(t, PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        if k.len() != PREFIX.len() + 40 || n >= s.count {
            return Err(bad("opening cache key count"));
        }
        decode(v)?;
        xor_record(&mut digest, 6, k, v);
        n += 1;
    }
    if n != s.count || digest != s.digest {
        return Err(bad("opening cache integrity mismatch"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
