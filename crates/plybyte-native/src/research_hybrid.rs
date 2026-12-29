//! Research-only same-transaction accelerator. Not a supported profile.
//! Fixed ID groups and capacity classes allow bounded lane replacement.
//! Never use a stale generation, a hash match, or an omitted key as proof.
use super::*;
#[path = "research_routing.rs"]
mod routing;
use plybyte_index::Index;
use std::collections::BTreeSet;
type Key = [u8; 40];
const ROW_GROUP: u64 = 4096;
const MAX_ROW_KEYS: usize = 16;
type First = (u32, Option<u16>);
type Row = (u16, First);
const MAX_POS: usize = 1_048_576;
const BITS: usize = 12;
const PROBES: usize = 8;
const MAX_HOT: usize = 512;
const GROUP: u64 = 512;
const HOT_GROUP: u64 = 65536;
const MAX_GROUP_BUILD_BYTES: usize = 64 * 1024 * 1024;
#[derive(Clone)]
pub(super) struct Seal {
    lane: AccelLane,
    generation: u64,
    keys: BTreeSet<Key>,
    row_keys: BTreeSet<Key>,
    routed: bool,
    pending: BTreeMap<(u32, u64), bool>,
    digest: [u8; 32],
}
#[derive(Clone, Copy)]
struct SealView<'a> {
    lane: AccelLane,
    keys: &'a [u8],
    row_keys: &'a [u8],
    routed: bool,
}
impl SealView<'_> {
    fn contains(raw: &[u8], key: &Key) -> bool {
        let (mut l, mut r) = (0, raw.len() / 40);
        while l < r {
            let m = l + (r - l) / 2;
            match raw[m * 40..(m + 1) * 40].cmp(key.as_slice()) {
                std::cmp::Ordering::Less => l = m + 1,
                std::cmp::Ordering::Greater => r = m,
                std::cmp::Ordering::Equal => return true,
            }
        }
        false
    }
    fn hot(self, k: &Key) -> bool {
        Self::contains(self.keys, k)
    }
    fn first(self, k: &Key) -> bool {
        Self::contains(self.row_keys, k)
    }
}
fn view<'a>(
    tables: Tables,
    t: &'a RoTxn,
    sid: Snapshot,
    lane: AccelLane,
) -> Result<Option<SealView<'a>>> {
    let Some(v) = tables.meta.get(t, lane.hybrid_seal()).map_err(io)? else {
        return Ok(None);
    };
    if v.len() < 45 {
        return Err(bad("adaptive hybrid seal shape"));
    }
    if u64::from_le_bytes(v[..8].try_into().unwrap()) != sid.generation {
        return Ok(None);
    }
    let n = u16::from_le_bytes(v[40..42].try_into().unwrap()) as usize;
    let r = u16::from_le_bytes(v[42..44].try_into().unwrap()) as usize;
    if n > MAX_HOT || r > MAX_ROW_KEYS || v[44] > 1 || v.len() != 45 + 40 * (n + r) {
        return Err(bad("adaptive hybrid seal shape"));
    }
    Ok(Some(SealView {
        lane,
        keys: &v[45..45 + 40 * n],
        row_keys: &v[45 + 40 * n..],
        routed: v[44] != 0,
    }))
}
pub(super) fn seal(
    tables: Tables,
    t: &RoTxn,
    sid: Snapshot,
    lane: AccelLane,
) -> Result<Option<Seal>> {
    let Some(v) = tables.meta.get(t, lane.hybrid_seal()).map_err(io)? else {
        return Ok(None);
    };
    if v.len() < 45 {
        return Err(bad("adaptive hybrid seal shape"));
    }
    let generation = u64::from_le_bytes(v[..8].try_into().unwrap());
    if generation != sid.generation {
        return Ok(None);
    }
    let n = u16::from_le_bytes(v[40..42].try_into().unwrap()) as usize;
    let r = u16::from_le_bytes(v[42..44].try_into().unwrap()) as usize;
    if n > MAX_HOT || r > MAX_ROW_KEYS || v[44] > 1 || v.len() != 45 + 40 * (n + r) {
        return Err(bad("adaptive hybrid seal shape"));
    }
    let keys: BTreeSet<Key> = v[45..45 + 40 * n]
        .chunks_exact(40)
        .map(|k| k.try_into().unwrap())
        .collect();
    let row_keys: BTreeSet<Key> = v[45 + 40 * n..]
        .chunks_exact(40)
        .map(|k| k.try_into().unwrap())
        .collect();
    let ordered = |raw: &[u8]| {
        raw.chunks_exact(40)
            .zip(raw.chunks_exact(40).skip(1))
            .all(|(a, b)| a < b)
    };
    if !ordered(&v[45..45 + 40 * n])
        || !ordered(&v[45 + 40 * n..])
        || keys.len() != n
        || row_keys.len() != r
        || !row_keys.is_subset(&keys)
    {
        return Err(bad("adaptive hybrid selection"));
    }
    Ok(Some(Seal {
        lane,
        generation,
        keys,
        row_keys,
        routed: v[44] != 0,
        pending: BTreeMap::new(),
        digest: v[8..40].try_into().unwrap(),
    }))
}
pub(super) fn clear(tables: Tables, t: &mut RwTxn, lane: AccelLane, c: &Cancel) -> Result<()> {
    tables.meta.delete(t, lane.hybrid_seal()).map_err(io)?;
    for prefix in [
        lane.hybrid_cold(),
        lane.hybrid_hot(),
        lane.hybrid_rows(),
        lane.route_prefix(),
        lane.route_delta(),
    ] {
        clear_meta_prefix(tables, t, prefix, c)?;
    }
    Ok(())
}
fn write_seal(tables: Tables, t: &mut RwTxn, s: &Seal) -> Result<()> {
    if !s.pending.is_empty() {
        return Err(bad("unflushed routing changes"));
    }
    let mut v = s.generation.to_le_bytes().to_vec();
    v.extend(s.digest);
    v.extend((s.keys.len() as u16).to_le_bytes());
    v.extend((s.row_keys.len() as u16).to_le_bytes());
    v.push(u8::from(s.routed));
    for k in s.keys.iter().chain(s.row_keys.iter()) {
        v.extend(k);
    }
    tables.meta.put(t, s.lane.hybrid_seal(), &v).map_err(io)
}

