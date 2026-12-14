//! Research-only same-transaction accelerator. Not a supported profile.
//! Fixed ID groups and capacity classes allow bounded lane replacement.
//! Never use a stale generation, a hash match, or an omitted key as proof.
use super::*;
use plybyte_index::Index;
use std::collections::BTreeSet;
type Key = [u8; 40];
const SEAL: &[u8] = b"research-hybrid-v3-state";
const COLD: &[u8] = b"research-hybrid-v3/c/";
const HOT: &[u8] = b"research-hybrid-v3/h/";
const MAX_POS: usize = 1_048_576;
const BITS: usize = 12;
const PROBES: usize = 8;
const MAX_HOT: usize = 512;
const GROUP: u64 = 512;
const HOT_GROUP: u64 = 65536;
const MAX_GROUP_BUILD_BYTES: usize = 64 * 1024 * 1024;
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
    k.extend((id.0 / GROUP).to_be_bytes());
    k.extend((m as u32).to_be_bytes());
    k
}
fn cold_parts(k: &[u8]) -> Result<(u64, usize)> {
    if k.len() != COLD.len() + 12 || !k.starts_with(COLD) {
        return Err(bad("research cold key"));
    }
    let group = u64::from_be_bytes(k[COLD.len()..COLD.len() + 8].try_into().unwrap());
    let m = u32::from_be_bytes(k[COLD.len() + 8..].try_into().unwrap()) as usize;
    if group > u64::MAX / GROUP || m == 0 || m > class(MAX_POS) * BITS || m % (16 * BITS) != 0 {
        return Err(bad("research cold key bounds"));
    }
    Ok((group, m))
}
fn hot_key(k: &Key, id: GameId) -> Vec<u8> {
    let mut out = HOT.to_vec();
    out.extend(k);
    out.extend((id.0 / HOT_GROUP).to_be_bytes());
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
    if group > u64::MAX / HOT_GROUP {
        return Err(bad("research hot group"));
    }
    Ok((k[HOT.len()..HOT.len() + 40].try_into().unwrap(), group))
}
// Stable 512-ID shard, sorted u16 lane offsets, bit-packed dense slices.
// A sparse class pays only two bytes per active lane, not a full shard bitmap.
// The maximum block is bounded independently of total database size.
struct View<'a> {
    lanes: &'a [u8],
    count: usize,
    width: usize,
    body: &'a [u8],
}
impl<'a> View<'a> {
    fn decode(v: &'a [u8], m: usize) -> Result<Self> {
        if v.len() < 2 {
            return Err(bad("research cold block"));
        }
        let count = u16::from_le_bytes(v[..2].try_into().unwrap()) as usize;
        if count == 0 || count > GROUP as usize {
            return Err(bad("research cold lane count"));
        }
        let width = count.div_ceil(8);
        if v.len() != 2 + 2 * count + m * width {
            return Err(bad("research cold block size"));
        }
        let lanes = &v[2..2 + 2 * count];
        let view = Self {
            lanes,
            count,
            width,
            body: &v[2 + 2 * count..],
        };
        let mut previous = None;
        for i in 0..count {
            let lane = view.lane(i);
            if lane >= GROUP as u32 || previous.is_some_and(|p| p >= lane) {
                return Err(bad("research cold lane order"));
            }
            previous = Some(lane);
        }
        Ok(view)
    }
    fn lane(&self, i: usize) -> u32 {
        u32::from(u16::from_le_bytes(
            self.lanes[2 * i..2 * i + 2].try_into().unwrap(),
        ))
    }
    fn rank(&self, lane: u32) -> std::result::Result<usize, usize> {
        let mut lo = 0;
        let mut hi = self.count;
        while lo < hi {
            let mid = (lo + hi) / 2;
            match self.lane(mid).cmp(&lane) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok(mid),
            }
        }
        Err(lo)
    }
    fn slice(&self, p: usize) -> &[u8] {
        &self.body[p * self.width..(p + 1) * self.width]
    }
    fn bit(&self, p: usize, rank: usize) -> bool {
        self.slice(p)[rank / 8] & (1 << (rank % 8)) != 0
    }
    fn valid_padding(&self, p: usize) -> bool {
        self.count % 8 == 0 || self.slice(p)[self.width - 1] >> (self.count % 8) == 0
    }
    fn visit_matches(
        &self,
        h: u64,
        m: usize,
        mut visit: impl FnMut(u32) -> Result<bool>,
    ) -> Result<bool> {
        let mut mask = [255u8; GROUP as usize / 8];
        for p in probes(h, m) {
            let mut any = false;
            for (a, b) in mask[..self.width].iter_mut().zip(self.slice(p)) {
                *a &= *b;
                any |= *a != 0;
            }
            if !any {
                return Ok(true);
            }
        }
        for (i, b) in mask[..self.width].iter().enumerate() {
            let mut b = *b;
            while b != 0 {
                let r = i * 8 + b.trailing_zeros() as usize;
                b &= b - 1;
                if r >= self.count {
                    return Err(bad("research cold padding"));
                }
                if !visit(self.lane(r))? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}
fn encode_block(m: usize, lanes: &[(u32, Vec<bool>)]) -> Vec<u8> {
    assert!(!lanes.is_empty() && lanes.len() <= GROUP as usize);
    let n = lanes.len();
    let width = n.div_ceil(8);
    let mut out = (n as u16).to_le_bytes().to_vec();
    for (lane, _) in lanes {
        out.extend((*lane as u16).to_le_bytes());
    }
    let offset = out.len();
    out.resize(offset + m * width, 0);
    for (rank, (_, bits)) in lanes.iter().enumerate() {
        assert_eq!(bits.len(), m);
        for (i, &bit) in bits.iter().enumerate() {
            if bit {
                out[offset + i * width + rank / 8] |= 1 << (rank % 8);
            }
        }
    }
    out
}
fn change_lane(
    old: Option<&[u8]>,
    m: usize,
    lane: u32,
    remove: Option<&[bool]>,
    add: Option<&[bool]>,
) -> Result<Option<Vec<u8>>> {
    let old = old.map(|v| View::decode(v, m)).transpose()?;
    let found = old.as_ref().map_or(Err(0), |v| v.rank(lane));
    if found.is_ok() != remove.is_some() {
        return Err(bad("research cold lane membership"));
    }
    let rank = found.unwrap_or_else(|r| r);
    let old_count = old.as_ref().map_or(0, |v| v.count);
    let count = old_count - usize::from(remove.is_some()) + usize::from(add.is_some());
    if count == 0 {
        if let (Some(v), Some(prior)) = (&old, remove) {
            for p in 0..m {
                if v.bit(p, rank) != prior[p] || !v.valid_padding(p) {
                    return Err(bad("research cold prior signature"));
                }
            }
        }
        return Ok(None);
    }
    let width = count.div_ceil(8);
    let mut out = (count as u16).to_le_bytes().to_vec();
    for i in 0..old_count + 1 {
        if i == rank {
            if add.is_some() {
                out.extend((lane as u16).to_le_bytes());
            }
            if remove.is_some() {
                continue;
            }
        }
        if i < old_count {
            out.extend((old.as_ref().unwrap().lane(i) as u16).to_le_bytes());
        }
    }
    let offset = out.len();
    out.resize(offset + m * width, 0);
    for p in 0..m {
        if let Some(v) = &old {
            if !v.valid_padding(p) || remove.is_some_and(|r| v.bit(p, rank) != r[p]) {
                return Err(bad("research cold prior signature"));
            }
            let src = v.slice(p);
            let dst = &mut out[offset + p * width..offset + (p + 1) * width];
            // Preserve unchanged prefix bytes. Only shift the suffix if
            // the number of active lanes changes.
            let prefix = rank / 8;
            dst[..prefix].copy_from_slice(&src[..prefix]);
            if remove.is_some() == add.is_some() {
                dst[prefix..].copy_from_slice(&src[prefix..]);
                if let Some(new) = add {
                    let bit = 1u8 << (rank % 8);
                    dst[prefix] = (dst[prefix] & !bit) | if new[p] { bit } else { 0 };
                }
            } else if add.is_some() {
                let mask = (1u8 << (rank % 8)) - 1;
                let first = src.get(prefix).copied().unwrap_or(0);
                dst[prefix] = (first & mask)
                    | ((first & !mask) << 1)
                    | ((add.unwrap()[p] as u8) << (rank % 8));
                for j in prefix + 1..width {
                    dst[j] = (src.get(j).copied().unwrap_or(0) << 1)
                        | (src.get(j - 1).copied().unwrap_or(0) >> 7);
                }
            } else if prefix < width {
                let mask = (1u8 << (rank % 8)) - 1;
                dst[prefix] = (src[prefix] & mask)
                    | ((src[prefix] >> 1) & !mask)
                    | (src.get(prefix + 1).copied().unwrap_or(0) << 7);
                for j in prefix + 1..width {
                    dst[j] = (src[j] >> 1) | (src.get(j + 1).copied().unwrap_or(0) << 7);
                }
            }
        } else if add.unwrap()[p] {
            out[offset + p * width] = 1;
        }
    }
    Ok(Some(out))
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
        (id.0 % GROUP) as u32,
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
        let mut members = tables
            .meta
            .get(t, &dk)
            .map_err(io)?
            .map(research_metadata::decode)
            .transpose()?
            .unwrap_or_default();
        let lane = (id.0 % HOT_GROUP) as u16;
        match (members.binary_search(&lane), old, new) {
            (Ok(i), true, false) => {
                members.remove(i);
            }
            (Err(i), false, true) => members.insert(i, lane),
            _ => return Err(bad("research hot membership")),
        }
        if members.is_empty() {
            write_row(tables, t, s, &dk, None)?;
        } else {
            let v = research_metadata::encode(&members);
            write_row(tables, t, s, &dk, Some(&v))?;
        }
    }
    Ok(())
}
pub(super) fn configure(
    tables: Tables,
    t: &mut RwTxn,
    sid: Snapshot,
    starts: &[Start],
    auto_hot: usize,
    c: &Cancel,
) -> Result<()> {
    if starts.len() > MAX_HOT || auto_hot > MAX_HOT {
        return Err(Error::Invalid("research hot limit".into()));
    }
    if tables.meta.get(t, SEAL).map_err(io)?.is_some() {
        return Err(Error::Invalid(
            "research hybrid already configured; use fresh copy".into(),
        ));
    }
    let mut selected = starts
        .iter()
        .map(Index::compact_key)
        .collect::<Result<BTreeSet<_>>>()?;
    let ids = tables.ids(t)?;
    if auto_hot > selected.len() {
        // At most 512 evenly spaced samples, at most 17 mainline positions
        // each. Exact full-game hot memberships are built in a later pass.
        let mut frequency: BTreeMap<Key, u32> = BTreeMap::new();
        let step = ids.len().max(1).div_ceil(512);
        for &id in ids.iter().step_by(step).take(512) {
            c.check()?;
            let mut g = tables.game(t, id)?;
            g.line.moves.truncate(16);
            g.header.mainline_plies = g.line.moves.len() as u32;
            let mut sample = BTreeSet::new();
            Index::visit_game_positions(&g, Scope::Mainline, c, |k, hit| {
                if hit.ply <= 16 {
                    sample.insert(k);
                }
                Ok(())
            })?;
            for k in sample {
                *frequency.entry(k).or_default() += 1;
            }
        }
        let mut ranked: Vec<_> = frequency.into_iter().collect();
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, _) in ranked {
            if selected.len() >= auto_hot {
                break;
            }
            selected.insert(k);
        }
    }
    let mut s = Seal {
        generation: sid.generation,
        keys: selected,
        digest: [0; 32],
    };
    // Build each group once, avoiding repeated full-block rewrites.
    let mut group = None;
    let mut group_bytes = 0usize;
    let mut cold: BTreeMap<usize, Vec<(u32, Vec<bool>)>> = BTreeMap::new();
    let mut hot: BTreeMap<Vec<u8>, Vec<u16>> = BTreeMap::new();
    let mut hot_group = None;
    let flush_cold = |tables: Tables,
                      t: &mut RwTxn,
                      s: &mut Seal,
                      group: u64,
                      cold: &mut BTreeMap<usize, Vec<(u32, Vec<bool>)>>|
     -> Result<()> {
        for (m, lanes) in std::mem::take(cold) {
            c.check()?;
            let k = cold_key(GameId(group * GROUP), m);
            let v = encode_block(m, &lanes);
            write_row(tables, t, s, &k, Some(&v))?;
        }
        Ok(())
    };
    let flush_hot = |tables: Tables,
                     t: &mut RwTxn,
                     s: &mut Seal,
                     hot: &mut BTreeMap<Vec<u8>, Vec<u16>>|
     -> Result<()> {
        for (k, ids) in std::mem::take(hot) {
            c.check()?;
            let v = research_metadata::encode(&ids);
            write_row(tables, t, s, &k, Some(&v))?;
        }
        Ok(())
    };
    for id in ids {
        c.check()?;
        let g = id.0 / GROUP;
        let hg = id.0 / HOT_GROUP;
        if group.is_some_and(|previous| previous != g) {
            flush_cold(tables, t, &mut s, group.unwrap(), &mut cold)?;
            group_bytes = 0;
        }
        if hot_group.is_some_and(|previous| previous != hg) {
            flush_hot(tables, t, &mut s, &mut hot)?;
        }
        group = Some(g);
        hot_group = Some(hg);
        let positions = keys(&tables.game(t, id)?, c)?;
        let sig = signature(&positions);
        group_bytes = group_bytes
            .checked_add(sig.len())
            .ok_or_else(|| bad("research hybrid group size"))?;
        if group_bytes > MAX_GROUP_BUILD_BYTES {
            return Err(Error::Invalid("research hybrid group build budget".into()));
        }
        cold.entry(sig.len())
            .or_default()
            .push(((id.0 % GROUP) as u32, sig));
        for k in s.keys.intersection(&positions) {
            hot.entry(hot_key(k, id))
                .or_default()
                .push((id.0 % HOT_GROUP) as u16);
        }
    }
    if let Some(g) = group {
        flush_cold(tables, t, &mut s, g, &mut cold)?;
    }
    flush_hot(tables, t, &mut s, &mut hot)?;
    write_seal(tables, t, &s)
}
pub(super) fn hot_count(p: &Pinned<'_>) -> Result<usize> {
    Ok(seal(p.tables, p.tx, p.sid)?.map_or(0, |s| s.keys.len()))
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
            let members = research_metadata::decode(v)?;
            ids.extend(
                members
                    .into_iter()
                    .map(|i| GameId(group * HOT_GROUP + u64::from(i))),
            );
        }
    } else {
        let h = hash(&k);
        for row in p.tables.meta.prefix_iter(p.tx, COLD).map_err(io)? {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (group, m) = cold_parts(rk)?;
            let view = View::decode(v, m)?;
            view.visit_matches(h, m, |lane| {
                let id = GameId(group * GROUP + u64::from(lane));
                if keys(&p.tables.game(p.tx, id)?, c)?.contains(&k) {
                    ids.push(id);
                }
                Ok(true)
            })?;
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
fn required_board<'a>(
    expr: &'a chessdb::query::Expr<chessdb::query::BoardAtom>,
    out: &mut Vec<&'a chessdb::query::ExactPosition>,
) {
    use chessdb::query::{BoardAtom, Expr};
    if out.len() >= 4 {
        return;
    }
    match expr {
        Expr::Atom(BoardAtom::Exact(k)) => out.push(k),
        Expr::All(children) => {
            for x in children {
                required_board(x, out);
            }
        }
        _ => {}
    }
}
fn required_exact<'a>(
    expr: &'a chessdb::query::Expr<chessdb::query::RecordAtom>,
    out: &mut Vec<&'a chessdb::query::ExactPosition>,
) {
    use chessdb::query::{Expr, RecordAtom};
    if out.len() >= 4 {
        return;
    }
    match expr {
        Expr::Atom(RecordAtom::Exists(p)) => required_board(&p.expression, out),
        Expr::All(children) => {
            for x in children {
                required_exact(x, out);
            }
        }
        _ => {}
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
    let mut targets = Vec::new();
    required_exact(query.expression(), &mut targets);
    if targets.is_empty() {
        return Ok(None);
    }
    let Some(s) = seal(p.tables, p.tx, p.sid)? else {
        return Ok(None);
    };
    let records = p.count()?;
    if records < 1024 {
        return Ok(None);
    }
    let mut best: Option<Vec<GameId>> = None;
    let mut seen = BTreeSet::new();
    for target in targets {
        let Some(k) = shared_key(target) else {
            continue;
        };
        if !seen.insert(k) {
            continue;
        }
        let limit = best
            .as_ref()
            .map_or((records / 4).min(65536) as usize, Vec::len);
        if limit == 0 {
            break;
        }
        if let Some(ids) = collect_candidates(p, &s, &k, limit, c)? {
            best = Some(ids);
        }
    }
    Ok(best)
}
pub(super) fn exact_candidates(
    p: &Pinned<'_>,
    target: &chessdb::query::ExactPosition,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    let Some(k) = shared_key(target) else {
        return Ok(None);
    };
    let Some(s) = seal(p.tables, p.tx, p.sid)? else {
        return Ok(None);
    };
    let records = p.count()?;
    if records < 1024 {
        return Ok(None);
    }
    collect_candidates(p, &s, &k, (records / 4).min(65536) as usize, c)
}
fn collect_candidates(
    p: &Pinned<'_>,
    s: &Seal,
    k: &Key,
    limit: usize,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    let mut ids = Vec::new();
    if s.keys.contains(k) {
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, &hot_prefix(k))
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (_, group) = hot_parts(rk)?;
            let members = research_metadata::decode(v)?;
            if ids.len() + members.len() > limit {
                return Ok(None);
            }
            ids.extend(
                members
                    .into_iter()
                    .map(|i| GameId(group * HOT_GROUP + u64::from(i))),
            );
        }
    } else {
        let h = hash(k);
        for row in p.tables.meta.prefix_iter(p.tx, COLD).map_err(io)? {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (group, m) = cold_parts(rk)?;
            let view = View::decode(v, m)?;
            if !view.visit_matches(h, m, |lane| {
                if ids.len() >= limit {
                    return Ok(false);
                }
                ids.push(GameId(group * GROUP + u64::from(lane)));
                Ok(true)
            })? {
                return Ok(None);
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
    let mut expected_hot: BTreeMap<Vec<u8>, Vec<u16>> = BTreeMap::new();
    let mut expected_cold: BTreeSet<(Vec<u8>, u32)> = BTreeSet::new();
    let mut count = 0;
    for id in p.tables.ids(p.tx)? {
        c.check()?;
        let g = p.tables.game(p.tx, id)?;
        let keys = keys(&g, c)?;
        let sig = signature(&keys);
        let k = cold_key(id, sig.len());
        let lane = (id.0 % GROUP) as u32;
        let v = p
            .tables
            .meta
            .get(p.tx, &k)
            .map_err(io)?
            .ok_or_else(|| bad("research missing cold block"))?;
        let view = View::decode(v, sig.len())?;
        let rank = view
            .rank(lane)
            .map_err(|_| bad("research missing cold lane"))?;
        for (i, &bit) in sig.iter().enumerate() {
            if view.bit(i, rank) != bit {
                return Err(bad("research cold signature mismatch"));
            }
        }
        expected_cold.insert((k, lane));
        for k in s.keys.intersection(&keys) {
            expected_hot
                .entry(hot_key(k, id))
                .or_default()
                .push((id.0 % HOT_GROUP) as u16);
        }
        count += 1;
    }
    let mut digest = [0; 32];
    for row in p.tables.meta.prefix_iter(p.tx, COLD).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let (_, m) = cold_parts(k)?;
        let view = View::decode(v, m)?;
        for rank in 0..view.count {
            if !expected_cold.remove(&(k.to_vec(), view.lane(rank))) {
                return Err(bad("research orphan cold lane"));
            }
        }
        for i in 0..m {
            if !view.valid_padding(i) {
                return Err(bad("research cold padding"));
            }
        }
        xor_record(&mut digest, 66, k, v);
    }
    for row in p.tables.meta.prefix_iter(p.tx, HOT).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let _ = hot_parts(k)?;
        if expected_hot.remove(k) != Some(research_metadata::decode(v)?) {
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
        let mut model = BTreeMap::new();
        for i in (0..GROUP as u32).rev() {
            v = change_lane(v.as_deref(), 3, i, None, Some(&a)).unwrap();
            model.insert(i, a.clone());
            let lanes: Vec<_> = model.iter().map(|(k, v)| (*k, v.clone())).collect();
            assert_eq!(v.as_ref().unwrap(), &encode_block(3, &lanes));
        }
        for i in [0, 7, 8, 63, 64, 127, 255, 256, 511] {
            v = change_lane(v.as_deref(), 3, i, Some(&a), Some(&b)).unwrap();
            model.insert(i, b.clone());
            let lanes: Vec<_> = model.iter().map(|(k, v)| (*k, v.clone())).collect();
            assert_eq!(v.as_ref().unwrap(), &encode_block(3, &lanes));
        }
        for i in [511, 0, 257, 8, 7] {
            let old = model.remove(&i).unwrap();
            v = change_lane(v.as_deref(), 3, i, Some(&old), None).unwrap();
            let lanes: Vec<_> = model.iter().map(|(k, v)| (*k, v.clone())).collect();
            assert_eq!(v.as_ref().unwrap(), &encode_block(3, &lanes));
            v = change_lane(v.as_deref(), 3, i, None, Some(&old)).unwrap();
            model.insert(i, old);
            let lanes: Vec<_> = model.iter().map(|(k, v)| (*k, v.clone())).collect();
            assert_eq!(v.as_ref().unwrap(), &encode_block(3, &lanes));
        }
        for i in (0..GROUP as u32)
            .step_by(2)
            .chain((1..GROUP as u32).step_by(2))
        {
            let old = model.remove(&i).unwrap();
            v = change_lane(v.as_deref(), 3, i, Some(&old), None).unwrap();
            let lanes: Vec<_> = model.iter().map(|(k, v)| (*k, v.clone())).collect();
            if lanes.is_empty() {
                assert!(v.is_none());
            } else {
                assert_eq!(v.as_ref().unwrap(), &encode_block(3, &lanes));
            }
        }
    }
}
