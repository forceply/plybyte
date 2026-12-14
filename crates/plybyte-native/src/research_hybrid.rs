//! Research-only same-transaction accelerator. Not a supported profile.
//! Fixed ID groups and capacity classes allow bounded lane replacement.
//! Never use a stale generation, a hash match, or an omitted key as proof.
use super::*;
use plybyte_index::Index;
use std::collections::BTreeSet;
type Key = [u8; 40];
const SEAL: &[u8] = b"research-hybrid-v1-state";
const COLD: &[u8] = b"research-hybrid-v1/c/";
const HOT: &[u8] = b"research-hybrid-v1/h/";
const MAX_POS: usize = 1_048_576;
const BITS: usize = 12;
const PROBES: usize = 8;
const MAX_HOT: usize = 512;
#[derive(Clone)]
pub(super) struct Seal {
    generation: u64,
    keys: BTreeSet<Key>,
    digest: [u8; 32],
}
pub(super) fn seal(tables: Tables, t: &RoTxn, sid: Snapshot) -> Result<Option<Seal>> {
    let Some(v) = tables.meta.get(t, SEAL).map_err(io)? else {
        return Ok(None);
    };
    if v.len() < 40 || (v.len() - 40) % 40 != 0 || (v.len() - 40) / 40 > MAX_HOT {
        return Err(bad("research hybrid seal shape"));
    }
    let generation = u64::from_le_bytes(v[..8].try_into().unwrap());
    if generation != sid.generation {
        return Ok(None);
    }
    let keys: BTreeSet<Key> = v[40..]
        .chunks_exact(40)
        .map(|k| k.try_into().unwrap())
        .collect();
    if keys.len() != (v.len() - 40) / 40 {
        return Err(bad("research hybrid duplicate key"));
    }
    Ok(Some(Seal {
        generation,
        keys,
        digest: v[8..40].try_into().unwrap(),
    }))
}
fn write_seal(tables: Tables, t: &mut RwTxn, s: &Seal) -> Result<()> {
    let mut v = s.generation.to_le_bytes().to_vec();
    v.extend(s.digest);
    for k in &s.keys {
        v.extend(k);
    }
    tables.meta.put(t, SEAL, &v).map_err(io)
}
pub(super) fn finish(tables: Tables, t: &mut RwTxn, mut s: Seal, sid: Snapshot) -> Result<()> {
    s.generation = sid.generation;
    write_seal(tables, t, &s)
}
fn keys(g: &Game, c: &Cancel) -> Result<BTreeSet<Key>> {
    let mut out = BTreeSet::new();
    Index::visit_game_positions(g, Scope::AllVariations, c, |k, _| {
        out.insert(k);
        if out.len() > MAX_POS {
            return Err(Error::Invalid("research hybrid position limit".into()));
        }
        Ok(())
    })?;
    Ok(out)
}
fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn hash(k: &Key) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in k {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    mix(h)
}
fn probes(h: u64, m: usize) -> impl Iterator<Item = usize> {
    (0..PROBES).map(move |i| {
        (mix(h.wrapping_add((i as u64).wrapping_mul(0x9e3779b97f4a7c15))) % m as u64) as usize
    })
}
fn class(n: usize) -> usize {
    n.max(1).div_ceil(16) * 16
}
fn signature(keys: &BTreeSet<Key>) -> Vec<bool> {
    let mut bits = vec![false; class(keys.len()) * BITS];
    let m = bits.len();
    for k in keys {
        for p in probes(hash(k), m) {
            bits[p] = true;
        }
    }
    bits
}
fn cold_key(id: GameId, m: usize) -> Vec<u8> {
    let mut k = COLD.to_vec();
    k.extend((id.0 / 64).to_be_bytes());
    k.extend((m as u32).to_be_bytes());
    k
}
fn cold_parts(k: &[u8]) -> Result<(u64, usize)> {
    if k.len() != COLD.len() + 12 || !k.starts_with(COLD) {
        return Err(bad("research cold key"));
    }
    let group = u64::from_be_bytes(k[COLD.len()..COLD.len() + 8].try_into().unwrap());
    let m = u32::from_be_bytes(k[COLD.len() + 8..].try_into().unwrap()) as usize;
    if group > u64::MAX / 64 || m == 0 || m > class(MAX_POS) * BITS || m % (16 * BITS) != 0 {
        return Err(bad("research cold key bounds"));
    }
    Ok((group, m))
}
fn hot_key(k: &Key, id: GameId) -> Vec<u8> {
    let mut out = HOT.to_vec();
    out.extend(k);
    out.extend((id.0 / 128).to_be_bytes());
    out
}
fn hot_prefix(k: &Key) -> Vec<u8> {
    let mut out = HOT.to_vec();
    out.extend(k);
    out
}
fn hot_parts(k: &[u8]) -> Result<(Key, u64)> {
    if k.len() != HOT.len() + 48 || !k.starts_with(HOT) {
        return Err(bad("research hot key"));
    }
    let group = u64::from_be_bytes(k[HOT.len() + 40..].try_into().unwrap());
    if group > u64::MAX / 128 {
        return Err(bad("research hot group"));
    }
    Ok((k[HOT.len()..HOT.len() + 40].try_into().unwrap(), group))
}
fn low(n: u32) -> u64 {
    if n == 64 {
        u64::MAX
    } else {
        (1u64 << n) - 1
    }
}
struct View<'a> {
    active: u64,
    width: usize,
    body: &'a [u8],
}
impl<'a> View<'a> {
    fn decode(v: &'a [u8], m: usize) -> Result<Self> {
        if v.len() < 8 {
            return Err(bad("research cold block"));
        }
        let active = u64::from_le_bytes(v[..8].try_into().unwrap());
        let width = (active.count_ones() as usize).div_ceil(8);
        if width == 0 || v.len() != 8 + m * width {
            return Err(bad("research cold block size"));
        }
        Ok(Self {
            active,
            width,
            body: &v[8..],
        })
    }
    fn slice(&self, p: usize) -> u64 {
        let mut a = [0; 8];
        a[..self.width].copy_from_slice(&self.body[p * self.width..(p + 1) * self.width]);
        u64::from_le_bytes(a)
    }
    fn mask(&self, h: u64, m: usize) -> u64 {
        let mut mask = low(self.active.count_ones());
        for p in probes(h, m) {
            mask &= self.slice(p);
            if mask == 0 {
                break;
            }
        }
        mask
    }
}
fn change_lane(
    old: Option<&[u8]>,
    m: usize,
    lane: u32,
    remove: Option<&[bool]>,
    add: Option<&[bool]>,
) -> Result<Option<Vec<u8>>> {
    let old = old.map(|v| View::decode(v, m)).transpose()?;
    let active = old.as_ref().map_or(0, |v| v.active);
    let bit = 1u64 << lane;
    if (active & bit != 0) != remove.is_some() {
        return Err(bad("research cold lane membership"));
    }
    let next = (active & !bit) | if add.is_some() { bit } else { 0 };
    let rank = (active & low(lane)).count_ones();
    let width = (next.count_ones() as usize).div_ceil(8);
    let mut out = next.to_le_bytes().to_vec();
    for p in 0..m {
        let mut s = old.as_ref().map_or(0, |v| v.slice(p));
        if s & !low(active.count_ones()) != 0 {
            return Err(bad("research cold padding"));
        }
        if let Some(prior) = remove {
            if ((s >> rank) & 1 != 0) != prior[p] {
                return Err(bad("research cold prior signature"));
            }
            if rank == 63 {
                s &= low(rank);
            } else {
                s = (s & low(rank)) | ((s >> (rank + 1)) << rank);
            }
        }
        if let Some(new) = add {
            s = (s & low(rank)) | ((s & !low(rank)) << 1) | ((new[p] as u64) << rank);
        }
        out.extend(&s.to_le_bytes()[..width]);
    }
    Ok((next != 0).then_some(out))
}
fn write_row(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    k: &[u8],
    new: Option<&[u8]>,
) -> Result<()> {
    if let Some(v) = tables.meta.get(t, k).map_err(io)? {
        xor_record(&mut s.digest, 66, k, v);
    }
    if let Some(v) = new {
        xor_record(&mut s.digest, 66, k, v);
        tables.meta.put(t, k, v).map_err(io)?;
    } else if !tables.meta.delete(t, k).map_err(io)? {
        return Err(bad("research hybrid missing delete"));
    }
    Ok(())
}
fn edit_lane(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    id: GameId,
    m: usize,
    remove: Option<&[bool]>,
    add: Option<&[bool]>,
) -> Result<()> {
    let k = cold_key(id, m);
    let next = change_lane(
        tables.meta.get(t, &k).map_err(io)?,
        m,
        (id.0 % 64) as u32,
        remove,
        add,
    )?;
    write_row(tables, t, s, &k, next.as_deref())
}
pub(super) fn update(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    old: Option<&Game>,
    new: Option<&Game>,
    c: &Cancel,
) -> Result<()> {
    if old
        .zip(new)
        .is_some_and(|(a, b)| a.start == b.start && mutable::same_line(&a.line, &b.line))
    {
        return Ok(());
    }
    let id = old.or(new).unwrap().header.id;
    let a = old.map(|g| keys(g, c)).transpose()?;
    let b = new.map(|g| keys(g, c)).transpose()?;
    let ab = a.as_ref().map(signature);
    let bb = b.as_ref().map(signature);
    match (&ab, &bb) {
        (Some(x), Some(y)) if x.len() == y.len() => {
            if x != y {
                edit_lane(tables, t, s, id, x.len(), Some(x), Some(y))?;
            }
        }
        (x, y) => {
            if let Some(x) = x {
                edit_lane(tables, t, s, id, x.len(), Some(x), None)?;
            }
            if let Some(y) = y {
                edit_lane(tables, t, s, id, y.len(), None, Some(y))?;
            }
        }
    }
    let selected: Vec<_> = s.keys.iter().copied().collect();
    for k in selected {
        c.check()?;
        let old = a.as_ref().is_some_and(|a| a.contains(&k));
        let new = b.as_ref().is_some_and(|b| b.contains(&k));
        if old == new {
            continue;
        }
        let dk = hot_key(&k, id);
        let prior = tables.meta.get(t, &dk).map_err(io)?;
        let mut mask = match prior {
            None => 0,
            Some(v) => u128::from_le_bytes(v.try_into().map_err(bad)?),
        };
        let bit = 1u128 << (id.0 % 128);
        if (mask & bit != 0) != old {
            return Err(bad("research hot membership"));
        }
        if new {
            mask |= bit;
        } else {
            mask &= !bit;
        }
        write_row(
            tables,
            t,
            s,
            &dk,
            (mask != 0).then_some(mask.to_le_bytes().as_slice()),
        )?;
    }
    Ok(())
}
pub(super) fn configure(
    tables: Tables,
    t: &mut RwTxn,
    sid: Snapshot,
    starts: &[Start],
    c: &Cancel,
) -> Result<()> {
    if starts.len() > MAX_HOT {
        return Err(Error::Invalid("research hot limit".into()));
    }
    if tables.meta.get(t, SEAL).map_err(io)?.is_some() {
        return Err(Error::Invalid(
            "research hybrid already configured; use fresh copy".into(),
        ));
    }
    let selected = starts
        .iter()
        .map(Index::compact_key)
        .collect::<Result<BTreeSet<_>>>()?;
    let mut s = Seal {
        generation: sid.generation,
        keys: selected,
        digest: [0; 32],
    };
    for id in tables.ids(t)? {
        c.check()?;
        let g = tables.game(t, id)?;
        update(tables, t, &mut s, None, Some(&g), c)?;
    }
    write_seal(tables, t, &s)
}
pub(super) fn memberships(
    p: &Pinned<'_>,
    target: &Start,
    c: &Cancel,
) -> Result<Option<Vec<GameId>>> {
    let Some(s) = seal(p.tables, p.tx, p.sid)? else {
        return Ok(None);
    };
    let k = Index::compact_key(target)?;
    let mut ids = Vec::new();
    if s.keys.contains(&k) {
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, &hot_prefix(&k))
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (_, group) = hot_parts(rk)?;
            let mut mask = u128::from_le_bytes(v.try_into().map_err(bad)?);
            if mask == 0 {
                return Err(bad("research empty hot block"));
            }
            while mask != 0 {
                let i = mask.trailing_zeros();
                mask &= mask - 1;
                ids.push(GameId(group * 128 + u64::from(i)));
            }
        }
    } else {
        let h = hash(&k);
        for row in p.tables.meta.prefix_iter(p.tx, COLD).map_err(io)? {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (group, m) = cold_parts(rk)?;
            let view = View::decode(v, m)?;
            let mask = view.mask(h, m);
            let mut active = view.active;
            let mut rank = 0;
            while active != 0 {
                let i = active.trailing_zeros();
                active &= active - 1;
                if mask & (1u64 << rank) != 0 {
                    let id = GameId(group * 64 + u64::from(i));
                    if keys(&p.tables.game(p.tx, id)?, c)?.contains(&k) {
                        ids.push(id);
                    }
                }
                rank += 1;
            }
        }
        ids.sort_unstable();
    }
    if !ids.windows(2).all(|w| w[0] < w[1]) {
        return Err(bad("research duplicate memberships"));
    }
    Ok(Some(ids))
}
// Required-positive gate extraction: never infer a requirement from OR or
// NOT. A record satisfying an existential with a required exact board
// must contain that board somewhere, irrespective of its window/scope.
fn required_board(
    expr: &chessdb::query::Expr<chessdb::query::BoardAtom>,
) -> Option<&chessdb::query::ExactPosition> {
    use chessdb::query::{BoardAtom, Expr};
    match expr {
        Expr::Atom(BoardAtom::Exact(k)) => Some(k),
        Expr::All(children) => children.iter().find_map(required_board),
        _ => None,
    }
}
fn required_exact(
    expr: &chessdb::query::Expr<chessdb::query::RecordAtom>,
) -> Option<&chessdb::query::ExactPosition> {
    use chessdb::query::{Expr, RecordAtom};
    match expr {
        Expr::Atom(RecordAtom::Exists(p)) => required_board(&p.expression),
        Expr::All(children) => children.iter().find_map(required_exact),
        _ => None,
    }
}
fn shared_key(target: &chessdb::query::ExactPosition) -> Option<Key> {
    let full = target.key();
    let mut out = [0u8; 40];
    for i in 0..12 {
        let mut bb = u64::from_le_bytes(full[i * 8..i * 8 + 8].try_into().unwrap());
        while bb != 0 {
            let sq = bb.trailing_zeros() as usize;
            bb &= bb - 1;
            let shift = (sq % 2) * 4;
            if out[sq / 2] & (15 << shift) != 0 {
                return None;
            }
            out[sq / 2] |= (i as u8 + 1) << shift;
        }
    }
    out[32..].copy_from_slice(&full[96..]);
    Some(out)
}
/// Candidate-only, not membership truth. The authoritative query evaluator
/// still checks scope, move labels, persistence, metadata and record kind.
/// Stop a speculative scan as soon as its bounded candidate budget is full.
pub(super) fn query_candidates(
    p: &Pinned<'_>,
    query: &chessdb::query::Query,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    let Some(target) = required_exact(query.expression()) else {
        return Ok(None);
    };
    let Some(k) = shared_key(target) else {
        return Ok(None);
    };
    let Some(s) = seal(p.tables, p.tx, p.sid)? else {
        return Ok(None);
    };
    // Full traversal is generally worse for dense or very small databases.
    let records = p.count()?;
    if records < 1024 {
        return Ok(None);
    }
    let limit = (records / 4).min(65536) as usize;
    let mut ids = Vec::new();
    if s.keys.contains(&k) {
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, &hot_prefix(&k))
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (_, group) = hot_parts(rk)?;
            let mut mask = u128::from_le_bytes(v.try_into().map_err(bad)?);
            if mask == 0 {
                return Err(bad("research empty hot block"));
            }
            while mask != 0 {
                let i = mask.trailing_zeros();
                mask &= mask - 1;
                if ids.len() >= limit {
                    return Ok(None);
                }
                ids.push(GameId(group * 128 + u64::from(i)));
            }
        }
    } else {
        let h = hash(&k);
        for row in p.tables.meta.prefix_iter(p.tx, COLD).map_err(io)? {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (group, m) = cold_parts(rk)?;
            let view = View::decode(v, m)?;
            let mask = view.mask(h, m);
            let mut active = view.active;
            let mut rank = 0;
            while active != 0 {
                let i = active.trailing_zeros();
                active &= active - 1;
                if mask & (1u64 << rank) != 0 {
                    if ids.len() >= limit {
                        return Ok(None);
                    }
                    ids.push(GameId(group * 64 + u64::from(i)));
                }
                rank += 1;
            }
        }
        ids.sort_unstable();
    }
    if !ids.windows(2).all(|w| w[0] < w[1]) {
        return Err(bad("research duplicate candidates"));
    }
    Ok(Some(ids))
}
pub(super) fn verify(p: &Pinned<'_>, c: &Cancel) -> Result<usize> {
    let s = seal(p.tables, p.tx, p.sid)?.ok_or_else(|| bad("research hybrid not current"))?;
    let mut expected_hot: BTreeMap<Vec<u8>, u128> = BTreeMap::new();
    let mut expected_cold: BTreeSet<(Vec<u8>, u32)> = BTreeSet::new();
    let mut count = 0;
    for id in p.tables.ids(p.tx)? {
        c.check()?;
        let g = p.tables.game(p.tx, id)?;
        let keys = keys(&g, c)?;
        let sig = signature(&keys);
        let k = cold_key(id, sig.len());
        let lane = (id.0 % 64) as u32;
        let v = p
            .tables
            .meta
            .get(p.tx, &k)
            .map_err(io)?
            .ok_or_else(|| bad("research missing cold block"))?;
        let view = View::decode(v, sig.len())?;
        if view.active & (1u64 << lane) == 0 {
            return Err(bad("research missing cold lane"));
        }
        let rank = (view.active & low(lane)).count_ones();
        for (i, &bit) in sig.iter().enumerate() {
            if (view.slice(i) & (1u64 << rank) != 0) != bit {
                return Err(bad("research cold signature mismatch"));
            }
        }
        expected_cold.insert((k, lane));
        for k in s.keys.intersection(&keys) {
            *expected_hot.entry(hot_key(k, id)).or_default() |= 1u128 << (id.0 % 128);
        }
        count += 1;
    }
    let mut digest = [0; 32];
    for row in p.tables.meta.prefix_iter(p.tx, COLD).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let (_, m) = cold_parts(k)?;
        let view = View::decode(v, m)?;
        let mut active = view.active;
        while active != 0 {
            let lane = active.trailing_zeros();
            active &= active - 1;
            if !expected_cold.remove(&(k.to_vec(), lane)) {
                return Err(bad("research orphan cold lane"));
            }
        }
        for i in 0..m {
            if view.slice(i) & !low(view.active.count_ones()) != 0 {
                return Err(bad("research cold padding"));
            }
        }
        xor_record(&mut digest, 66, k, v);
    }
    for row in p.tables.meta.prefix_iter(p.tx, HOT).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let _ = hot_parts(k)?;
        if expected_hot
            .remove(k)
            .map(|v| v.to_le_bytes())
            .as_ref()
            .map(|v| v.as_slice())
            != Some(v)
        {
            return Err(bad("research hot mismatch"));
        }
        xor_record(&mut digest, 66, k, v);
    }
    if !expected_cold.is_empty() || !expected_hot.is_empty() || digest != s.digest {
        return Err(bad("research hybrid verification"));
    }
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lane_edits() {
        let a = vec![true, false, true];
        let b = vec![false, true, true];
        let mut v = None;
        for i in (0..64).rev() {
            v = change_lane(v.as_deref(), 3, i, None, Some(&a)).unwrap();
        }
        let view = View::decode(v.as_ref().unwrap(), 3).unwrap();
        assert_eq!(view.active, u64::MAX);
        assert_eq!(view.slice(0), u64::MAX);
        v = change_lane(v.as_deref(), 3, 63, Some(&a), Some(&b)).unwrap();
        v = change_lane(v.as_deref(), 3, 0, Some(&a), None).unwrap();
        let view = View::decode(v.as_ref().unwrap(), 3).unwrap();
        assert_eq!(view.active, u64::MAX - 1);
        assert_eq!(view.slice(1), 1u64 << 62);
        v = change_lane(v.as_deref(), 3, 0, None, Some(&a)).unwrap();
        let view = View::decode(v.as_ref().unwrap(), 3).unwrap();
        assert_eq!(view.slice(1), 1u64 << 63);
        for i in 0..64 {
            v = change_lane(
                v.as_deref(),
                3,
                i,
                Some(if i == 63 { &b } else { &a }),
                None,
            )
            .unwrap();
        }
        assert!(v.is_none());
    }
}