pub(super) fn finish_updates(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    c: &Cancel,
) -> Result<()> {
    routing::flush(tables, t, s, c)
}
pub(super) fn finish(tables: Tables, t: &mut RwTxn, mut s: Seal, sid: Snapshot) -> Result<()> {
    s.generation = sid.generation;
    write_seal(tables, t, &s)
}
#[cfg(feature = "research")]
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
fn observations(
    g: &Game,
    selected: &BTreeSet<Key>,
    c: &Cancel,
) -> Result<(BTreeSet<Key>, BTreeMap<Key, First>)> {
    observations_with(g, selected, c, |_| {})
}
fn observations_with(
    g: &Game,
    selected: &BTreeSet<Key>,
    c: &Cancel,
    mut observe: impl FnMut(&Key),
) -> Result<(BTreeSet<Key>, BTreeMap<Key, First>)> {
    let mut all = BTreeSet::new();
    let mut first = BTreeMap::new();
    Index::visit_game_positions(g, Scope::AllVariations, c, |k, h| {
        observe(&k);
        all.insert(k);
        if all.len() > MAX_POS {
            return Err(Error::Invalid("research hybrid position limit".into()));
        }
        if h.variation.is_empty() && selected.contains(&k) {
            let item = first.entry(k).or_insert((h.ply, h.next));
            if h.ply < item.0 {
                *item = (h.ply, h.next);
            }
        }
        Ok(())
    })?;
    Ok((all, first))
}
fn row_prefix(lane: AccelLane, k: &Key) -> Vec<u8> {
    let mut out = lane.hybrid_rows().to_vec();
    out.extend(k);
    out
}
fn row_key(lane: AccelLane, k: &Key, id: GameId) -> Vec<u8> {
    let mut out = row_prefix(lane, k);
    out.extend((id.0 / ROW_GROUP).to_be_bytes());
    out
}
fn row_parts(lane: AccelLane, k: &[u8]) -> Result<(Key, u64)> {
    let rows = lane.hybrid_rows();
    if !k.starts_with(rows) || k.len() != rows.len() + 48 {
        return Err(bad("adaptive first row key"));
    }
    let group = u64::from_be_bytes(k[rows.len() + 40..].try_into().unwrap());
    if group > u64::MAX / ROW_GROUP {
        return Err(bad("adaptive first row group"));
    }
    Ok((k[rows.len()..rows.len() + 40].try_into().unwrap(), group))
}
// Small varints bound both payload and decode time. The first lane is
// absolute, later lanes are positive deltas. Ply/presence use a u64.
fn push_var(out: &mut Vec<u8>, mut v: u64) {
    while v >= 128 {
        out.push((v as u8 & 127) | 128);
        v >>= 7;
    }
    out.push(v as u8);
}
fn read_var(v: &[u8], at: &mut usize) -> Result<u64> {
    let mut out = 0;
    for shift in (0..=63).step_by(7) {
        let b = *v
            .get(*at)
            .ok_or_else(|| bad("research first row truncated"))?;
        *at += 1;
        if shift == 63 && b > 1 {
            return Err(bad("research first row varint"));
        }
        out |= u64::from(b & 127) << shift;
        if b & 128 == 0 {
            if shift > 0 && b == 0 {
                return Err(bad("research first row noncanonical"));
            }
            return Ok(out);
        }
    }
    Err(bad("research first row varint"))
}
fn encode_rows(rows: &[Row]) -> Vec<u8> {
    assert!(
        !rows.is_empty()
            && rows.len() <= ROW_GROUP as usize
            && rows.windows(2).all(|w| w[0].0 < w[1].0)
    );
    let mut out = (rows.len() as u16).to_le_bytes().to_vec();
    out.extend(rows.iter().map(|r| r.1 .0).max().unwrap().to_le_bytes());
    let mut last = 0;
    for &(lane, (ply, next)) in rows {
        push_var(&mut out, u64::from(lane - last));
        last = lane;
        push_var(&mut out, u64::from(ply) * 2 + u64::from(next.is_some()));
        if let Some(next) = next {
            out.extend(next.to_le_bytes());
        }
    }
    out
}
fn row_count(v: &[u8]) -> Result<usize> {
    if v.len() < 8 || v.len() > 6 + ROW_GROUP as usize * 9 {
        return Err(bad("research first row size"));
    }
    let n = u16::from_le_bytes(v[..2].try_into().unwrap()) as usize;
    if n == 0 || n > ROW_GROUP as usize {
        return Err(bad("research first row count"));
    }
    Ok(n)
}
fn walk_rows(v: &[u8], mut visit: impl FnMut(Row) -> Result<bool>) -> Result<bool> {
    let n = row_count(v)?;
    let mut at = 6;
    let mut last = 0u64;
    let mut seen = 0usize;
    let mut max_ply = None;
    let mut keep_going = true;
    while at < v.len() {
        let gap = read_var(v, &mut at)?;
        if gap == 0 && seen != 0 {
            return Err(bad("research first row order"));
        }
        last = last
            .checked_add(gap)
            .ok_or_else(|| bad("research first row lane"))?;
        if last >= ROW_GROUP {
            return Err(bad("research first row lane"));
        }
        let p = read_var(v, &mut at)?;
        let ply = u32::try_from(p / 2).map_err(bad)?;
        let next = if p & 1 != 0 {
            let b = v
                .get(at..at + 2)
                .ok_or_else(|| bad("research first row next"))?;
            at += 2;
            Some(u16::from_le_bytes(b.try_into().unwrap()))
        } else {
            None
        };
        seen += 1;
        max_ply = Some(max_ply.map_or(ply, |old: u32| old.max(ply)));
        if keep_going {
            keep_going = visit((last as u16, (ply, next)))?;
        }
    }
    if seen != n || max_ply != Some(u32::from_le_bytes(v[2..6].try_into().unwrap())) {
        return Err(bad("research first row count mismatch"));
    }
    Ok(keep_going)
}
fn decode_rows(v: &[u8]) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    walk_rows(v, |row| {
        rows.push(row);
        Ok(true)
    })?;
    Ok(rows)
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
fn cold_key(lane: AccelLane, id: GameId, m: usize) -> Vec<u8> {
    let mut k = lane.hybrid_cold().to_vec();
    k.extend((id.0 / GROUP).to_be_bytes());
    k.extend((m as u32).to_be_bytes());
    k
}
fn cold_parts(lane: AccelLane, k: &[u8]) -> Result<(u64, usize)> {
    let cold = lane.hybrid_cold();
    if k.len() != cold.len() + 12 || !k.starts_with(cold) {
        return Err(bad("adaptive cold key"));
    }
    let group = u64::from_be_bytes(k[cold.len()..cold.len() + 8].try_into().unwrap());
    let m = u32::from_be_bytes(k[cold.len() + 8..].try_into().unwrap()) as usize;
    if group > u64::MAX / GROUP || m == 0 || m > class(MAX_POS) * BITS || m % (16 * BITS) != 0 {
        return Err(bad("adaptive cold key bounds"));
    }
    Ok((group, m))
}
fn hot_key(lane: AccelLane, k: &Key, id: GameId) -> Vec<u8> {
    let mut out = lane.hybrid_hot().to_vec();
    out.extend(k);
    out.extend((id.0 / HOT_GROUP).to_be_bytes());
    out
}
fn hot_prefix(lane: AccelLane, k: &Key) -> Vec<u8> {
    let mut out = lane.hybrid_hot().to_vec();
    out.extend(k);
    out
}
fn hot_parts(lane: AccelLane, k: &[u8]) -> Result<(Key, u64)> {
    let hot = lane.hybrid_hot();
    if k.len() != hot.len() + 48 || !k.starts_with(hot) {
        return Err(bad("adaptive hot key"));
    }
    let group = u64::from_be_bytes(k[hot.len() + 40..].try_into().unwrap());
    if group > u64::MAX / HOT_GROUP {
        return Err(bad("adaptive hot group"));
    }
    Ok((k[hot.len()..hot.len() + 40].try_into().unwrap(), group))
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
            for (p, &expected) in prior[..m].iter().enumerate() {
                if v.bit(p, rank) != expected || !v.valid_padding(p) {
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
                for (offset_j, slot) in dst[prefix + 1..width].iter_mut().enumerate() {
                    let j = prefix + 1 + offset_j;
                    *slot = (src.get(j).copied().unwrap_or(0) << 1)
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
    let k = cold_key(s.lane, id, m);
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
    let a = old.map(|g| observations(g, &s.row_keys, c)).transpose()?;
    let b = new.map(|g| observations(g, &s.row_keys, c)).transpose()?;
    let ar = a.as_ref().map(|(_, r)| r);
    let br = b.as_ref().map(|(_, r)| r);
    for k in s.row_keys.clone() {
        c.check()?;
        let before = ar.and_then(|r| r.get(&k)).copied();
        let after = br.and_then(|r| r.get(&k)).copied();
        if before == after {
            continue;
        }
        let dk = row_key(s.lane, &k, id);
        let mut rows = tables
            .meta
            .get(t, &dk)
            .map_err(io)?
            .map(decode_rows)
            .transpose()?
            .unwrap_or_default();
        let lane = (id.0 % ROW_GROUP) as u16;
        let rank = rows.binary_search_by_key(&lane, |r| r.0);
        match (rank, before, after) {
            (Ok(i), Some(prior), next) if rows[i].1 == prior => {
                if let Some(n) = next {
                    rows[i].1 = n;
                } else {
                    rows.remove(i);
                }
            }
            (Err(i), None, Some(next)) => rows.insert(i, (lane, next)),
            _ => return Err(bad("research first row mutation")),
        }
        if rows.is_empty() {
            write_row(tables, t, s, &dk, None)?;
        } else {
            let v = encode_rows(&rows);
            write_row(tables, t, s, &dk, Some(&v))?;
        }
    }
    let a = a.map(|(k, _)| k);
    let b = b.map(|(k, _)| k);
    if s.routed {
        routing::queue(tables, t, s, id, a.as_ref(), b.as_ref(), c)?;
    } else {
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
    }
    let empty = BTreeSet::new();
    let a = a.as_ref().unwrap_or(&empty);
    let b = b.as_ref().unwrap_or(&empty);
    let changes: Vec<_> = a
        .symmetric_difference(b)
        .filter(|k| s.keys.contains(*k))
        .map(|k| (*k, b.contains(k)))
        .collect();
    for (k, new) in changes {
        c.check()?;
        let dk = hot_key(s.lane, &k, id);
        let prior = tables.meta.get(t, &dk).map_err(io)?;
        let next = research_metadata::edit(prior, (id.0 % HOT_GROUP) as u16, new)?;
        write_row(tables, t, s, &dk, next.as_deref())?;
    }
    Ok(())
}
pub(super) struct HybridConfig<'a> {
    pub(super) lane: AccelLane,
    pub(super) starts: &'a [Start],
    pub(super) auto_hot: usize,
    pub(super) routed: bool,
}
pub(super) fn configure(
    tables: Tables,
    t: &mut RwTxn,
    sid: Snapshot,
    cfg: HybridConfig<'_>,
    c: &Cancel,
) -> Result<()> {
    configure_with_observer(tables, t, sid, cfg, c, |_| {})
}
pub(super) fn configure_with_observer(
    tables: Tables,
    t: &mut RwTxn,
    sid: Snapshot,
    cfg: HybridConfig<'_>,
    c: &Cancel,
    mut observe: impl FnMut(&Key),
) -> Result<()> {
    let HybridConfig {
        lane,
        starts,
        auto_hot,
        routed,
    } = cfg;
    if starts.len() > MAX_HOT || auto_hot > MAX_HOT {
        return Err(Error::Invalid("adaptive hot limit".into()));
    }
    if tables
        .meta
        .get(t, lane.hybrid_seal())
        .map_err(io)?
        .is_some()
    {
        return Err(Error::Invalid(
            "adaptive hybrid already configured; use fresh copy".into(),
        ));
    }
    let mut selected = starts
        .iter()
        .map(Index::compact_key)
        .collect::<Result<BTreeSet<_>>>()?;
    let root = Index::compact_key(&Start::Standard)?;
    let mut row_keys: BTreeSet<_> = selected
        .iter()
        .copied()
        .filter(|k| *k != root)
        .take(MAX_ROW_KEYS)
        .collect();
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
            if k != root && row_keys.len() < MAX_ROW_KEYS {
                row_keys.insert(k);
            }
        }
    }
    let mut s = Seal {
        lane,
        generation: sid.generation,
        keys: selected,
        row_keys,
        routed,
        pending: BTreeMap::new(),
        digest: [0; 32],
    };
    // Build each group once, avoiding repeated full-block rewrites.
    let mut route_pairs = if routed {
        Some(routing::Spool::new()?)
    } else {
        None
    };
    let mut group = None;
    let mut group_bytes = 0usize;
    let mut cold: BTreeMap<usize, Vec<(u32, Vec<bool>)>> = BTreeMap::new();
    let mut hot: BTreeMap<Vec<u8>, Vec<u16>> = BTreeMap::new();
    let mut hot_group = None;
    let mut row_group = None;
    let mut first_rows: BTreeMap<Vec<u8>, Vec<Row>> = BTreeMap::new();
    let flush_rows =
        |t: &mut RwTxn, s: &mut Seal, rows: &mut BTreeMap<Vec<u8>, Vec<Row>>| -> Result<()> {
            for (k, rows) in std::mem::take(rows) {
                c.check()?;
                let v = encode_rows(&rows);
                write_row(tables, t, s, &k, Some(&v))?;
            }
            Ok(())
        };

    let flush_cold = |tables: Tables,
                      t: &mut RwTxn,
                      s: &mut Seal,
                      group: u64,
                      cold: &mut BTreeMap<usize, Vec<(u32, Vec<bool>)>>|
     -> Result<()> {
        for (m, lanes) in std::mem::take(cold) {
            c.check()?;
            let k = cold_key(s.lane, GameId(group * GROUP), m);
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
        let rg = id.0 / ROW_GROUP;
        if row_group.is_some_and(|old| old != rg) {
            flush_rows(t, &mut s, &mut first_rows)?;
        }
        row_group = Some(rg);

        if group.is_some_and(|previous| previous != g) {
            flush_cold(tables, t, &mut s, group.unwrap(), &mut cold)?;
            group_bytes = 0;
        }
        if hot_group.is_some_and(|previous| previous != hg) {
            flush_hot(tables, t, &mut s, &mut hot)?;
        }
        group = Some(g);
        hot_group = Some(hg);
        let (positions, rows) =
            observations_with(&tables.game(t, id)?, &s.row_keys, c, &mut observe)?;
        for (k, first) in rows {
            first_rows
                .entry(row_key(lane, &k, id))
                .or_default()
                .push(((id.0 % ROW_GROUP) as u16, first));
        }

        if s.routed {
            routing::append(route_pairs.as_mut().unwrap(), id, &positions, &s.keys)?;
        } else {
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
        }
        for k in s.keys.intersection(&positions) {
            hot.entry(hot_key(lane, k, id))
                .or_default()
                .push((id.0 % HOT_GROUP) as u16);
        }
    }
    if let Some(g) = group {
        flush_cold(tables, t, &mut s, g, &mut cold)?;
    }
    flush_hot(tables, t, &mut s, &mut hot)?;
    flush_rows(t, &mut s, &mut first_rows)?;
    if let Some(spool) = route_pairs {
        routing::build(tables, t, &mut s, spool, c)?;
    }
    write_seal(tables, t, &s)
}
pub(super) fn has_mainline_rows(
    p: &Pinned<'_>,
    lane: AccelLane,
    target: &chessdb::query::ExactPosition,
) -> Result<bool> {
    let Some(k) = shared_key(target) else {
        return Ok(false);
    };
    Ok(view(p.tables, p.tx, p.sid, lane)?.is_some_and(|s| s.first(&k)))
}
/// Stream conservative candidates in strictly ascending ID order.
/// Capacity classes interleave IDs within a group, so merge using one
/// fixed-size lane mask, not an unbounded candidate vector. Caller must
/// verify exact mainline membership and canonical eligibility.
pub(super) fn visit_ordered_evidence_candidates(
    p: &Pinned<'_>,
    lane: AccelLane,
    target: &chessdb::query::ExactPosition,
    c: &impl QueryCancel,
    mut visit: impl FnMut(GameId) -> Result<()>,
) -> Result<bool> {
    let Some(k) = shared_key(target) else {
        return Ok(false);
    };
    let Some(s) = view(p.tables, p.tx, p.sid, lane)? else {
        return Ok(false);
    };
    if !s.hot(&k) {
        return visit_ordered_cold_candidates(p, lane, target, c, visit);
    }
    let mut last = None;
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, &hot_prefix(lane, &k))
        .map_err(io)?
    {
        c.check()?;
        let (rk, v) = row.map_err(io)?;
        let (_, group) = hot_parts(lane, rk)?;
        for bit_lane in research_metadata::decode(v)? {
            c.check()?;
            let id = GameId(group * HOT_GROUP + u64::from(bit_lane));
            if last.is_some_and(|old| old >= id) {
                return Err(bad("adaptive evidence candidate order"));
            }
            last = Some(id);
            visit(id)?;
        }
    }
    Ok(true)
}
pub(super) fn visit_ordered_cold_candidates(
    p: &Pinned<'_>,
    lane: AccelLane,
    target: &chessdb::query::ExactPosition,
    c: &impl QueryCancel,
    mut visit: impl FnMut(GameId) -> Result<()>,
) -> Result<bool> {
    let Some(k) = shared_key(target) else {
        return Ok(false);
    };
    let Some(s) = view(p.tables, p.tx, p.sid, lane)? else {
        return Ok(false);
    };
    if s.routed {
        // The routed layout deliberately omits hot keys. If a hot key
        // has no first-row coverage, use the ordinary exact fallback,
        // never interpret absence from the cold directory as absence.
        if s.hot(&k) {
            return Ok(false);
        }
        routing::visit_candidates(p, lane, &k, c, |id| {
            visit(id)?;
            Ok(true)
        })?;
        return Ok(true);
    }
    let h = hash(&k);
    let mut active = None;
    let mut mask = [0u64; GROUP as usize / 64];
    let mut flush = |group: u64, mask: &mut [u64; GROUP as usize / 64]| -> Result<()> {
        for (i, bits) in mask.iter_mut().enumerate() {
            let mut bits_left = *bits;
            *bits = 0;
            while bits_left != 0 {
                c.check()?;
                let bit_lane = bits_left.trailing_zeros() as u64;
                bits_left &= bits_left - 1;
                visit(GameId(group * GROUP + i as u64 * 64 + bit_lane))?;
            }
        }
        Ok(())
    };
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, lane.hybrid_cold())
        .map_err(io)?
    {
        c.check()?;
        let (rk, v) = row.map_err(io)?;
        let (group, m) = cold_parts(lane, rk)?;
        if active != Some(group) {
            if let Some(prev) = active {
                if group <= prev {
                    return Err(bad("research cold group order"));
                }
                flush(prev, &mut mask)?;
            }
            active = Some(group);
        }
        let view = View::decode(v, m)?;
        view.visit_matches(h, m, |lane| {
            let word = &mut mask[lane as usize / 64];
            let bit = 1u64 << (lane % 64);
            if *word & bit != 0 {
                return Err(bad("research duplicate candidates"));
            }
            *word |= bit;
            Ok(true)
        })?;
    }
    if let Some(group) = active {
        flush(group, &mut mask)?;
    }
    c.check()?;
    Ok(true)
}

