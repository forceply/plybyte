//! Mutable representation of P3 semantic keys and posting codec.
//! Fingerprint-routed singleton references; rare positions inline, frequent positions split into
//! stable ID-range blocks. No writer, pager, or transaction manager here.
//! Promotion/demotion touches at most the rare threshold plus one game group.
use super::*;
const RARE: u64 = 8;
const SPAN: u64 = 128;
pub const DEFAULT_BITS: u8 = 48;
pub trait Write: DiskRead {
    fn put(&mut self, k: &[u8], v: &[u8]) -> Result<()>;
    fn remove(&mut self, k: &[u8]) -> Result<()>;
    fn header(&self, id: GameId) -> Result<Header>;
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game>;
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditStats {
    pub positions_changed: u64,
    pub posting_writes: u64,
    pub aggregate_writes: u64,
    pub promotions: u64,
    pub demotions: u64,
}
fn hkey(k: &Key) -> Vec<u8> {
    prefix(1, &k.0)
}
fn bprefix(k: &Key) -> Vec<u8> {
    prefix(2, &k.0)
}
fn bkey(k: &Key, id: GameId) -> Vec<u8> {
    block_key(&bprefix(k), GameId(id.0 / SPAN))
}
fn akey(k: &Key) -> Vec<u8> {
    prefix(3, &k.0)
}
fn groups(g: Option<&Game>, c: &Cancel) -> Result<BTreeMap<Key, Vec<Hit>>> {
    let mut out = BTreeMap::<Key, Vec<Hit>>::new();
    if let Some(g) = g {
        walk(g, Scope::AllVariations, c, |k, h| {
            out.entry(k).or_default().push(h);
            Ok(())
        })?;
    }
    Ok(out)
}
fn skey(k: &Key, bits: u8) -> Result<Vec<u8>> {
    if bits == 128 {
        let (a, b) = k.fingerprint128();
        let mut v = prefix(4, &a.to_be_bytes());
        v.extend(b.to_be_bytes());
        return Ok(v);
    }
    if bits > 64 {
        return Err(Error::Invalid("fingerprint width".into()));
    }
    let bytes = k.fingerprint(bits).to_be_bytes();
    Ok(prefix(4, &bytes[8 - usize::from(bits.div_ceil(8))..]))
}
fn singleton_get(
    r: &impl DiskRead,
    k: &Key,
    bits: u8,
    c: &Cancel,
    mut game: impl FnMut(GameId, &Cancel) -> Result<Game>,
) -> Result<Option<Hit>> {
    let route = skey(k, bits)?;
    let Some(v) = r.get(&route, MAX_BLOCK)? else {
        return Ok(None);
    };
    let mut found = None;
    // A bucket can contain references to unrelated positions. Every candidate
    // must replay to the complete semantic key, even at 128 bits.
    for h in unpack(&v, c)? {
        let g = game(h.game, c)?;
        if g.header.id != h.game {
            return Err(err("singleton game identity"));
        }
        let actual = key_at(&g, &h, c)?;
        if skey(&actual, bits)? != route {
            return Err(err("singleton route mismatch"));
        }
        if actual == *k && found.replace(h).is_some() {
            return Err(err("duplicate singleton match"));
        }
    }
    Ok(found)
}
fn load(
    r: &impl DiskRead,
    k: &Key,
    bits: u8,
    c: &Cancel,
    game: impl FnMut(GameId, &Cancel) -> Result<Game>,
) -> Result<(u64, Vec<Hit>, bool)> {
    let Some(v) = r.get(&hkey(k), MAX_BLOCK + 8)? else {
        return Ok(match singleton_get(r, k, bits, c, game)? {
            Some(h) => (1, vec![h], true),
            None => (0, vec![], false),
        });
    };
    let n = u64_at(&v, 0)?;
    if n == 0 {
        return Err(err("zero mutable count"));
    }
    if n <= RARE {
        let hits = unpack(&v[8..], c)?;
        if counts(&hits)[1] != n || hits.len() == 1 {
            return Err(err("rare count mismatch"));
        }
        Ok((n, hits, false))
    } else {
        if v.len() != 8 {
            return Err(err("frequent header length"));
        }
        Ok((n, vec![], false))
    }
}
fn singleton_edit(
    w: &mut impl Write,
    k: &Key,
    bits: u8,
    remove: Option<&Hit>,
    add: Option<&Hit>,
    s: &mut EditStats,
    c: &Cancel,
) -> Result<()> {
    let route = skey(k, bits)?;
    let mut hits = match w.get(&route, MAX_BLOCK)? {
        Some(v) => unpack(&v, c)?,
        None => vec![],
    };
    if let Some(h) = remove {
        let i = hits
            .iter()
            .position(|v| v == h)
            .ok_or_else(|| err("missing singleton reference"))?;
        hits.remove(i);
    }
    if let Some(h) = add {
        if hits.contains(h) {
            return Err(err("duplicate singleton reference"));
        }
        hits.push(h.clone());
        hits.sort_unstable();
    }
    write_block(w, &route, &hits, s)
}
fn replace_group(hits: &mut Vec<Hit>, id: GameId, old: &[Hit], new: &[Hit]) -> Result<()> {
    let from = hits.partition_point(|h| h.game < id);
    let to = hits.partition_point(|h| h.game <= id);
    if &hits[from..to] != old {
        return Err(err("old posting mismatch"));
    }
    hits.splice(from..to, new.iter().cloned());
    Ok(())
}
fn scope_hits(hits: &[Hit], which: usize) -> impl Iterator<Item = &Hit> {
    hits.iter()
        .filter(move |h| which >= 2 || h.variation.is_empty())
        .take(if which.is_multiple_of(2) {
            1
        } else {
            usize::MAX
        })
}
fn values(s: &OpeningStats) -> [u64; 8] {
    [
        s.count,
        s.white_wins,
        s.black_wins,
        s.draws,
        s.unfinished,
        s.unknown,
        s.rating_sum,
        s.rating_count,
    ]
}
fn from_values(n: [u64; 8]) -> OpeningStats {
    OpeningStats {
        count: n[0],
        white_wins: n[1],
        black_wins: n[2],
        draws: n[3],
        unfinished: n[4],
        unknown: n[5],
        rating_sum: n[6],
        rating_count: n[7],
    }
}
fn contribution(cache: &mut [Stats; 4], hits: &[Hit], header: &Header, add: bool) -> Result<()> {
    for (i, s) in cache.iter_mut().enumerate() {
        let mut part = Stats::new();
        for h in scope_hits(hits, i) {
            accumulate(&mut part, h.next, header);
        }
        for (word, v) in part {
            let mut n = values(s.get(&word).unwrap_or(&OpeningStats::default()));
            for (a, b) in n.iter_mut().zip(values(&v)) {
                *a = if add {
                    a.checked_add(b)
                } else {
                    a.checked_sub(b)
                }
                .ok_or_else(|| err("aggregate delta overflow/underflow"))?;
            }
            if n[0] == 0 {
                if n.iter().any(|&x| x != 0) {
                    return Err(err("nonzero empty aggregate"));
                }
                s.remove(&word);
            } else {
                s.insert(word, from_values(n));
            }
        }
    }
    Ok(())
}
/// Apply a game-local complete occurrence contribution to a selected
/// independent opening aggregate. Same scope and rating semantics as
/// the exact-postings aggregate cache.
pub fn opening_contribution(
    cache: &mut [Stats; 4],
    hits: &[Hit],
    header: &Header,
    add: bool,
) -> Result<()> {
    contribution(cache, hits, header, add)
}
fn encode_cache(cache: &[Stats; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in cache {
        out.extend((s.len() as u32).to_le_bytes());
        for (&m, v) in s {
            out.extend(m.map_or(0, |m| u32::from(m) + 1).to_le_bytes());
            for n in values(v) {
                out.extend(n.to_le_bytes());
            }
        }
    }
    out
}
fn numeric(h: &Header) -> (Fact<Score>, Option<u32>, Option<u32>) {
    (
        h.result,
        known_rating(h.white_elo),
        known_rating(h.black_elo),
    )
}
fn write_header(
    w: &mut impl Write,
    k: &Key,
    n: u64,
    hits: &[Hit],
    s: &mut EditStats,
) -> Result<()> {
    if n == 0 {
        w.remove(&hkey(k))?;
    } else {
        let mut b = n.to_le_bytes().to_vec();
        if n <= RARE {
            b.extend(block(hits)?);
        }
        w.put(&hkey(k), &b)?;
    }
    s.posting_writes += 1;
    Ok(())
}
// Internal transaction/visitor parameters are explicit to avoid hidden state.
#[allow(clippy::too_many_arguments)]
fn transition(
    w: &mut impl Write,
    k: &Key,
    bits: u8,
    previous: u64,
    old_single: Option<&Hit>,
    next: u64,
    hits: &[Hit],
    s: &mut EditStats,
    c: &Cancel,
) -> Result<()> {
    let new_single = (next == 1 && hits.len() == 1).then(|| &hits[0]);
    if old_single.is_some() || new_single.is_some() {
        // Old singleton references were removed in a prepass, so a move
        // retaining the same game/path/ply/next identity can cross a colliding route.
        if let Some(h) = new_single {
            singleton_edit(w, k, bits, None, Some(h), s, c)?;
        }
    }
    if old_single.is_none() && previous != 0 && (next == 0 || new_single.is_some()) {
        w.remove(&hkey(k))?;
        s.posting_writes += 1;
    } else if next != 0 && new_single.is_none() {
        write_header(w, k, next, hits, s)?;
    }
    Ok(())
}
fn write_block(w: &mut impl Write, k: &[u8], hits: &[Hit], s: &mut EditStats) -> Result<()> {
    if hits.is_empty() {
        w.remove(k)?;
    } else {
        w.put(k, &block(hits)?)?;
    }
    s.posting_writes += 1;
    Ok(())
}
fn cache_write(w: &mut impl Write, k: &Key, cache: &[Stats; 4], s: &mut EditStats) -> Result<()> {
    let b = encode_cache(cache);
    if b.len() > MAX_BLOCK {
        return Err(err("mutable aggregate bound"));
    }
    w.put(&akey(k), &b)?;
    s.aggregate_writes += 1;
    Ok(())
}
/// Update only changed position groups. Current source headers must already
/// reflect the new game within this same, still-uncommitted native transaction.
pub fn apply(
    w: &mut impl Write,
    old: Option<&Game>,
    new: Option<&Game>,
    c: &Cancel,
) -> Result<EditStats> {
    apply_bits(w, old, new, DEFAULT_BITS, c)
}
/// Compare the move tree, ignoring all annotations.
pub fn same_line(a: &Line, b: &Line) -> bool {
    a.moves.len() == b.moves.len()
        && a.moves.iter().zip(&b.moves).all(|(a, b)| {
            a.word == b.word
                && a.alternatives.len() == b.alternatives.len()
                && a.alternatives
                    .iter()
                    .zip(&b.alternatives)
                    .all(|(a, b)| same_line(a, b))
        })
}

/// An unchanged tree cannot change any occurrence, count or route. Only
/// existing full-key cached statistics require a delta. Singleton/rare
/// aggregates read current headers at query time, so do not replay their
/// fingerprint references or decode their posting lists on rating edits.
fn update_numeric_only(
    w: &mut impl Write,
    old: &Game,
    new: &Game,
    c: &Cancel,
) -> Result<EditStats> {
    let mut stats = EditStats::default();
    for (key, hits) in groups(Some(old), c)? {
        c.check()?;
        let Some(bytes) = w.get(&akey(&key), MAX_BLOCK)? else {
            continue;
        };
        let h = w
            .get(&hkey(&key), 8)?
            .ok_or_else(|| err("cached aggregate without frequent header"))?;
        if h.len() != 8 || u64_at(&h, 0)? <= RARE {
            return Err(err("aggregate frequency mismatch"));
        }
        let mut cache: [Stats; 4] = Default::default();
        for (i, v) in cache.iter_mut().enumerate() {
            *v = sidecar::read_stats(&bytes, i, c)?;
        }
        contribution(&mut cache, &hits, &old.header, false)?;
        contribution(&mut cache, &hits, &new.header, true)?;
        if encode_cache(&cache) != bytes {
            cache_write(w, &key, &cache, &mut stats)?;
            stats.positions_changed += 1;
        }
    }
    Ok(stats)
}

pub fn apply_bits(
    w: &mut impl Write,
    old: Option<&Game>,
    new: Option<&Game>,
    bits: u8,
    c: &Cancel,
) -> Result<EditStats> {
    let id = old.or(new).ok_or_else(|| err("empty change"))?.header.id;
    if old.is_some_and(|g| g.header.id != id) || new.is_some_and(|g| g.header.id != id) {
        return Err(err("mutation identity"));
    }
    // Annotation and text-only edits cannot affect position groups or stats.
    if let (Some(a), Some(b)) = (old, new) {
        if a.start == b.start && same_line(&a.line, &b.line) {
            if numeric(&a.header) == numeric(&b.header) {
                return Ok(EditStats::default());
            }
            return update_numeric_only(w, a, b, c);
        }
    }
    let a = groups(old, c)?;
    let b = groups(new, c)?;
    let keys = a.keys().chain(b.keys()).cloned().collect::<BTreeSet<_>>();
    let stats_changed = old
        .zip(new)
        .is_some_and(|(a, b)| numeric(&a.header) != numeric(&b.header));
    let mut s = EditStats::default();
    let mut work = Vec::new();
    for k in keys {
        c.check()?;
        let old_hits = a.get(&k).map_or(&[][..], Vec::as_slice);
        let new_hits = b.get(&k).map_or(&[][..], Vec::as_slice);
        if old_hits == new_hits && !stats_changed {
            continue;
        }
        let (n, inline, single) = load(w, &k, bits, c, |gid, c| {
            if let Some(g) = old.filter(|g| g.header.id == gid) {
                return Ok(g.clone());
            }
            w.game(gid, c)
        })?;
        work.push((k, n, inline, single));
    }
    // Remove ALL changed old singleton references before inserting any new
    // ones. An edit can move the same reference between colliding board keys.
    for (k, _, inline, single) in &work {
        if *single
            && a.get(k).map_or(&[][..], Vec::as_slice) != b.get(k).map_or(&[][..], Vec::as_slice)
        {
            singleton_edit(w, k, bits, Some(&inline[0]), None, &mut s, c)?;
        }
    }
    for (k, n, mut inline, single) in work {
        c.check()?;
        let old_hits = a.get(&k).map_or(&[][..], Vec::as_slice);
        let new_hits = b.get(&k).map_or(&[][..], Vec::as_slice);
        let prior = single.then(|| inline[0].clone());
        let next = n
            .checked_sub(u64::from(!old_hits.is_empty()))
            .and_then(|n| n.checked_add(u64::from(!new_hits.is_empty())))
            .ok_or_else(|| err("mutable count delta"))?;
        if n <= RARE {
            if old_hits == new_hits {
                continue;
            }
            replace_group(&mut inline, id, old_hits, new_hits)?;
            transition(w, &k, bits, n, prior.as_ref(), next, &inline, &mut s, c)?;
            if next > RARE {
                // At most nine game groups, even for the standard initial board.
                let mut cache: [Stats; 4] = Default::default();
                let mut from = 0;
                while from < inline.len() {
                    let g = inline[from].game;
                    let end = from + inline[from..].partition_point(|h| h.game == g);
                    contribution(&mut cache, &inline[from..end], &w.header(g)?, true)?;
                    from = end;
                }
                let mut from = 0;
                while from < inline.len() {
                    let bucket = inline[from].game.0 / SPAN;
                    let end = from + inline[from..].partition_point(|h| h.game.0 / SPAN == bucket);
                    write_block(w, &bkey(&k, inline[from].game), &inline[from..end], &mut s)?;
                    from = end;
                }
                cache_write(w, &k, &cache, &mut s)?;
                s.promotions += 1;
            }
        } else {
            let bk = bkey(&k, id);
            if old_hits != new_hits {
                let mut hits = match w.get(&bk, MAX_BLOCK)? {
                    Some(v) => unpack(&v, c)?,
                    None => vec![],
                };
                replace_group(&mut hits, id, old_hits, new_hits)?;
                write_block(w, &bk, &hits, &mut s)?;
            }
            if next <= RARE {
                let p = bprefix(&k);
                let mut blocks = Vec::new();
                let mut all = Vec::new();
                w.scan(&p, &end(&p), &mut |key, v| {
                    c.check()?;
                    let h = unpack(v, c)?;
                    if blocks.len() >= RARE as usize || h.is_empty() {
                        return Err(err("demotion bound"));
                    }
                    blocks.push(key.to_vec());
                    all.extend(h);
                    Ok(true)
                })?;
                if counts(&all)[1] != next {
                    return Err(err("demotion count"));
                }
                for key in blocks {
                    w.remove(&key)?;
                    s.posting_writes += 1;
                }
                transition(w, &k, bits, n, None, next, &all, &mut s, c)?;
                w.remove(&akey(&k))?;
                s.aggregate_writes += 1;
                s.demotions += 1;
            } else {
                if n != next {
                    write_header(w, &k, next, &[], &mut s)?;
                }
                let bytes = w
                    .get(&akey(&k), MAX_BLOCK)?
                    .ok_or_else(|| err("missing frequent aggregate"))?;
                let mut cache: [Stats; 4] = Default::default();
                for (i, v) in cache.iter_mut().enumerate() {
                    *v = sidecar::read_stats(&bytes, i, c)?;
                }
                if let Some(g) = old {
                    contribution(&mut cache, old_hits, &g.header, false)?;
                }
                if let Some(g) = new {
                    contribution(&mut cache, new_hits, &g.header, true)?;
                }
                cache_write(w, &k, &cache, &mut s)?;
            }
        }
        s.positions_changed += 1;
    }
    Ok(s)
}
fn which(p: &PositionQuery) -> usize {
    usize::from(p.scope == Scope::AllVariations) * 2
        + usize::from(p.occurrences == Occurrences::All)
}
// Internal transaction/visitor parameters are explicit to avoid hidden state.
#[allow(clippy::too_many_arguments)]
fn visit_exact_from(
    r: &impl DiskRead,
    k: &Key,
    bits: u8,
    source: &impl Source,
    c: &Cancel,
    after: Option<GameId>,
    allowed: Option<&BTreeSet<GameId>>,
    mut visit: impl FnMut(&[Hit]) -> Result<bool>,
) -> Result<()> {
    let (n, inline, _) = load(r, k, bits, c, |id, c| source.game(id, c))?;
    if n <= RARE {
        let mut i = 0;
        while i < inline.len() {
            c.check()?;
            let end = i + inline[i..].partition_point(|h| h.game == inline[i].game);
            if after.is_none_or(|a| inline[i].game > a)
                && allowed.is_none_or(|a| a.contains(&inline[i].game))
                && !visit(&inline[i..end])?
            {
                break;
            }
            i = end;
        }
        return Ok(());
    }
    if let Some(ids) = allowed {
        if ids.is_empty() {
            return Ok(());
        }
        // If metadata is selective, seek only candidate ID-range blocks.
        // The lower bound on occupied blocks is n/SPAN; avoid a long series
        // of random reads for broad predicates.
        if ids.len() as u64 <= n / 8 {
            let mut buckets = BTreeSet::new();
            for &id in ids {
                c.check()?;
                if after.is_none_or(|a| id > a) {
                    buckets.insert(id.0 / SPAN);
                }
            }
            if (buckets.len() as u64).saturating_mul(2) < n.div_ceil(SPAN) {
                for bucket in buckets {
                    c.check()?;
                    let key = block_key(&bprefix(k), GameId(bucket));
                    let Some(v) = r.get(&key, MAX_BLOCK)? else {
                        continue;
                    };
                    let hits = unpack(&v, c)?;
                    if hits.is_empty() || hits.iter().any(|h| h.game.0 / SPAN != bucket) {
                        return Err(err("mutable block range"));
                    }
                    let mut i = 0;
                    while i < hits.len() {
                        let id = hits[i].game;
                        let end = i + hits[i..].partition_point(|h| h.game == id);
                        if after.is_none_or(|a| id > a)
                            && ids.contains(&id)
                            && !visit(&hits[i..end])?
                        {
                            return Ok(());
                        }
                        i = end;
                    }
                }
                return Ok(());
            }
        }
    }
    let p = bprefix(k);
    let lower = after.map_or_else(|| p.clone(), |id| bkey(k, id));
    let mut seen = 0u64;
    let mut stopped = false;
    r.scan(&lower, &end(&p), &mut |key, v| {
        c.check()?;
        if key.len() != 49 {
            return Err(err("mutable block key"));
        }
        let bucket = u64::from_be_bytes(key[41..].try_into().unwrap());
        let hits = unpack(v, c)?;
        if hits.is_empty() || hits.iter().any(|h| h.game.0 / SPAN != bucket) {
            return Err(err("mutable block range"));
        }
        let mut i = 0;
        while i < hits.len() {
            c.check()?;
            let end = i + hits[i..].partition_point(|h| h.game == hits[i].game);
            if after.is_none_or(|a| hits[i].game > a)
                && allowed.is_none_or(|a| a.contains(&hits[i].game))
                && !visit(&hits[i..end])?
            {
                stopped = true;
                return Ok(false);
            }
            seen += 1;
            i = end;
        }
        Ok(true)
    })?;
    if after.is_none() && !stopped && seen != n {
        return Err(err("mutable posting count"));
    }
    Ok(())
}
fn visit_exact(
    r: &impl DiskRead,
    k: &Key,
    bits: u8,
    source: &impl Source,
    c: &Cancel,
    allowed: Option<&BTreeSet<GameId>>,
    mut visit: impl FnMut(&[Hit]) -> Result<()>,
) -> Result<()> {
    visit_exact_from(r, k, bits, source, c, None, allowed, |hits| {
        visit(hits)?;
        Ok(true)
    })
}
fn query_digest(q: &Query) -> Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    Ok(Sha256::digest(serde_json::to_vec(q).map_err(|e| Error::Invalid(e.to_string()))?).into())
}
fn cursor(source: &impl Source, digest: &[u8; 32], value: u64) -> Cursor {
    let mut opaque = b"MUTPAGE1".to_vec();
    opaque.extend(digest);
    opaque.extend(value.to_le_bytes());
    Cursor {
        snapshot: source.id(),
        opaque,
    }
}
fn after(source: &impl Source, digest: &[u8; 32], p: &PageRequest) -> Result<Option<u64>> {
    let Some(c) = &p.after else {
        return Ok(None);
    };
    if c.snapshot != source.id() {
        return Err(Error::Conflict);
    }
    if c.opaque.len() != 48 || &c.opaque[..8] != b"MUTPAGE1" || &c.opaque[8..40] != digest {
        return Err(Error::Invalid("cursor query mismatch".into()));
    }
    Ok(Some(u64::from_le_bytes(
        c.opaque[40..48].try_into().unwrap(),
    )))
}
/// ID-order exact searches seek directly to the containing posting block.
/// Other orderings/partial patterns use the bounded caller's full-query fallback.
// Internal transaction/visitor parameters are explicit to avoid hidden state.
#[allow(clippy::too_many_arguments)]
pub fn page_bits(
    r: &impl DiskRead,
    source: &impl Source,
    q: &Query,
    p: &PageRequest,
    ids: impl IntoIterator<Item = GameId>,
    allowed: Option<&BTreeSet<GameId>>,
    bits: u8,
    c: &Cancel,
) -> Result<Page> {
    if p.limit == 0 || p.limit > 10000 {
        return Err(Error::Invalid("page limit".into()));
    }
    let digest = query_digest(q)?;
    let after = after(source, &digest, p)?;
    let limit = p.limit as usize;
    if let Some(pos) = &q.position {
        if q.sort == Sort::Id {
            if let Position::Exact(start) = &pos.position {
                let k = Key::of(&start.board()?);
                let mut rows = Vec::new();
                visit_exact_from(r, &k, bits, source, c, after.map(GameId), allowed, |hits| {
                    let id = hits[0].game;
                    if allowed.is_some_and(|a| !a.contains(&id)) {
                        return Ok(true);
                    }
                    let h = source.header(id)?;
                    if !filter(&h, &q.filter) {
                        return Ok(true);
                    }
                    let hits: Vec<_> = scope_hits(hits, which(pos)).cloned().collect();
                    if !hits.is_empty() {
                        rows.push(Row { header: h, hits });
                    }
                    Ok(rows.len() <= limit)
                })?;
                let more = rows.len() > limit;
                rows.truncate(limit);
                let next = if more {
                    Some(cursor(source, &digest, rows.last().unwrap().header.id.0))
                } else {
                    None
                };
                let exact_total = if p.exact_total {
                    // Cache first-per-game counts independent of occurrence mode.
                    let cached = if q.filter == Filter::All {
                        r.get(&akey(&k), MAX_BLOCK)?
                            .map(|b| sidecar::read_stats(&b, which(pos) & !1, c))
                            .transpose()?
                    } else {
                        None
                    };
                    if let Some(cache) = cached {
                        Some(cache.values().try_fold(0u64, |n, s| {
                            n.checked_add(s.count).ok_or_else(|| err("count overflow"))
                        })?)
                    } else {
                        let mut n = 0u64;
                        visit_exact(r, &k, bits, source, c, allowed, |hits| {
                            let id = hits[0].game;
                            if allowed.is_none_or(|a| a.contains(&id))
                                && scope_hits(hits, which(pos) & !1).next().is_some()
                                && filter(&source.header(id)?, &q.filter)
                            {
                                n += 1;
                            }
                            Ok(())
                        })?;
                        Some(n)
                    }
                } else {
                    None
                };
                return Ok(Page {
                    rows,
                    next,
                    exact_total,
                });
            }
        }
    }
    let rows = query_bits(r, source, q, ids, allowed, bits, c)?;
    let total = rows.len();
    let offset =
        usize::try_from(after.unwrap_or(0)).map_err(|_| Error::Invalid("cursor offset".into()))?;
    if offset > total {
        return Err(Error::Invalid("cursor offset".into()));
    }
    let end = offset.saturating_add(limit).min(total);
    let next = (end < total).then(|| cursor(source, &digest, end as u64));
    Ok(Page {
        rows: rows.into_iter().skip(offset).take(limit).collect(),
        next,
        exact_total: p.exact_total.then_some(total as u64),
    })
}
/// Exact fallback for absent persistent accelerators. Same semantic key,
/// traversal and filter as the indexed path, without constructing an index.
fn scan_visit(
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = Result<GameId>>,
    c: &Cancel,
    mut visit: impl FnMut(Row) -> Result<bool>,
) -> Result<()> {
    let exact = match q.position.as_ref().map(|p| &p.position) {
        Some(Position::Exact(start)) => Some(Key::of(&start.board()?)),
        Some(Position::Partial { masks, turn }) => {
            if turn.is_some_and(|t| t > 1)
                || masks
                    .iter()
                    .any(|m| m.color > 1 || m.role > 5 || m.required & m.forbidden != 0)
            {
                return Err(Error::Invalid("invalid mask".into()));
            }
            None
        }
        None => None,
    };
    for id in ids {
        c.check()?;
        let id = id?;
        let header = source.header(id)?;
        if !filter(&header, &q.filter) {
            continue;
        }
        let mut hits = vec![];
        if let Some(p) = &q.position {
            walk_until(&source.game(id, c)?, p.scope, c, |k, h| {
                let matched = match &p.position {
                    Position::Exact(_) => exact.as_ref() == Some(&k),
                    Position::Partial { masks, turn } => k.matches(masks, *turn),
                };
                if matched {
                    hits.push(h);
                    return Ok(p.occurrences == Occurrences::All);
                }
                Ok(true)
            })?;
            if hits.is_empty() {
                continue;
            }
        }
        if !visit(Row { header, hits })? {
            break;
        }
    }
    c.check()
}
pub fn scan_query(
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = GameId>,
    c: &Cancel,
) -> Result<Vec<Row>> {
    let mut rows = vec![];
    scan_visit(source, q, ids.into_iter().map(Ok), c, |row| {
        rows.push(row);
        Ok(true)
    })?;
    sort_rows(&mut rows, q.sort);
    Ok(rows)
}
pub fn scan_page(
    source: &impl Source,
    q: &Query,
    p: &PageRequest,
    ids: impl IntoIterator<Item = GameId>,
    c: &Cancel,
) -> Result<Page> {
    scan_page_fallible(source, q, p, ids.into_iter().map(Ok), c)
}
/// Ordered native ID cursor input, with storage errors propagated. The
/// iterator is consumed only as far as necessary to satisfy the page.
pub fn scan_page_fallible(
    source: &impl Source,
    q: &Query,
    p: &PageRequest,
    ids: impl IntoIterator<Item = Result<GameId>>,
    c: &Cancel,
) -> Result<Page> {
    if p.limit == 0 || p.limit > 10000 {
        return Err(Error::Invalid("page limit".into()));
    }
    let digest = query_digest(q)?;
    let offset = usize::try_from(after(source, &digest, p)?.unwrap_or(0))
        .map_err(|_| Error::Invalid("cursor offset".into()))?;
    let limit = p.limit as usize;
    if q.sort == Sort::Id {
        let mut rows = Vec::with_capacity(limit);
        let mut total = 0usize;
        let mut more = false;
        scan_visit(source, q, ids, c, |row| {
            if total >= offset {
                if rows.len() < limit {
                    rows.push(row);
                } else {
                    more = true;
                }
            }
            total += 1;
            Ok(p.exact_total || !more)
        })?;
        if offset > total {
            return Err(Error::Invalid("cursor offset".into()));
        }
        return Ok(Page {
            next: more.then(|| cursor(source, &digest, (offset + rows.len()) as u64)),
            rows,
            exact_total: p.exact_total.then_some(total as u64),
        });
    }
    // Existing stable sorting semantics. Non-ID pages still materialize
    // matching rows; explicitly bounded in the application layer later.
    let mut rows = vec![];
    scan_visit(source, q, ids, c, |row| {
        rows.push(row);
        Ok(true)
    })?;
    sort_rows(&mut rows, q.sort);
    let total = rows.len();
    if offset > total {
        return Err(Error::Invalid("cursor offset".into()));
    }
    let end = offset.saturating_add(limit).min(total);
    Ok(Page {
        rows: rows.into_iter().skip(offset).take(limit).collect(),
        next: (end < total).then(|| cursor(source, &digest, end as u64)),
        exact_total: p.exact_total.then_some(total as u64),
    })
}
pub fn scan_aggregate(
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = GameId>,
    c: &Cancel,
) -> Result<Stats> {
    let mut stats = Stats::new();
    scan_visit(source, q, ids.into_iter().map(Ok), c, |row| {
        for h in row.hits {
            c.check()?;
            accumulate(&mut stats, h.next, &row.header);
        }
        Ok(true)
    })?;
    Ok(stats)
}
pub fn query(
    r: &impl DiskRead,
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = GameId>,
    allowed: Option<&BTreeSet<GameId>>,
    c: &Cancel,
) -> Result<Vec<Row>> {
    query_bits(r, source, q, ids, allowed, DEFAULT_BITS, c)
}
pub fn query_bits(
    r: &impl DiskRead,
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = GameId>,
    allowed: Option<&BTreeSet<GameId>>,
    bits: u8,
    c: &Cancel,
) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    if let Some(p) = &q.position {
        match &p.position {
            Position::Exact(start) => {
                let k = Key::of(&start.board()?);
                visit_exact(r, &k, bits, source, c, allowed, |hits| {
                    let id = hits[0].game;
                    if allowed.is_some_and(|a| !a.contains(&id)) {
                        return Ok(());
                    }
                    let h = source.header(id)?;
                    if filter(&h, &q.filter) {
                        let hits: Vec<_> = scope_hits(hits, which(p)).cloned().collect();
                        if !hits.is_empty() {
                            rows.push(Row { header: h, hits });
                        }
                    }
                    Ok(())
                })?;
            }
            Position::Partial { masks, turn } => {
                if turn.is_some_and(|t| t > 1)
                    || masks
                        .iter()
                        .any(|m| m.color > 1 || m.role > 5 || m.required & m.forbidden != 0)
                {
                    return Err(Error::Invalid("invalid mask".into()));
                }
                for id in ids {
                    c.check()?;
                    if allowed.is_some_and(|a| !a.contains(&id)) {
                        continue;
                    }
                    let h = source.header(id)?;
                    if !filter(&h, &q.filter) {
                        continue;
                    }
                    let mut hits = Vec::new();
                    walk_until(&source.game(id, c)?, p.scope, c, |k, h| {
                        if k.matches(masks, *turn) {
                            hits.push(h);
                            return Ok(p.occurrences == Occurrences::All);
                        }
                        Ok(true)
                    })?;
                    if !hits.is_empty() {
                        rows.push(Row { header: h, hits });
                    }
                }
            }
        }
    } else {
        for id in ids {
            c.check()?;
            if allowed.is_some_and(|a| !a.contains(&id)) {
                continue;
            }
            let h = source.header(id)?;
            if filter(&h, &q.filter) {
                rows.push(Row {
                    header: h,
                    hits: vec![],
                });
            }
        }
    }
    sort_rows(&mut rows, q.sort);
    Ok(rows)
}
/// Diagnostic only: true when the requested exact aggregate can use the
/// complete cached statistics rather than replay or filtered postings.
/// Cheap position-frequency hint from the exact postings directory.
/// Missing full-key headers mean a singleton or absent position, not a
/// proven empty result. Never use this hint to reject candidate membership.
pub fn position_game_count_hint(r: &impl DiskRead, start: &Start) -> Result<Option<u64>> {
    key_game_count_hint(r, &Key::of(&start.board()?))
}
fn key_game_count_hint(r: &impl DiskRead, k: &Key) -> Result<Option<u64>> {
    let Some(v) = r.get(&hkey(k), MAX_BLOCK + 8)? else {
        return Ok(None);
    };
    let n = u64_at(&v, 0)?;
    if n == 0 || n > RARE && v.len() != 8 {
        return Err(err("mutable frequency header"));
    }
    Ok(Some(n))
}
/// Exact-directory count only; a missing directory does not prove absence.
pub fn shared_position_game_count_hint(
    r: &impl DiskRead,
    target: &chessdb::query::ExactPosition,
) -> Result<Option<u64>> {
    key_game_count_hint(r, &Key::from_shared_position(target))
}
/// A missing directory is not proof of absence: singleton positions
/// can be routed by fingerprints. Only choose this path for an actual
/// full-key directory of sufficiently selective postings.
pub fn visit_shared_mainline_first(
    r: &impl DiskRead,
    source: &impl Source,
    target: &chessdb::query::ExactPosition,
    records: u64,
    c: &Cancel,
    visit: impl FnMut(&Hit) -> Result<()>,
) -> Result<bool> {
    visit_shared_mainline_first_allowed(r, source, target, records, c, None, visit)
}
// Rank-only filtered opening scans need one mainline hit per game, not
// owned variation paths for every posting. Decode and validate the entire
// block before visiting any hit, retaining the directory group count.
fn filtered_first_block(
    bytes: &[u8],
    bucket: u64,
    allowed: &BTreeSet<GameId>,
    c: &Cancel,
    out: &mut Vec<Hit>,
) -> Result<u64> {
    out.clear();
    let first = bucket
        .checked_mul(SPAN)
        .ok_or_else(|| err("mutable block range"))?;
    let mut candidates = allowed.range(GameId(first)..).peekable();
    let mut at = 0;
    let mut id = 0u64;
    let mut previous = None;
    let mut groups = 0;
    let mut selected = false;
    let mut best = None;
    while at < bytes.len() {
        c.check()?;
        id = id
            .checked_add(get(bytes, &mut at)?)
            .ok_or_else(|| err("id overflow"))?;
        let ply = u32::try_from(get(bytes, &mut at)?).map_err(|_| err("ply overflow"))?;
        let len = get(bytes, &mut at)?;
        if len > 256 || len % 2 != 0 {
            return Err(err("path length"));
        }
        for _ in 0..len {
            u32::try_from(get(bytes, &mut at)?).map_err(|_| err("path overflow"))?;
        }
        let m = get(bytes, &mut at)?;
        let next = if m == 0 {
            None
        } else {
            Some(u16::try_from(m - 1).map_err(|_| err("move overflow"))?)
        };
        if id / SPAN != bucket {
            return Err(err("mutable block range"));
        }
        let game = GameId(id);
        if previous != Some(game) {
            if let Some(hit) = best.take() {
                out.push(hit);
            }
            groups += 1;
            previous = Some(game);
            while candidates.peek().is_some_and(|v| **v < game) {
                candidates.next();
            }
            selected = candidates.peek().is_some_and(|v| **v == game);
        }
        if selected && len == 0 && best.as_ref().is_none_or(|h: &Hit| ply < h.ply) {
            best = Some(Hit {
                game,
                variation: Vec::new(),
                ply,
                next,
            });
        }
    }
    if let Some(hit) = best {
        out.push(hit);
    }
    if groups == 0 {
        return Err(err("mutable block range"));
    }
    Ok(groups)
}
pub fn visit_shared_mainline_first_allowed(
    r: &impl DiskRead,
    source: &impl Source,
    target: &chessdb::query::ExactPosition,
    records: u64,
    c: &Cancel,
    allowed: Option<&BTreeSet<GameId>>,
    mut visit: impl FnMut(&Hit) -> Result<()>,
) -> Result<bool> {
    let k = Key::from_shared_position(target);
    let Some(n) = key_game_count_hint(r, &k)? else {
        return Ok(false);
    };
    // Broad positions still favor a sequential header scan. The cutoff
    // remains provisional until same-snapshot corpus qualification.
    if n.saturating_mul(4) > records.saturating_mul(3) {
        return Ok(false);
    }
    // Keep the rare and highly selective random-block seek paths unchanged.
    // For a bounded but relatively broad candidate set, merge with each
    // ordered block in one pass, without allocating rejected occurrences.
    if let Some(ids) = allowed {
        if n > RARE && ids.len() as u64 > n / 8 {
            let prefix = bprefix(&k);
            let mut seen = 0u64;
            let mut hits = Vec::new();
            r.scan(&prefix, &end(&prefix), &mut |key, bytes| {
                c.check()?;
                if key.len() != 49 {
                    return Err(err("mutable block key"));
                }
                let bucket = u64::from_be_bytes(key[41..].try_into().unwrap());
                seen += filtered_first_block(bytes, bucket, ids, c, &mut hits)?;
                for hit in &hits {
                    c.check()?;
                    visit(hit)?;
                }
                Ok(true)
            })?;
            if seen != n {
                return Err(err("mutable posting count"));
            }
            return Ok(true);
        }
    }
    visit_exact(r, &k, DEFAULT_BITS, source, c, allowed, |hits| {
        if let Some(h) = hits
            .iter()
            .filter(|h| h.variation.is_empty())
            .min_by_key(|h| h.ply)
        {
            visit(h)?;
        }
        Ok(())
    })?;
    Ok(true)
}
pub fn has_cached_aggregate(r: &impl DiskRead, q: &Query) -> Result<bool> {
    if q.filter != Filter::All {
        return Ok(false);
    }
    match q.position.as_ref().map(|p| &p.position) {
        Some(Position::Exact(start)) => Ok(r
            .get(&akey(&Key::of(&start.board()?)), MAX_BLOCK)?
            .is_some()),
        _ => Ok(false),
    }
}
pub fn aggregate(
    r: &impl DiskRead,
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = GameId>,
    allowed: Option<&BTreeSet<GameId>>,
    c: &Cancel,
) -> Result<Stats> {
    aggregate_bits(r, source, q, ids, allowed, DEFAULT_BITS, c)
}
pub fn aggregate_bits(
    r: &impl DiskRead,
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = GameId>,
    allowed: Option<&BTreeSet<GameId>>,
    bits: u8,
    c: &Cancel,
) -> Result<Stats> {
    if let Some(p) = &q.position {
        if let Position::Exact(start) = &p.position {
            let k = Key::of(&start.board()?);
            if q.filter == Filter::All {
                if let Some(b) = r.get(&akey(&k), MAX_BLOCK)? {
                    return sidecar::read_stats(&b, which(p), c);
                }
            }
            let mut stats = Stats::new();
            visit_exact(r, &k, bits, source, c, allowed, |hits| {
                let id = hits[0].game;
                if allowed.is_some_and(|a| !a.contains(&id)) {
                    return Ok(());
                }
                let h = source.header(id)?;
                if filter(&h, &q.filter) {
                    for hit in scope_hits(hits, which(p)) {
                        accumulate(&mut stats, hit.next, &h);
                    }
                }
                Ok(())
            })?;
            return Ok(stats);
        }
    }
    let mut stats = Stats::new();
    for row in query_bits(r, source, q, ids, allowed, bits, c)? {
        for h in row.hits {
            accumulate(&mut stats, h.next, &row.header);
        }
    }
    Ok(stats)
}

