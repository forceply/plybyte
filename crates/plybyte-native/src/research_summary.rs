//! B05: bounded same-transaction material reachability projection.
//! All branches, saturated counts and conservative square planes.
use super::*;
use chessdb_exec::material::MaterialBounds;
use plybyte_index::Index;
const GROUP: u64 = 120;
const MASK: usize = 15;
const SIZE: usize = 32;
type Summary = [u8; SIZE];
const DARK: u64 = 0xaa55aa55aa55aa55;
pub(super) struct Seal {
    lane: AccelLane,
    generation: u64,
    digest: [u8; 32],
}
pub(super) fn seal(
    tables: Tables,
    t: &RoTxn,
    sid: Snapshot,
    lane: AccelLane,
) -> Result<Option<Seal>> {
    let Some(v) = tables.meta.get(t, lane.summary_seal()).map_err(io)? else {
        return Ok(None);
    };
    if v.len() != 40 {
        return Err(bad("material bounds seal"));
    }
    let generation = u64::from_le_bytes(v[..8].try_into().unwrap());
    if generation != sid.generation {
        return Ok(None);
    }
    Ok(Some(Seal {
        lane,
        generation,
        digest: v[8..].try_into().unwrap(),
    }))
}
pub(super) fn finish(tables: Tables, t: &mut RwTxn, mut s: Seal, sid: Snapshot) -> Result<()> {
    s.generation = sid.generation;
    let mut v = s.generation.to_le_bytes().to_vec();
    v.extend(s.digest);
    tables.meta.put(t, s.lane.summary_seal(), &v).map_err(io)
}
pub(super) fn clear(tables: Tables, t: &mut RwTxn, lane: AccelLane, c: &Cancel) -> Result<()> {
    tables.meta.delete(t, lane.summary_seal()).map_err(io)?;
    clear_meta_prefix(tables, t, lane.summary_prefix(), c)
}
fn summary(g: &Game, c: &Cancel) -> Result<Summary> {
    let mut min = [64u8; 12];
    let mut max = [0u8; 12];
    let mut pawn = [0u64; 2];
    let mut home = [255u8; 2];
    let mut bishop = 0u8;
    Index::visit_game_positions(g, Scope::AllVariations, c, |key, _| {
        let mut pieces = [0u64; 12];
        for sq in 0..64 {
            let n = (key[sq / 2] >> ((sq % 2) * 4)) & 15;
            if n != 0 {
                pieces[usize::from(n - 1)] |= 1u64 << sq;
            }
        }
        for i in 0..12 {
            let n = pieces[i].count_ones() as u8;
            min[i] = min[i].min(n);
            max[i] = max[i].max(n);
        }
        for side in 0..2 {
            pawn[side] |= pieces[6 * side];
            home[side] &= (pieces[6 * side] >> if side == 0 { 8 } else { 48 }) as u8;
            let b = pieces[6 * side + 2];
            bishop |= u8::from(b & DARK != 0) << (side * 2);
            bishop |= u8::from(b & !DARK != 0) << (side * 2 + 1);
        }
        Ok(())
    })?;
    let mut out = [0u8; SIZE];
    for i in 0..12 {
        out[i] = min[i].min(15) | (max[i].min(15) << 4);
    }
    out[12..20].copy_from_slice(&pawn[0].to_le_bytes());
    out[20..28].copy_from_slice(&pawn[1].to_le_bytes());
    out[28..30].copy_from_slice(&home);
    out[30] = bishop;
    Ok(out)
}
fn bounds(s: &[u8]) -> Result<MaterialBounds> {
    if s.len() != SIZE || s[31] != 0 || s[30] & !15 != 0 {
        return Err(bad("research summary shape"));
    }
    let min = std::array::from_fn(|i| i16::from(s[i] & 15));
    let max = std::array::from_fn(|i| {
        if s[i] >> 4 == 15 {
            64
        } else {
            i16::from(s[i] >> 4)
        }
    });
    if (0..12).any(|i| min[i] > max[i]) {
        return Err(bad("research summary count bounds"));
    }
    let mut ever = [u64::MAX; 12];
    let mut always = [0u64; 12];
    for side in 0..2 {
        ever[side * 6] = u64::from_le_bytes(s[12 + side * 8..20 + side * 8].try_into().unwrap());
        always[side * 6] = u64::from(s[28 + side]) << if side == 0 { 8 } else { 48 };
        if always[side * 6] & !ever[side * 6] != 0 {
            return Err(bad("research summary home pawns"));
        }
        ever[side * 6 + 2] = if s[30] & (1 << (side * 2)) != 0 {
            DARK
        } else {
            0
        } | if s[30] & (1 << (side * 2 + 1)) != 0 {
            !DARK
        } else {
            0
        };
    }
    Ok(MaterialBounds {
        min,
        max,
        ever,
        always,
    })
}
fn key_for(lane: AccelLane, group: u64) -> Vec<u8> {
    let mut k = lane.summary_prefix().to_vec();
    k.extend(group.to_be_bytes());
    k
}
fn shape(v: &[u8]) -> Result<usize> {
    if v.len() < MASK {
        return Err(bad("research summary block shape"));
    }
    let n = v[..MASK]
        .iter()
        .map(|b| b.count_ones() as usize)
        .sum::<usize>();
    if n == 0 || v.len() != MASK + SIZE * n {
        return Err(bad("research summary block count"));
    }
    Ok(n)
}
fn slot(v: &[u8], lane: usize) -> (bool, usize) {
    let bit = 1u8 << (lane % 8);
    let at = lane / 8;
    let rank = v[..at]
        .iter()
        .map(|b| b.count_ones() as usize)
        .sum::<usize>()
        + (v[at] & (bit - 1)).count_ones() as usize;
    (v[at] & bit != 0, MASK + rank * SIZE)
}
fn edit(
    v: Option<&[u8]>,
    lane: usize,
    old: Option<&Summary>,
    new: Option<&Summary>,
) -> Result<Option<Vec<u8>>> {
    let mut out = if let Some(v) = v {
        shape(v)?;
        v.to_vec()
    } else {
        vec![0; MASK]
    };
    let (present, at) = slot(&out, lane);
    if present != old.is_some() || old.is_some_and(|s| out.get(at..at + SIZE) != Some(s.as_slice()))
    {
        return Err(bad("research summary mutation"));
    }
    if present {
        out.drain(at..at + SIZE);
    }
    if let Some(s) = new {
        out.splice(at..at, s.iter().copied());
        out[lane / 8] |= 1 << (lane % 8);
    } else {
        out[lane / 8] &= !(1 << (lane % 8));
    }
    Ok((out.len() > MASK).then_some(out))
}
fn put(tables: Tables, t: &mut RwTxn, s: &mut Seal, k: &[u8], v: Option<&[u8]>) -> Result<()> {
    if let Some(old) = tables.meta.get(t, k).map_err(io)? {
        xor_record(&mut s.digest, 68, k, old);
    }
    if let Some(v) = v {
        xor_record(&mut s.digest, 68, k, v);
        tables.meta.put(t, k, v).map_err(io)?;
    } else if !tables.meta.delete(t, k).map_err(io)? {
        return Err(bad("research summary missing block"));
    }
    Ok(())
}
pub(super) fn configure(
    tables: Tables,
    t: &mut RwTxn,
    sid: Snapshot,
    lane: AccelLane,
    c: &Cancel,
) -> Result<()> {
    if tables
        .meta
        .get(t, lane.summary_seal())
        .map_err(io)?
        .is_some()
    {
        return Err(Error::Invalid("material bounds already configured".into()));
    }
    let mut s = Seal {
        lane,
        generation: sid.generation,
        digest: [0; 32],
    };
    let mut group = None;
    let mut block = vec![0; MASK];
    for id in tables.ids(t)? {
        c.check()?;
        let g = id.0 / GROUP;
        if let Some(prev) = group {
            if prev != g {
                put(tables, t, &mut s, &key_for(lane, prev), Some(&block))?;
                block = vec![0; MASK];
            }
        }
        group = Some(g);
        let lane = (id.0 % GROUP) as usize;
        let v = summary(&tables.game(t, id)?, c)?;
        block[lane / 8] |= 1 << (lane % 8);
        block.extend(v);
    }
    if let Some(g) = group {
        put(tables, t, &mut s, &key_for(lane, g), Some(&block))?;
    }
    finish(tables, t, s, sid)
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
    let a = old.map(|g| summary(g, c)).transpose()?;
    let b = new.map(|g| summary(g, c)).transpose()?;
    if a == b {
        return Ok(());
    }
    let k = key_for(s.lane, id.0 / GROUP);
    let v = edit(
        tables.meta.get(t, &k).map_err(io)?,
        (id.0 % GROUP) as usize,
        a.as_ref(),
        b.as_ref(),
    )?;
    put(tables, t, s, &k, v.as_deref())
}
fn read<'a>(
    tables: Tables,
    t: &'a RoTxn,
    lane: AccelLane,
    id: GameId,
    cache: &mut Option<(u64, &'a [u8])>,
) -> Result<&'a [u8]> {
    let group = id.0 / GROUP;
    if cache.as_ref().is_none_or(|(g, _)| *g != group) {
        let v = tables
            .meta
            .get(t, &key_for(lane, group))
            .map_err(io)?
            .ok_or_else(|| bad("material bounds block missing"))?;
        shape(v)?;
        *cache = Some((group, v));
    }
    let v = cache.as_ref().unwrap().1;
    let (present, at) = slot(v, (id.0 % GROUP) as usize);
    if !present {
        return Err(bad("material bounds lane missing"));
    }
    Ok(&v[at..at + SIZE])
}
pub(super) fn exclusions<'a>(
    tables: Tables,
    t: &'a RoTxn,
    lane: AccelLane,
    id: GameId,
    cache: &mut Option<(u64, &'a [u8])>,
    plan: &chessdb_exec::query::ReplayPlan,
) -> Result<u64> {
    Ok(plan.material_exclusions(&bounds(read(tables, t, lane, id, cache)?)?, None))
}
pub(super) fn verify(p: &Pinned<'_>, lane: AccelLane, c: &Cancel) -> Result<usize> {
    let s = seal(p.tables, p.tx, p.sid, lane)?.ok_or_else(|| bad("material bounds not current"))?;
    let mut cache = None;
    let mut count = 0;
    for id in p.tables.ids(p.tx)? {
        c.check()?;
        let expected = summary(&p.tables.game(p.tx, id)?, c)?;
        if read(p.tables, p.tx, lane, id, &mut cache)? != expected {
            return Err(bad("material bounds mismatch"));
        }
        count += 1;
    }
    let mut digest = [0; 32];
    let mut actual = 0;
    let prefix = lane.summary_prefix();
    for row in p.tables.meta.prefix_iter(p.tx, prefix).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        if k.len() != prefix.len() + 8 {
            return Err(bad("material bounds block key"));
        }
        actual += shape(v)?;
        xor_record(&mut digest, 68, k, v);
    }
    if actual != count || digest != s.digest {
        return Err(bad("research summary integrity"));
    }
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_and_sparse_lanes() {
        let a = [1; SIZE];
        let b = [2; SIZE];
        let mut v = None;
        for i in (0..GROUP as usize).rev() {
            v = edit(v.as_deref(), i, None, Some(&a)).unwrap();
        }
        let mut v = v.unwrap();
        assert_eq!(shape(&v).unwrap(), 120);
        for i in [0, 7, 8, 63, 64, 119] {
            v = edit(Some(&v), i, Some(&a), Some(&b)).unwrap().unwrap();
            let (yes, at) = slot(&v, i);
            assert!(yes);
            assert_eq!(&v[at..at + SIZE], &b);
            v = edit(Some(&v), i, Some(&b), None).unwrap().unwrap();
            assert!(!slot(&v, i).0);
        }
        assert_eq!(shape(&v).unwrap(), 114);
    }
    #[test]
    fn saturated_counts_are_conservative() {
        let mut s = [0; SIZE];
        s[0] = 255;
        let b = bounds(&s).unwrap();
        assert_eq!(b.min[0], 15);
        assert_eq!(b.max[0], 64);
    }
}