pub(super) fn visit_mainline_rows(
    p: &Pinned<'_>,
    lane: AccelLane,
    target: &chessdb::query::ExactPosition,
    c: &impl QueryCancel,
    mut visit: impl FnMut(GameId, First) -> Result<bool>,
) -> Result<bool> {
    let Some(k) = shared_key(target) else {
        return Ok(false);
    };
    if !view(p.tables, p.tx, p.sid, lane)?.is_some_and(|s| s.first(&k)) {
        return Ok(false);
    }
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, &row_prefix(lane, &k))
        .map_err(io)?
    {
        c.check()?;
        let (rk, v) = row.map_err(io)?;
        let (_, group) = row_parts(lane, rk)?;
        if !walk_rows(v, |(bit_lane, first)| {
            c.check()?;
            visit(GameId(group * ROW_GROUP + u64::from(bit_lane)), first)
        })? {
            return Ok(true);
        }
    }
    Ok(true)
}
pub(super) fn exact_mainline_page(
    p: &Pinned<'_>,
    lane: AccelLane,
    query: &chessdb::query::Query,
    request: &chessdb::query::PageRequest,
    c: &impl QueryCancel,
) -> Result<Option<chessdb_exec::query::MeasuredPage>> {
    use chessdb::query as q;
    if query.sort() != q::Sort::Id || query.eligibility() != q::Eligibility::Games {
        return Ok(None);
    }
    let q::Expr::Atom(q::RecordAtom::Exists(search)) = query.expression() else {
        return Ok(None);
    };
    if search.window.first() != 1
        || search.window.length() != 1
        || search.window.scope() != q::VariationScope::Mainline
    {
        return Ok(None);
    }
    let q::Expr::Atom(q::BoardAtom::Exact(target)) = &search.expression else {
        return Ok(None);
    };
    let domain = NativeDomain::get(p.tables, p.tx, p.sid)?;
    if !domain.standard() || !domain.all_games() || !has_mainline_rows(p, lane, target)? {
        return Ok(None);
    }
    q::validate_capabilities(query, &NativeQueryCapabilities::page())
        .map_err(shared_query_error)?;
    let prepared = request
        .prepare(p.sid, query, None)
        .map_err(shared_query_error)?;
    let after = prepared.boundary().map(|k| k.id());
    let limit = request.limit();
    let mut keys = Vec::new();
    let mut n = 0u64;
    if search.window.last() == u16::MAX {
        let k = shared_key(target).ok_or_else(|| bad("adaptive exact row key"))?;
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, &row_prefix(lane, &k))
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (_, group) = row_parts(lane, rk)?;
            let count = row_count(v)?;
            let max_ply = u32::from_le_bytes(v[2..6].try_into().unwrap());
            let covered = max_ply.saturating_sub(1) / 2 < u32::from(search.window.last());
            if request.wants_total() {
                let matches = if covered {
                    count
                } else {
                    decode_rows(v)?
                        .iter()
                        .filter(|r| r.1 .0.saturating_sub(1) / 2 < u32::from(search.window.last()))
                        .count()
                };
                n = n
                    .checked_add(matches as u64)
                    .ok_or_else(|| bad("research first row total"))?;
            }
            if limit == 0 || keys.len() > limit || after.is_some_and(|id| group < id.0 / ROW_GROUP)
            {
                continue;
            }
            for (lane, (ply, _)) in decode_rows(v)? {
                if ply.saturating_sub(1) / 2 >= u32::from(search.window.last()) {
                    continue;
                }
                let id = GameId(group * ROW_GROUP + u64::from(lane));
                if after.is_none_or(|a| id > a) {
                    keys.push(q::SortKey::by_id(id));
                    if keys.len() > limit {
                        break;
                    }
                }
            }
            if !request.wants_total() && keys.len() > limit {
                break;
            }
        }
    } else {
        visit_mainline_rows(p, lane, target, c, |id, (ply, _)| {
            let label = 1 + ply.saturating_sub(1) / 2;
            if label > u32::from(search.window.last()) {
                return Ok(true);
            }
            n = n
                .checked_add(1)
                .ok_or_else(|| bad("research first row count"))?;
            if limit > 0 && keys.len() <= limit && after.is_none_or(|a| id > a) {
                keys.push(q::SortKey::by_id(id));
            }
            Ok(request.wants_total() || keys.len() <= limit)
        })?;
    }
    let more = keys.len() > limit;
    keys.truncate(limit);
    let total = request.wants_total().then_some(n);
    let mut diagnostics = chessdb_exec::query::ExecutionDiagnostics::default();
    diagnostics.matches = total.unwrap_or(keys.len() as u64 + u64::from(more));
    diagnostics.resumed_id_scan = after.is_some() && !request.wants_total();
    let page = prepared
        .finish_ordered(keys.into_iter(), more, total)
        .map_err(shared_query_error)?;
    Ok(Some(chessdb_exec::query::MeasuredPage {
        page,
        diagnostics,
    }))
}
#[cfg(feature = "research")]
pub(super) fn hot_count(p: &Pinned<'_>, lane: AccelLane) -> Result<usize> {
    Ok(view(p.tables, p.tx, p.sid, lane)?.map_or(0, |s| s.keys.len() / 40))
}
#[cfg(feature = "research")]
pub(super) fn memberships(
    p: &Pinned<'_>,
    lane: AccelLane,
    target: &Start,
    c: &Cancel,
) -> Result<Option<Vec<GameId>>> {
    let Some(s) = view(p.tables, p.tx, p.sid, lane)? else {
        return Ok(None);
    };
    let k = Index::compact_key(target)?;
    let mut ids = Vec::new();
    if s.hot(&k) {
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, &hot_prefix(lane, &k))
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (_, group) = hot_parts(lane, rk)?;
            let members = research_metadata::decode(v)?;
            ids.extend(
                members
                    .into_iter()
                    .map(|i| GameId(group * HOT_GROUP + u64::from(i))),
            );
        }
    } else if s.routed {
        for id in
            routing::candidates(p, lane, &k, usize::MAX, c)?.expect("unbounded routing candidates")
        {
            if keys(&p.tables.game(p.tx, id)?, c)?.contains(&k) {
                ids.push(id);
            }
        }
    } else {
        let h = hash(&k);
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, lane.hybrid_cold())
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (group, m) = cold_parts(lane, rk)?;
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
pub(super) fn required_exact<'a>(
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
    lane: AccelLane,
    query: &chessdb::query::Query,
    c: &impl QueryCancel,
    frequency_order: bool,
) -> Result<Option<Vec<GameId>>> {
    let mut targets = Vec::new();
    required_exact(query.expression(), &mut targets);
    if targets.is_empty() {
        return Ok(None);
    }
    let Some(s) = view(p.tables, p.tx, p.sid, lane)? else {
        return Ok(None);
    };
    let records = p.count()?;
    if records < 1024 {
        return Ok(None);
    }
    if frequency_order && s.routed && targets.len() > 1 {
        let mut ranked = Vec::new();
        let mut unique = BTreeSet::new();
        for target in &targets {
            let Some(k) = shared_key(target) else {
                continue;
            };
            if !unique.insert(k) {
                continue;
            }
            let hint = if s.hot(&k) {
                let mut count = 0usize;
                for row in p
                    .tables
                    .meta
                    .prefix_iter(p.tx, &hot_prefix(lane, &k))
                    .map_err(io)?
                {
                    c.check()?;
                    let (rk, v) = row.map_err(io)?;
                    hot_parts(lane, rk)?;
                    count = count.saturating_add(research_metadata::cardinality(v)?);
                }
                count
            } else {
                routing::candidate_hint(p, lane, &k, c)?
            };
            ranked.push((hint, k));
        }
        ranked.sort_by_key(|x| x.0);
        let limit = (records / 4).min(65536) as usize;
        for (_, k) in ranked {
            if let Some(ids) = collect_candidates(p, &s, &k, limit, c)? {
                return Ok(Some(ids));
            }
        }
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
    lane: AccelLane,
    target: &chessdb::query::ExactPosition,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    let Some(k) = shared_key(target) else {
        return Ok(None);
    };
    let Some(s) = view(p.tables, p.tx, p.sid, lane)? else {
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
    s: &SealView<'_>,
    k: &Key,
    limit: usize,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    let mut ids = Vec::new();
    if s.hot(k) {
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, &hot_prefix(s.lane, k))
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (_, group) = hot_parts(s.lane, rk)?;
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
    } else if s.routed {
        return routing::candidates(p, s.lane, k, limit, c);
    } else {
        let h = hash(k);
        for row in p
            .tables
            .meta
            .prefix_iter(p.tx, s.lane.hybrid_cold())
            .map_err(io)?
        {
            c.check()?;
            let (rk, v) = row.map_err(io)?;
            let (group, m) = cold_parts(s.lane, rk)?;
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
pub(super) fn verify(p: &Pinned<'_>, lane: AccelLane, c: &Cancel) -> Result<usize> {
    let s = seal(p.tables, p.tx, p.sid, lane)?.ok_or_else(|| bad("adaptive hybrid not current"))?;
    let mut expected_hot: BTreeMap<Vec<u8>, Vec<u16>> = BTreeMap::new();
    let mut expected_rows: BTreeMap<Vec<u8>, Vec<Row>> = BTreeMap::new();
    let mut expected_cold: BTreeSet<(Vec<u8>, u32)> = BTreeSet::new();
    let mut expected_route = if s.routed {
        Some(routing::Spool::new()?)
    } else {
        None
    };
    let mut count = 0;
    for id in p.tables.ids(p.tx)? {
        c.check()?;
        let g = p.tables.game(p.tx, id)?;
        let (keys, rows) = observations(&g, &s.row_keys, c)?;
        for (k, first) in rows {
            expected_rows
                .entry(row_key(lane, &k, id))
                .or_default()
                .push(((id.0 % ROW_GROUP) as u16, first));
        }

        if s.routed {
            routing::append(expected_route.as_mut().unwrap(), id, &keys, &s.keys)?;
        } else {
            let sig = signature(&keys);
            let k = cold_key(lane, id, sig.len());
            let bit_lane = (id.0 % GROUP) as u32;
            let v = p
                .tables
                .meta
                .get(p.tx, &k)
                .map_err(io)?
                .ok_or_else(|| bad("adaptive missing cold block"))?;
            let view = View::decode(v, sig.len())?;
            let rank = view
                .rank(bit_lane)
                .map_err(|_| bad("adaptive missing cold lane"))?;
            for (i, &bit) in sig.iter().enumerate() {
                if view.bit(i, rank) != bit {
                    return Err(bad("adaptive cold signature mismatch"));
                }
            }
            expected_cold.insert((k, bit_lane));
        }
        for k in s.keys.intersection(&keys) {
            expected_hot
                .entry(hot_key(lane, k, id))
                .or_default()
                .push((id.0 % HOT_GROUP) as u16);
        }
        count += 1;
    }
    let mut digest = [0; 32];
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, lane.hybrid_cold())
        .map_err(io)?
    {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let (_, m) = cold_parts(lane, k)?;
        let view = View::decode(v, m)?;
        for rank in 0..view.count {
            if !expected_cold.remove(&(k.to_vec(), view.lane(rank))) {
                return Err(bad("adaptive orphan cold lane"));
            }
        }
        for i in 0..m {
            if !view.valid_padding(i) {
                return Err(bad("adaptive cold padding"));
            }
        }
        xor_record(&mut digest, 66, k, v);
    }
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, lane.hybrid_hot())
        .map_err(io)?
    {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let _ = hot_parts(lane, k)?;
        if expected_hot.remove(k) != Some(research_metadata::decode(v)?) {
            return Err(bad("adaptive hot mismatch"));
        }
        xor_record(&mut digest, 66, k, v);
    }
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, lane.hybrid_rows())
        .map_err(io)?
    {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let _ = row_parts(lane, k)?;
        if expected_rows.remove(k) != Some(decode_rows(v)?) {
            return Err(bad("adaptive first mainline row mismatch"));
        }
        xor_record(&mut digest, 66, k, v);
    }
    if let Some(spool) = expected_route {
        routing::verify(p, lane, spool, &mut digest, c)?;
    } else {
        routing::verify_empty(p, lane)?;
    }
    if !expected_cold.is_empty()
        || !expected_hot.is_empty()
        || !expected_rows.is_empty()
        || digest != s.digest
    {
        return Err(bad("research hybrid verification"));
    }
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_mainline_observation_not_variation_or_later_occurrence() {
        let c = Cancel::default();
        let mut games = Vec::new();
        pgn::read_pgn(
            br#"[Event "variation only"]
[Result "*"]

1. d4 (1. e4 e5) d5 *

[Event "terminal"]
[Result "*"]

1. e4 *

[Event "repeat"]
[Result "*"]

1. e4 Nf6 2. Nf3 Ng8 3. Ng1 e5 *
"#
            .as_slice(),
            &c,
            |g| {
                games.push(g);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(games.len(), 3);
        let e4 = Start::Fen {
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
            chess960: false,
        };
        let key = Index::compact_key(&e4).unwrap();
        let selected = BTreeSet::from([key]);
        let (all, first) = observations(&games[0], &selected, &c).unwrap();
        assert!(all.contains(&key) && !first.contains_key(&key));
        let (_, first) = observations(&games[1], &selected, &c).unwrap();
        assert_eq!(first.get(&key), Some(&(1, None)));
        let (_, first) = observations(&games[2], &selected, &c).unwrap();
        assert_eq!(
            first.get(&key),
            Some(&(1, Some(games[2].line.moves[1].word)))
        );
    }
    #[test]
    fn first_row_codec() {
        let rows = vec![
            (0, (0, Some(0))),
            (1, (127, None)),
            (129, (u32::MAX, Some(u16::MAX))),
            (4095, (16, Some(42))),
        ];
        let bytes = encode_rows(&rows);
        assert_eq!(decode_rows(&bytes).unwrap(), rows);
        assert_eq!(row_count(&bytes).unwrap(), rows.len());
        let mut bad_count = bytes.clone();
        bad_count[0] += 1;
        assert!(decode_rows(&bad_count).is_err());

        assert!(decode_rows(&[128, 0, 0]).is_err());
        assert!(decode_rows(&[1, 1]).is_err());
        assert!(decode_rows(&[1, 0, 0, 0]).is_err());
        let valid = encode_rows(&[(0, (0, None))]);
        assert_eq!(decode_rows(&valid).unwrap(), vec![(0, (0, None))]);
        let mut truncated = valid.clone();
        truncated.pop();
        assert!(decode_rows(&truncated).is_err());
        let mut bad_max = valid.clone();
        bad_max[2] = 1;
        assert!(decode_rows(&bad_max).is_err());
    }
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