/// Canonical native adapter: full exact key, collision-checked singleton,
/// ID-ordered occurrence groups, including variations and original ply labels.
/// A false visitor return stops at the first complete group.
#[doc(hidden)]
pub fn visit_shared_exact_groups(
    r: &impl DiskRead,
    source: &impl Source,
    target: &chessdb::query::ExactPosition,
    c: &Cancel,
    after: Option<GameId>,
    visit: impl FnMut(&[Hit]) -> Result<bool>,
) -> Result<()> {
    visit_exact_from(
        r,
        &Key::from_shared_position(target),
        DEFAULT_BITS,
        source,
        c,
        after,
        None,
        visit,
    )
}

/// Count distinct mainline records from the maintained first-hit aggregate.
/// None denotes a rare/singleton position, requiring the ordinary visitor.
#[doc(hidden)]
pub fn shared_cached_mainline_count(
    r: &impl DiskRead,
    target: &chessdb::query::ExactPosition,
    c: &Cancel,
) -> Result<Option<u64>> {
    let Some(bytes) = r.get(&akey(&Key::from_shared_position(target)), MAX_BLOCK)? else {
        return Ok(None);
    };
    let stats = sidecar::read_stats(&bytes, 0, c)?;
    Ok(Some(stats.values().try_fold(0u64, |n, s| {
        n.checked_add(s.count).ok_or_else(|| err("count overflow"))
    })?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Mem {
        records: BTreeMap<Vec<u8>, Vec<u8>>,
        games: BTreeMap<GameId, Game>,
    }
    impl DiskRead for Mem {
        fn get(&self, k: &[u8], max: usize) -> Result<Option<Vec<u8>>> {
            self.records
                .get(k)
                .map(|v| {
                    if v.len() > max {
                        Err(err("limit"))
                    } else {
                        Ok(v.clone())
                    }
                })
                .transpose()
        }
        fn scan(&self, lo: &[u8], hi: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
            for (k, v) in self.records.range(lo.to_vec()..hi.to_vec()) {
                if !visit(k, v)? {
                    break;
                }
            }
            Ok(())
        }
        fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
            for (k, v) in &self.records {
                if !visit(k, v)? {
                    break;
                }
            }
            Ok(())
        }
    }
    impl Write for Mem {
        fn put(&mut self, k: &[u8], v: &[u8]) -> Result<()> {
            self.records.insert(k.to_vec(), v.to_vec());
            Ok(())
        }
        fn remove(&mut self, k: &[u8]) -> Result<()> {
            self.records
                .remove(k)
                .ok_or_else(|| err("missing deletion"))?;
            Ok(())
        }
        fn header(&self, id: GameId) -> Result<Header> {
            Ok(self.games.get(&id).ok_or(Error::NotFound)?.header.clone())
        }
        fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
            c.check()?;
            self.games.get(&id).cloned().ok_or(Error::NotFound)
        }
    }
    impl Source for Mem {
        fn id(&self) -> Snapshot {
            Snapshot {
                source: [1; 16],
                generation: 1,
            }
        }
        fn header(&self, id: GameId) -> Result<Header> {
            Write::header(self, id)
        }
        fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
            Write::game(self, id, c)
        }
    }
    #[test]
    fn ordered_scan_stops_after_one_lookahead_and_preserves_cursor() {
        use std::cell::Cell;
        struct Measured<'a> {
            source: &'a Mem,
            reads: Cell<usize>,
        }
        impl Source for Measured<'_> {
            fn id(&self) -> Snapshot {
                self.source.id()
            }
            fn header(&self, id: GameId) -> Result<Header> {
                self.reads.set(self.reads.get() + 1);
                Source::header(self.source, id)
            }
            fn game(&self, _: GameId, _: &Cancel) -> Result<Game> {
                panic!("metadata-only page must not replay games")
            }
        }
        let mut m = Mem::default();
        for i in 1..=1000 {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId(i);
            m.games.insert(g.header.id, g);
        }
        let source = Measured {
            source: &m,
            reads: Cell::new(0),
        };
        let q = Query {
            filter: Filter::All,
            position: None,
            sort: Sort::Id,
        };
        let c = Cancel::default();
        let mut p = PageRequest {
            limit: 20,
            after: None,
            exact_total: false,
        };
        let ids = || m.games.keys().copied();
        let first = scan_page(&source, &q, &p, ids(), &c).unwrap();
        assert_eq!(source.reads.get(), 21);
        assert_eq!(first.exact_total, None);
        assert_eq!(first.rows.len(), 20);
        let baseline = scan_page(&m, &q, &p, ids(), &c).unwrap();
        assert_eq!(first, baseline);
        p.after = first.next;
        source.reads.set(0);
        let second = scan_page(&source, &q, &p, ids(), &c).unwrap();
        assert_eq!(source.reads.get(), 41);
        assert_eq!(second.rows[0].header.id, GameId(21));
        p.exact_total = true;
        source.reads.set(0);
        let counted = scan_page(&source, &q, &p, ids(), &c).unwrap();
        assert_eq!(source.reads.get(), 1000);
        assert_eq!(counted.rows, second.rows);
        assert_eq!(counted.next, second.next);
        assert_eq!(counted.exact_total, Some(1000));
        let allowed = [GameId(3), GameId(50), GameId(999)]
            .into_iter()
            .collect::<BTreeSet<_>>();
        let p = PageRequest {
            limit: 2,
            after: None,
            exact_total: false,
        };
        source.reads.set(0);
        let selected =
            scan_page(&source, &q, &p, ids().filter(|id| allowed.contains(id)), &c).unwrap();
        assert_eq!(source.reads.get(), 3);
        assert_eq!(
            selected
                .rows
                .iter()
                .map(|r| r.header.id)
                .collect::<Vec<_>>(),
            vec![GameId(3), GameId(50)]
        );
        assert!(selected.next.is_some());
    }
    #[test]
    fn ordered_page_consumes_only_needed_ids_and_propagates_cursor_errors() {
        use std::cell::Cell;
        let mut m = Mem::default();
        for i in 1..=30 {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId(i);
            m.games.insert(g.header.id, g);
        }
        let q = Query {
            filter: Filter::All,
            position: None,
            sort: Sort::Id,
        };
        let c = Cancel::default();
        let request = PageRequest {
            limit: 20,
            after: None,
            exact_total: false,
        };
        let calls = Cell::new(0);
        let ids = || {
            (1..=30).map(|i| {
                calls.set(calls.get() + 1);
                if i == 22 {
                    Err(Error::Io("test cursor error".into()))
                } else {
                    Ok(GameId(i))
                }
            })
        };
        let first = scan_page_fallible(&m, &q, &request, ids(), &c).unwrap();
        assert_eq!(calls.get(), 21);
        assert_eq!(first.rows.len(), 20);
        assert!(first.next.is_some());
        let counted = PageRequest {
            exact_total: true,
            ..request.clone()
        };
        calls.set(0);
        assert!(matches!(
            scan_page_fallible(&m, &q, &counted, ids(), &c),
            Err(Error::Io(_))
        ));
        assert_eq!(calls.get(), 22);
        let next = PageRequest {
            after: first.next,
            ..request
        };
        calls.set(0);
        assert!(matches!(
            scan_page_fallible(&m, &q, &next, ids(), &c),
            Err(Error::Io(_))
        ));
        assert_eq!(calls.get(), 22);
    }
    fn replace(m: &mut Mem, bits: u8, id: GameId, new: Option<Game>, c: &Cancel) {
        let old = m.games.remove(&id);
        if let Some(g) = &new {
            m.games.insert(id, g.clone());
        }
        apply_bits(m, old.as_ref(), new.as_ref(), bits, c).unwrap();
    }
    #[test]
    fn filtered_first_block_matches_full_decoder() {
        let c = Cancel::default();
        for bucket in [0, 1, 99] {
            let mut hits = Vec::new();
            for i in 0..SPAN {
                let game = GameId(bucket * SPAN + i);
                if i % 5 == 0 {
                    continue;
                }
                hits.push(Hit {
                    game,
                    variation: vec![0, 1],
                    ply: 0,
                    next: Some(1),
                });
                if i % 3 != 0 {
                    hits.push(Hit {
                        game,
                        variation: vec![],
                        ply: 8,
                        next: None,
                    });
                    hits.push(Hit {
                        game,
                        variation: vec![],
                        ply: 2,
                        next: Some(65535),
                    });
                    hits.push(Hit {
                        game,
                        variation: vec![],
                        ply: 2,
                        next: Some(3),
                    });
                }
            }
            let bytes = pack(&hits);
            for stride in [1, 2, 7, 29, 129] {
                let allowed: BTreeSet<GameId> = (0..SPAN)
                    .step_by(stride)
                    .map(|i| GameId(bucket * SPAN + i))
                    .collect();
                let mut actual = Vec::new();
                let mut expected = Vec::new();
                let mut groups = 0;
                let mut at = 0;
                while at < hits.len() {
                    let id = hits[at].game;
                    let end = at + hits[at..].partition_point(|h| h.game == id);
                    groups += 1;
                    if allowed.contains(&id) {
                        if let Some(hit) = hits[at..end]
                            .iter()
                            .filter(|h| h.variation.is_empty())
                            .min_by_key(|h| h.ply)
                        {
                            expected.push(hit.clone());
                        }
                    }
                    at = end;
                }
                assert_eq!(
                    filtered_first_block(&bytes, bucket, &allowed, &c, &mut actual).unwrap(),
                    groups
                );
                assert_eq!(actual, expected);
                assert!(
                    filtered_first_block(&bytes, bucket + 1, &allowed, &c, &mut actual).is_err()
                );
                for cut in [1, 2, bytes.len() - 1] {
                    if unpack(&bytes[..cut], &c).is_err() {
                        assert!(filtered_first_block(
                            &bytes[..cut],
                            bucket,
                            &allowed,
                            &c,
                            &mut actual
                        )
                        .is_err());
                    }
                }
            }
        }
    }
    #[test]
    fn deliberately_colliding_singletons_survive_mutation() {
        let c = Cancel::default();
        let mut starts = vec![Start::Standard];
        for mv in Start::Standard.board().unwrap().legal_moves() {
            let mut board = Start::Standard.board().unwrap();
            board.play(mv).unwrap();
            starts.push(Start::Board96(board.to_board96().unwrap().to_vec()));
        }
        let mut base = plybyte_conformance::sample_game();
        base.line.moves.clear();
        base.header.mainline_plies = 0;
        for bits in [0, 32, 48, 64, 128] {
            let mut m = Mem::default();
            for (i, start) in starts.iter().take(12).enumerate() {
                let mut g = base.clone();
                g.header.id = GameId(i as u64 + 1);
                g.start = start.clone();
                replace(&mut m, bits, g.header.id, Some(g), &c);
            }
            if bits == 0 {
                assert_eq!(m.records.len(), 1);
            }
            let check = |m: &Mem| {
                let gs = m.games.values().cloned().collect::<Vec<_>>();
                for start in &starts {
                    let q = Query {
                        filter: Filter::All,
                        position: Some(PositionQuery {
                            position: Position::Exact(start.clone()),
                            scope: Scope::AllVariations,
                            occurrences: Occurrences::All,
                        }),
                        sort: Sort::Id,
                    };
                    let expected = plybyte_conformance::query(&gs, &q, &c).unwrap();
                    assert_eq!(
                        query_bits(m, m, &q, vec![], None, bits, &c).unwrap(),
                        expected
                    );
                    assert_eq!(
                        aggregate_bits(m, m, &q, vec![], None, bits, &c).unwrap(),
                        plybyte_conformance::aggregate(&expected)
                    );
                    let mut actual = Vec::new();
                    let mut after = None;
                    loop {
                        let page = page_bits(
                            m,
                            m,
                            &q,
                            &PageRequest {
                                limit: 1,
                                after,
                                exact_total: true,
                            },
                            vec![],
                            None,
                            bits,
                            &c,
                        )
                        .unwrap();
                        assert_eq!(page.exact_total, Some(expected.len() as u64));
                        actual.extend(page.rows);
                        after = page.next;
                        if after.is_none() {
                            break;
                        }
                    }
                    assert_eq!(actual, expected);
                }
            };
            check(&m);
            // Same hit identity, different exact board, same forced fingerprint.
            let mut g = m.games[&GameId(1)].clone();
            g.start = starts[19].clone();
            replace(&mut m, bits, GameId(1), Some(g), &c);
            check(&m);
            for id in 13..=21 {
                let mut g = base.clone();
                g.header.id = GameId(id);
                g.start = starts[19].clone();
                replace(&mut m, bits, g.header.id, Some(g), &c);
            }
            check(&m);
            for id in 13..=21 {
                replace(&mut m, bits, GameId(id), None, &c);
            }
            check(&m);
            for id in 1..=12 {
                replace(&mut m, bits, GameId(id), None, &c);
            }
            assert!(m.records.is_empty());
        }
    }
}
