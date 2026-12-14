//! B06 research-only compact canonical metadata postings, separately sealed.
//! Every candidate is evaluated by the existing query interpreter.
use super::*;
use chessdb::query as q;
use std::collections::BTreeSet;
const STATE: &[u8] = b"research-metadata-v1-state";
const PREFIX: &[u8] = b"research-metadata-v1/";
const GROUP: u64 = 65536;
const TEXT_LIMIT: usize = 128;
const MAX_CANDIDATES: usize = 65536;
pub(super) struct Seal {
    generation: u64,
    digest: [u8; 32],
}
pub(super) fn seal(tables: Tables, t: &RoTxn, sid: Snapshot) -> Result<Option<Seal>> {
    let Some(v) = tables.meta.get(t, STATE).map_err(io)? else {
        return Ok(None);
    };
    if v.len() != 40 {
        return Err(bad("research metadata seal"));
    }
    let generation = u64::from_le_bytes(v[..8].try_into().unwrap());
    if generation != sid.generation {
        return Ok(None);
    }
    Ok(Some(Seal {
        generation,
        digest: v[8..].try_into().unwrap(),
    }))
}
pub(super) fn finish(tables: Tables, t: &mut RwTxn, mut s: Seal, sid: Snapshot) -> Result<()> {
    s.generation = sid.generation;
    let mut v = s.generation.to_le_bytes().to_vec();
    v.extend(s.digest);
    tables.meta.put(t, STATE, &v).map_err(io)
}
fn text_prefix(tag: u8, folded: &str, exact: bool) -> Vec<u8> {
    let mut k = PREFIX.to_vec();
    k.push(tag);
    for &b in folded.as_bytes().iter().take(TEXT_LIMIT) {
        if b == 0 {
            k.extend([0, 255]);
        } else {
            k.push(b);
        }
    }
    if exact {
        k.extend([0, 0]);
    }
    k
}
fn number(tag: u8, n: u32) -> Vec<u8> {
    let mut k = PREFIX.to_vec();
    k.push(tag);
    k.extend(n.to_be_bytes());
    k
}
fn shard(mut k: Vec<u8>, id: GameId) -> Vec<u8> {
    k.extend((id.0 / GROUP).to_be_bytes());
    k
}
fn postings(g: Option<&Game>) -> BTreeSet<Vec<u8>> {
    let Some(g) = g else { return BTreeSet::new() };
    header_postings(&g.header)
}
fn header_postings(h: &Header) -> BTreeSet<Vec<u8>> {
    let mut out = BTreeSet::new();
    for (tag, name) in [
        (1, h.white.name.as_deref()),
        (2, h.black.name.as_deref()),
        (3, h.event.name.as_deref()),
        (4, h.site.name.as_deref()),
        (5, h.eco.as_deref()),
    ] {
        if let Some(name) = name {
            let mut folded = String::new();
            chessdb::text::fold_into(name, &mut folded);
            if !folded.is_empty() {
                out.insert(shard(text_prefix(tag, &folded, true), h.id));
            }
        }
    }
    for (tag, value) in [
        (6, h.date.year_opt().map(u32::from)),
        (
            7,
            match h.white_elo {
                Fact::Value(n) => Some(n),
                _ => None,
            },
        ),
        (
            8,
            match h.black_elo {
                Fact::Value(n) => Some(n),
                _ => None,
            },
        ),
        (9, Some(h.mainline_plies)),
    ] {
        if let Some(n) = value {
            out.insert(shard(number(tag, n), h.id));
        }
    }
    out
}
// Sparse sorted offsets or fixed bitmap; exact cardinality in both forms.
// At most 8197 bytes per value/shard, regardless of total database size.
pub(super) fn encode(ids: &[u16]) -> Vec<u8> {
    assert!(!ids.is_empty() && ids.windows(2).all(|w| w[0] < w[1]));
    let dense = ids.len() > 4096;
    let mut v = vec![u8::from(dense)];
    v.extend((ids.len() as u32).to_le_bytes());
    if dense {
        v.resize(8197, 0);
        for &id in ids {
            v[5 + usize::from(id) / 8] |= 1 << (id % 8);
        }
    } else {
        for id in ids {
            v.extend(id.to_le_bytes());
        }
    }
    v
}
pub(super) fn decode(v: &[u8]) -> Result<Vec<u16>> {
    if v.len() < 5 {
        return Err(bad("research metadata posting shape"));
    }
    let n = u32::from_le_bytes(v[1..5].try_into().unwrap()) as usize;
    if n == 0 || n > GROUP as usize {
        return Err(bad("research metadata posting count"));
    }
    let ids: Vec<u16> = match v[0] {
        0 if n <= 4096 && v.len() == 5 + n * 2 => v[5..]
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
            .collect(),
        1 if n > 4096 && v.len() == 8197 => v[5..]
            .iter()
            .enumerate()
            .flat_map(|(i, &b)| {
                (0..8)
                    .filter(move |&j| b & (1 << j) != 0)
                    .map(move |j| (i * 8 + j) as u16)
            })
            .collect(),
        _ => return Err(bad("research metadata posting codec")),
    };
    if ids.len() != n || !ids.windows(2).all(|w| w[0] < w[1]) {
        return Err(bad("research metadata posting order"));
    }
    Ok(ids)
}
fn put(tables: Tables, t: &mut RwTxn, s: &mut Seal, k: &[u8], ids: &[u16]) -> Result<()> {
    if let Some(v) = tables.meta.get(t, k).map_err(io)? {
        xor_record(&mut s.digest, 67, k, v);
    }
    if ids.is_empty() {
        if !tables.meta.delete(t, k).map_err(io)? {
            return Err(bad("research metadata missing deletion"));
        }
    } else {
        let v = encode(ids);
        xor_record(&mut s.digest, 67, k, &v);
        tables.meta.put(t, k, &v).map_err(io)?;
    }
    Ok(())
}
pub(super) fn update(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    old: Option<&Game>,
    new: Option<&Game>,
    c: &Cancel,
) -> Result<()> {
    let a = postings(old);
    let b = postings(new);
    let id = old.or(new).unwrap().header.id;
    let lane = (id.0 % GROUP) as u16;
    for (k, add) in a
        .difference(&b)
        .map(|k| (k, false))
        .chain(b.difference(&a).map(|k| (k, true)))
    {
        c.check()?;
        let mut ids = tables
            .meta
            .get(t, k)
            .map_err(io)?
            .map(decode)
            .transpose()?
            .unwrap_or_default();
        match (ids.binary_search(&lane), add) {
            (Err(i), true) => ids.insert(i, lane),
            (Ok(i), false) => {
                ids.remove(i);
            }
            _ => return Err(bad("research metadata mutation membership")),
        }
        put(tables, t, s, k, &ids)?;
    }
    Ok(())
}
pub(super) fn configure(tables: Tables, t: &mut RwTxn, sid: Snapshot, c: &Cancel) -> Result<()> {
    if tables.meta.get(t, STATE).map_err(io)?.is_some() {
        return Err(Error::Invalid(
            "research metadata already configured".into(),
        ));
    }
    let mut s = Seal {
        generation: sid.generation,
        digest: [0; 32],
    };
    let mut group = None;
    let mut rows: BTreeMap<Vec<u8>, Vec<u16>> = BTreeMap::new();
    let flush =
        |t: &mut RwTxn, s: &mut Seal, rows: &mut BTreeMap<Vec<u8>, Vec<u16>>| -> Result<()> {
            for (k, ids) in std::mem::take(rows) {
                c.check()?;
                put(tables, t, s, &k, &ids)?;
            }
            Ok(())
        };
    for id in tables.ids(t)? {
        c.check()?;
        let g = id.0 / GROUP;
        if group.is_some_and(|p| p != g) {
            flush(t, &mut s, &mut rows)?;
        }
        group = Some(g);
        // Only the authoritative header is required, never the move body.
        let h = tables.header(t, id)?;
        for k in header_postings(&h) {
            rows.entry(k).or_default().push((id.0 % GROUP) as u16);
        }
    }
    flush(t, &mut s, &mut rows)?;
    finish(tables, t, s, sid)
}
fn successor(mut k: Vec<u8>) -> Vec<u8> {
    while let Some(b) = k.pop() {
        if b < 255 {
            k.push(b + 1);
            return k;
        }
    }
    unreachable!()
}
fn required(e: &q::Expr<q::RecordAtom>, out: &mut Vec<(Vec<u8>, Vec<u8>)>) {
    use q::{Expr, MetadataAtom as M, NumberField as N, RecordAtom, TextField as F};
    if out.len() >= 4 {
        return;
    }
    match e {
        Expr::All(xs) => {
            for x in xs {
                required(x, out);
            }
        }
        Expr::Atom(RecordAtom::Metadata(m)) => {
            let bounds = match m {
                M::Text { field, mode, value } => {
                    let tag = match field {
                        F::White => 1,
                        F::Black => 2,
                        F::Event => 3,
                        F::Site => 4,
                        F::Eco => 5,
                        _ => return,
                    };
                    let mut folded = String::new();
                    chessdb::text::fold_into(value.trim(), &mut folded);
                    if folded.is_empty() || folded.len() >= TEXT_LIMIT {
                        return;
                    }
                    let exact = match mode {
                        chessdb::text::TextMatch::Exact => true,
                        chessdb::text::TextMatch::Prefix => false,
                        _ => return,
                    };
                    let lo = text_prefix(tag, &folded, exact);
                    let hi = successor(lo.clone());
                    (lo, hi)
                }
                M::Number { field, min, max } => {
                    let tag = match field {
                        N::Year => 6,
                        N::MainlinePlies => 9,
                        _ => return,
                    };
                    (
                        number(tag, min.unwrap_or(0)),
                        successor(number(tag, max.unwrap_or(u32::MAX))),
                    )
                }
                M::Rating {
                    side,
                    kind,
                    min,
                    max,
                } if *kind == q::RatingKind::ELO => {
                    let tag = match side {
                        chessdb::metadata::PlayerSide::White => 7,
                        chessdb::metadata::PlayerSide::Black => 8,
                    };
                    (
                        number(tag, min.unwrap_or(0)),
                        successor(number(tag, max.unwrap_or(u32::MAX))),
                    )
                }
                _ => return,
            };
            if bounds.0 < bounds.1 {
                out.push(bounds);
            }
        }
        _ => {}
    }
}
// Candidate exclusion must preserve observable metadata decoding errors,
// not just the Yes set. Until broader domains are certified, refuse gates
// when any referenced predicate could encounter unsupported/undecodable facts.
pub(super) fn safe_gate(p: &Pinned<'_>, e: &q::Expr<q::RecordAtom>) -> bool {
    use q::{Expr, MetadataAtom as M, NumberField as N, RecordAtom, TextField as F};
    match e {
        Expr::True | Expr::False => true,
        Expr::All(xs) | Expr::Any(xs) => xs.iter().all(|e| safe_gate(p, e)),
        Expr::Not(x) => safe_gate(p, x),
        Expr::Atom(RecordAtom::Exists(_)) => true,
        Expr::Atom(RecordAtom::Metadata(M::Text { field, .. })) => {
            !p.uncertain_text
                && matches!(
                    field,
                    F::White | F::Black | F::Event | F::Site | F::Eco | F::Round
                )
        }
        Expr::Atom(RecordAtom::Metadata(M::Number { field, .. })) => {
            matches!(field, N::Year | N::MainlinePlies)
        }
        Expr::Atom(RecordAtom::Metadata(M::Rating { kind, .. })) => {
            p.narrow_rating_domain && *kind == q::RatingKind::ELO
        }
        _ => false,
    }
}
pub(super) fn candidates(
    p: &Pinned<'_>,
    query: &q::Query,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    if !safe_gate(p, query.expression()) || seal(p.tables, p.tx, p.sid)?.is_none() {
        return Ok(None);
    }
    // Header postings may include uncertain text, which is harmless as a
    // superset. All unsupported or negative predicates stay on replay.
    let records = p.count()?;
    if records < 1024 {
        return Ok(None);
    }
    let mut ranges = Vec::new();
    required(query.expression(), &mut ranges);
    let mut best: Option<Vec<GameId>> = None;
    use std::ops::Bound;
    for (lo, hi) in ranges {
        let limit = best
            .as_ref()
            .map_or((records / 4).min(MAX_CANDIDATES as u64) as usize, Vec::len);
        if limit == 0 {
            break;
        }
        let mut ids = Vec::new();
        let mut exceeded = false;
        for row in p
            .tables
            .meta
            .range(
                p.tx,
                &(
                    Bound::Included(lo.as_slice()),
                    Bound::Excluded(hi.as_slice()),
                ),
            )
            .map_err(io)?
        {
            c.check()?;
            let (k, v) = row.map_err(io)?;
            if k.len() < PREFIX.len() + 9 {
                return Err(bad("research metadata key"));
            }
            let group = u64::from_be_bytes(k[k.len() - 8..].try_into().unwrap());
            if group > u64::MAX / GROUP {
                return Err(bad("research metadata shard"));
            }
            let members = decode(v)?;
            if ids.len() + members.len() > limit {
                exceeded = true;
                break;
            }
            ids.extend(
                members
                    .into_iter()
                    .map(|i| GameId(group * GROUP + u64::from(i))),
            );
        }
        if !exceeded {
            ids.sort_unstable();
            ids.dedup();
            best = Some(ids);
        }
    }
    Ok(best)
}
pub(super) fn verify(p: &Pinned<'_>, c: &Cancel) -> Result<usize> {
    let s = seal(p.tables, p.tx, p.sid)?.ok_or_else(|| bad("research metadata not current"))?;
    let mut expected: BTreeMap<Vec<u8>, Vec<u16>> = BTreeMap::new();
    let mut count = 0;
    for id in p.tables.ids(p.tx)? {
        c.check()?;
        let h = p.tables.header(p.tx, id)?;
        for k in header_postings(&h) {
            expected.entry(k).or_default().push((id.0 % GROUP) as u16);
        }
        count += 1;
    }
    let mut digest = [0; 32];
    for row in p.tables.meta.prefix_iter(p.tx, PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        if expected.remove(k) != Some(decode(v)?) {
            return Err(bad("research metadata semantic mismatch"));
        }
        xor_record(&mut digest, 67, k, v);
    }
    if !expected.is_empty() || digest != s.digest {
        return Err(bad("research metadata integrity"));
    }
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn posting_roundtrip() {
        for n in [1, 4096, 4097, 65536] {
            let ids: Vec<_> = (0..n).map(|i| i as u16).collect();
            assert_eq!(decode(&encode(&ids)).unwrap(), ids);
        }
        let p = text_prefix(1, "a\0b", false);
        let k = shard(text_prefix(1, "a\0bc", true), GameId(1));
        assert!(k.starts_with(&p));
    }
}
