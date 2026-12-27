//! B06 research-only compact canonical metadata postings, separately sealed.
//! Every candidate is evaluated by the existing query interpreter.
use super::*;
use chessdb::query as q;
use std::collections::BTreeSet;
const GROUP: u64 = 65536;
const TEXT_LIMIT: usize = 128;
const MAX_CANDIDATES: usize = 65536;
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
    let Some(v) = tables.meta.get(t, lane.meta_seal()).map_err(io)? else {
        return Ok(None);
    };
    if v.len() != 40 {
        return Err(bad("packed metadata seal"));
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
    tables.meta.put(t, s.lane.meta_seal(), &v).map_err(io)
}
pub(super) fn clear(tables: Tables, t: &mut RwTxn, lane: AccelLane, c: &Cancel) -> Result<()> {
    tables.meta.delete(t, lane.meta_seal()).map_err(io)?;
    clear_meta_prefix(tables, t, lane.meta_prefix(), c)
}
fn text_prefix(lane: AccelLane, tag: u8, folded: &str, exact: bool) -> Vec<u8> {
    let mut k = lane.meta_prefix().to_vec();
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
fn number(lane: AccelLane, tag: u8, n: u32) -> Vec<u8> {
    let mut k = lane.meta_prefix().to_vec();
    k.push(tag);
    k.extend(n.to_be_bytes());
    k
}
fn shard(mut k: Vec<u8>, id: GameId) -> Vec<u8> {
    k.extend((id.0 / GROUP).to_be_bytes());
    k
}
fn postings(lane: AccelLane, g: Option<&Game>) -> BTreeSet<Vec<u8>> {
    let Some(g) = g else { return BTreeSet::new() };
    header_postings(lane, &g.header)
}
fn header_postings(lane: AccelLane, h: &Header) -> BTreeSet<Vec<u8>> {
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
                out.insert(shard(text_prefix(lane, tag, &folded, true), h.id));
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
            out.insert(shard(number(lane, tag, n), h.id));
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
// Count-only requests read the maintained cardinality and validate the
// physical shape. Full verification independently reconstructs every member.
pub(super) fn cardinality(v: &[u8]) -> Result<usize> {
    if v.len() < 5 {
        return Err(bad("research posting cardinality shape"));
    }
    let n = u32::from_le_bytes(v[1..5].try_into().unwrap()) as usize;
    if n == 0 || n > GROUP as usize {
        return Err(bad("research posting cardinality"));
    }
    match v[0] {
        0 if n <= 4096 && v.len() == 5 + 2 * n => Ok(n),
        1 if n > 4096 && v.len() == 8197 => Ok(n),
        _ => Err(bad("research posting cardinality codec")),
    }
}
// Mutating a dense bitmap does not require expanding 65K IDs.
// The only conversion occurs when crossing the sparse/dense threshold.
pub(super) fn edit(v: Option<&[u8]>, lane: u16, add: bool) -> Result<Option<Vec<u8>>> {
    if let Some(v) = v {
        let n = cardinality(v)?;
        if v[0] == 1 && (add || n > 4097) {
            let at = 5 + usize::from(lane) / 8;
            let mask = 1u8 << (lane % 8);
            if (v[at] & mask != 0) == add {
                return Err(bad("research dense posting membership"));
            }
            let mut out = v.to_vec();
            if add {
                out[at] |= mask;
            } else {
                out[at] &= !mask;
            }
            let next = if add { n + 1 } else { n - 1 };
            if next > GROUP as usize {
                return Err(bad("research dense posting overflow"));
            }
            out[1..5].copy_from_slice(&(next as u32).to_le_bytes());
            return Ok(Some(out));
        }
    }
    let mut ids = v.map(decode).transpose()?.unwrap_or_default();
    match (ids.binary_search(&lane), add) {
        (Err(i), true) => ids.insert(i, lane),
        (Ok(i), false) => {
            ids.remove(i);
        }
        _ => return Err(bad("research posting membership")),
    }
    Ok((!ids.is_empty()).then(|| encode(&ids)))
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
    let a = postings(s.lane, old);
    let b = postings(s.lane, new);
    let id = old.or(new).unwrap().header.id;
    let lane = (id.0 % GROUP) as u16;
    for (k, add) in a
        .difference(&b)
        .map(|k| (k, false))
        .chain(b.difference(&a).map(|k| (k, true)))
    {
        c.check()?;
        let prior = tables.meta.get(t, k).map_err(io)?;
        let next = edit(prior, lane, add)?;
        if let Some(v) = prior {
            xor_record(&mut s.digest, 67, k, v);
        }
        if let Some(v) = next {
            xor_record(&mut s.digest, 67, k, &v);
            tables.meta.put(t, k, &v).map_err(io)?;
        } else if !tables.meta.delete(t, k).map_err(io)? {
            return Err(bad("research metadata missing deletion"));
        }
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
    if tables.meta.get(t, lane.meta_seal()).map_err(io)?.is_some() {
        return Err(Error::Invalid("packed metadata already configured".into()));
    }
    let mut s = Seal {
        lane,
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
        for k in header_postings(lane, &h) {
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
fn required(lane: AccelLane, e: &q::Expr<q::RecordAtom>, out: &mut Vec<(Vec<u8>, Vec<u8>)>) {
    use q::{Expr, MetadataAtom as M, NumberField as N, RecordAtom, TextField as F};
    if out.len() >= 4 {
        return;
    }
    match e {
        Expr::All(xs) => {
            for x in xs {
                required(lane, x, out);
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
                    let lo = text_prefix(lane, tag, &folded, exact);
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
                        number(lane, tag, min.unwrap_or(0)),
                        successor(number(lane, tag, max.unwrap_or(u32::MAX))),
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
                        number(lane, tag, min.unwrap_or(0)),
                        successor(number(lane, tag, max.unwrap_or(u32::MAX))),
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
// A single short exact-text predicate has one ordered shard directory.
// Cache the borrowed current shard; no candidate vector is allocated.
// This is exclusion only: the caller still evaluates the canonical header.
pub(super) struct ExactTextGate<'a> {
    prefix: Vec<u8>,
    group: Option<u64>,
    value: Option<&'a [u8]>,
}
impl<'a> ExactTextGate<'a> {
    pub(super) fn new(p: &Pinned<'a>, query: &q::Query, lane: AccelLane) -> Result<Option<Self>> {
        use q::{Expr, MetadataAtom, RecordAtom, TextField};
        let Expr::Atom(RecordAtom::Metadata(MetadataAtom::Text { field, mode, value })) =
            query.expression()
        else {
            return Ok(None);
        };
        if *mode != chessdb::text::TextMatch::Exact
            || !safe_gate(p, query.expression())
            || seal(p.tables, p.tx, p.sid, lane)?.is_none()
        {
            return Ok(None);
        }
        let tag = match field {
            TextField::White => 1,
            TextField::Black => 2,
            TextField::Event => 3,
            TextField::Site => 4,
            TextField::Eco => 5,
            _ => return Ok(None),
        };
        let mut folded = String::new();
        chessdb::text::fold_into(value.trim(), &mut folded);
        if folded.is_empty() || folded.len() >= TEXT_LIMIT {
            return Ok(None);
        }
        Ok(Some(Self {
            prefix: text_prefix(lane, tag, &folded, true),
            group: None,
            value: None,
        }))
    }
    pub(super) fn permits(&mut self, p: &Pinned<'a>, id: GameId) -> Result<bool> {
        let group = id.0 / GROUP;
        if self.group != Some(group) {
            let key = shard(self.prefix.clone(), id);
            let v = p.tables.meta.get(p.tx, &key).map_err(io)?;
            if let Some(v) = v {
                let n = cardinality(v)?;
                if v[0] == 0 {
                    let mut prev = None;
                    for b in v[5..].chunks_exact(2) {
                        let lane = u16::from_le_bytes(b.try_into().unwrap());
                        if prev.is_some_and(|x| x >= lane) {
                            return Err(bad("research metadata posting order"));
                        }
                        prev = Some(lane);
                    }
                } else if v[5..]
                    .iter()
                    .map(|b| b.count_ones() as usize)
                    .sum::<usize>()
                    != n
                {
                    return Err(bad("research metadata posting count"));
                }
            }
            self.group = Some(group);
            self.value = v;
        }
        let Some(v) = self.value else {
            return Ok(false);
        };
        let lane = (id.0 % GROUP) as u16;
        if v[0] == 1 {
            return Ok(v[5 + usize::from(lane) / 8] & (1 << (lane % 8)) != 0);
        }
        let mut lo = 0;
        let mut hi = (v.len() - 5) / 2;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let x = u16::from_le_bytes(v[5 + 2 * mid..7 + 2 * mid].try_into().unwrap());
            match x.cmp(&lane) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok(true),
            }
        }
        Ok(false)
    }
}
// Exact index-only page for a single certified scalar predicate.
// One canonical value per record per field makes these posting ranges
// disjoint. No header or replay is needed to prove membership.
pub(super) fn exact_page(
    p: &Pinned<'_>,
    query: &q::Query,
    request: &q::PageRequest,
    lane: AccelLane,
    c: &impl QueryCancel,
) -> Result<Option<chessdb_exec::query::MeasuredPage>> {
    if query.sort() != q::Sort::Id
        || query.eligibility() != q::Eligibility::Games
        || !matches!(
            query.expression(),
            q::Expr::Atom(q::RecordAtom::Metadata(_))
        )
        || !safe_gate(p, query.expression())
        || seal(p.tables, p.tx, p.sid, lane)?.is_none()
    {
        return Ok(None);
    }
    let domain = NativeDomain::get(p.tables, p.tx, p.sid)?;
    if !domain.all_games() && p.tables.facts.stat(p.tx).map_err(io)?.entries != 0 {
        return Ok(None);
    }
    let mut ranges = Vec::new();
    required(lane, query.expression(), &mut ranges);
    if ranges.len() != 1 {
        return Ok(None);
    }
    q::validate_capabilities(query, &NativeQueryCapabilities::page())
        .map_err(shared_query_error)?;
    let prepared = request
        .prepare(p.sid, query, None)
        .map_err(shared_query_error)?;
    let after = prepared.boundary().map(|k| k.id());
    let limit = request.limit();
    let (lo, hi) = ranges.pop().unwrap();
    let mut best = BTreeSet::new();
    let mut n = 0u64;
    use std::ops::Bound;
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
        if k.len() < lane.meta_prefix().len() + 9 {
            return Err(bad("research metadata exact key"));
        }
        let group = u64::from_be_bytes(k[k.len() - 8..].try_into().unwrap());
        if group > u64::MAX / GROUP {
            return Err(bad("research metadata exact group"));
        }
        if request.wants_total() {
            n = n
                .checked_add(cardinality(v)? as u64)
                .ok_or_else(|| bad("research metadata total"))?;
        }
        if limit == 0 || after.is_some_and(|a| group < a.0 / GROUP) {
            continue;
        }
        // For an arbitrary value range, retain only the smallest page+1 IDs.
        // Later shards of a value may be skipped once the retained boundary
        // is before this shard, but still contribute to counted totals.
        if best.len() > limit
            && best
                .last()
                .is_some_and(|k: &q::SortKey| k.id().0 / GROUP < group)
        {
            continue;
        }
        for lane in decode(v)? {
            let id = GameId(group * GROUP + u64::from(lane));
            if after.is_some_and(|a| id <= a) {
                continue;
            }
            let k = q::SortKey::by_id(id);
            if best.len() > limit && best.last().is_some_and(|last| k >= *last) {
                break;
            }
            best.insert(k);
            if best.len() > limit + 1 {
                best.pop_last();
            }
        }
    }
    let more = best.len() > limit;
    if more {
        best.pop_last();
    }
    let total = request.wants_total().then_some(n);
    let mut diagnostics = chessdb_exec::query::ExecutionDiagnostics::default();
    diagnostics.header_only = true;
    diagnostics.resumed_id_scan = after.is_some() && !request.wants_total();
    diagnostics.matches = total.unwrap_or(best.len() as u64 + u64::from(more));
    let page = prepared
        .finish_ordered(
            best.into_iter().collect::<Vec<_>>().into_iter(),
            more,
            total,
        )
        .map_err(shared_query_error)?;
    Ok(Some(chessdb_exec::query::MeasuredPage {
        page,
        diagnostics,
    }))
}
pub(super) fn candidates(
    p: &Pinned<'_>,
    query: &q::Query,
    lane: AccelLane,
    c: &impl QueryCancel,
) -> Result<Option<Vec<GameId>>> {
    if !safe_gate(p, query.expression()) || seal(p.tables, p.tx, p.sid, lane)?.is_none() {
        return Ok(None);
    }
    // Header postings may include uncertain text, which is harmless as a
    // superset. All unsupported or negative predicates stay on replay.
    let records = p.count()?;
    if records < 1024 {
        return Ok(None);
    }
    let mut ranges = Vec::new();
    required(lane, query.expression(), &mut ranges);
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
            if k.len() < lane.meta_prefix().len() + 9 {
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
pub(super) fn verify(p: &Pinned<'_>, lane: AccelLane, c: &Cancel) -> Result<usize> {
    let s = seal(p.tables, p.tx, p.sid, lane)?.ok_or_else(|| bad("packed metadata not current"))?;
    let mut expected: BTreeMap<Vec<u8>, Vec<u16>> = BTreeMap::new();
    let mut count = 0;
    for id in p.tables.ids(p.tx)? {
        c.check()?;
        let h = p.tables.header(p.tx, id)?;
        for k in header_postings(lane, &h) {
            expected.entry(k).or_default().push((id.0 % GROUP) as u16);
        }
        count += 1;
    }
    let mut digest = [0; 32];
    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, lane.meta_prefix())
        .map_err(io)?
    {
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
    fn dense_edits_and_threshold() {
        let members: Vec<u16> = (0..4096).collect();
        let v = encode(&members);
        let dense = edit(Some(&v), 65535, true).unwrap().unwrap();
        assert_eq!(cardinality(&dense).unwrap(), 4097);
        assert_eq!(dense[0], 1);
        let more = edit(Some(&dense), 65534, true).unwrap().unwrap();
        assert_eq!(cardinality(&more).unwrap(), 4098);
        assert!(edit(Some(&more), 65534, true).is_err());
        assert!(edit(Some(&more), 65533, false).is_err());
        let dense = edit(Some(&more), 65534, false).unwrap().unwrap();
        let sparse = edit(Some(&dense), 65535, false).unwrap().unwrap();
        assert_eq!(sparse, v);
        assert_eq!(decode(&sparse).unwrap(), members);
    }
    #[test]
    fn posting_roundtrip() {
        for n in [1, 4096, 4097, 65536] {
            let ids: Vec<_> = (0..n).map(|i| i as u16).collect();
            assert_eq!(decode(&encode(&ids)).unwrap(), ids);
        }
        let p = text_prefix(AccelLane::Prod, 1, "a\0b", false);
        let k = shard(text_prefix(AccelLane::Prod, 1, "a\0bc", true), GameId(1));
        assert!(k.starts_with(&p));
    }
}
