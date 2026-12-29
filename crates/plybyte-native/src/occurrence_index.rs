//! Production Extended compact-span complete-occurrence accelerator.
//!
//! Stored inside the same authoritative LMDB environment (`meta` table under
//! `pbyte-occ-v1-*` keys) and maintained atomically in the same write transaction
//! as logical records and `Snapshot::generation`.
//!
//! Coverage is explicit and exact: every position key present in `pbyte-occ-v1/k/`
//! has complete, sorted, verified `Hit` rows across all games and all variations
//! in `pbyte-occ-v1/o/<40B key><8B group_be>`. Any position not present in
//! `pbyte-occ-v1/k/` (or any seal whose generation does not match `sid.generation`)
//! returns `Ok(false)` / `Ok(None)` so callers automatically use exact fallback.

use super::*;
use chessdb::query as q;
use plybyte_index::{
    disk::{decode_occurrences, encode_occurrences, exact_position_key},
    Index,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

type Key = [u8; 40];

const SEAL_KEY: &[u8] = b"pbyte-occ-v1-state";
const DIR_PREFIX: &[u8] = b"pbyte-occ-v1/k/";
const OCC_PREFIX: &[u8] = b"pbyte-occ-v1/o/";
const VERSION: u8 = 1;
const SEAL_BYTES: usize = 65;

const DOMAIN_DIR: u8 = 71;
const DOMAIN_OCC: u8 = 72;

/// Default Extended occurrence policy constants.
/// Updated strictly from measured 100K/1M matrix evidence.
pub(crate) const DEFAULT_THRESHOLD: u32 = 32;
pub(crate) const DEFAULT_SPAN: u64 = 16_384;
pub(crate) const DEFAULT_MAX_SELECTED: u32 = 131_072;

const MAX_SPAN: u64 = 65_536;
const MAX_GROUP_BUFFER_BYTES: usize = 256 * 1024 * 1024;
const MAX_GAME_OCCURRENCES: usize = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Policy {
    pub(crate) threshold: u32,
    pub(crate) span: u64,
    pub(crate) max_selected: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_THRESHOLD,
            span: DEFAULT_SPAN,
            max_selected: DEFAULT_MAX_SELECTED,
        }
    }
}

impl Policy {
    fn validate(self) -> Result<()> {
        if self.threshold < 2 || self.span == 0 || self.span > MAX_SPAN || self.max_selected == 0 {
            return Err(Error::Invalid("extended occurrence policy bounds".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Seal {
    pub(super) generation: u64,
    pub(super) digest: [u8; 32],
    pub(super) policy: Policy,
    pub(super) selected_count: u64,
}

const DIR_KEY_LEN: usize = DIR_PREFIX.len() + 40;
const OCC_PREFIX_LEN: usize = OCC_PREFIX.len() + 40;
const OCC_KEY_LEN: usize = OCC_PREFIX_LEN + 8;

fn dir_key(k: &Key) -> [u8; DIR_KEY_LEN] {
    let mut out = [0u8; DIR_KEY_LEN];
    out[..DIR_PREFIX.len()].copy_from_slice(DIR_PREFIX);
    out[DIR_PREFIX.len()..].copy_from_slice(k);
    out
}

fn occ_prefix(k: &Key) -> [u8; OCC_PREFIX_LEN] {
    let mut out = [0u8; OCC_PREFIX_LEN];
    out[..OCC_PREFIX.len()].copy_from_slice(OCC_PREFIX);
    out[OCC_PREFIX.len()..].copy_from_slice(k);
    out
}

fn occ_key(k: &Key, group: u64) -> [u8; OCC_KEY_LEN] {
    let mut out = [0u8; OCC_KEY_LEN];
    out[..OCC_PREFIX.len()].copy_from_slice(OCC_PREFIX);
    out[OCC_PREFIX.len()..OCC_PREFIX_LEN].copy_from_slice(k);
    out[OCC_PREFIX_LEN..].copy_from_slice(&group.to_be_bytes());
    out
}

fn parse_occ_key(raw: &[u8]) -> Result<(Key, u64)> {
    if raw.len() != OCC_KEY_LEN || !raw.starts_with(OCC_PREFIX) {
        return Err(bad("extended occurrence row key"));
    }
    let key: Key = raw[OCC_PREFIX.len()..OCC_PREFIX_LEN].try_into().unwrap();
    let group = u64::from_be_bytes(raw[OCC_PREFIX_LEN..OCC_KEY_LEN].try_into().unwrap());
    Ok((key, group))
}

fn parse_dir_key(raw: &[u8]) -> Result<Key> {
    if raw.len() != DIR_KEY_LEN || !raw.starts_with(DIR_PREFIX) {
        return Err(bad("extended occurrence directory key"));
    }
    Ok(raw[DIR_PREFIX.len()..DIR_KEY_LEN].try_into().unwrap())
}

fn decode_seal(v: &[u8]) -> Result<Seal> {
    if v.len() != SEAL_BYTES {
        return Err(bad("extended occurrence seal shape"));
    }
    if v[0] != VERSION {
        return Err(Error::Unsupported("extended occurrence layout version"));
    }
    let generation = u64::from_le_bytes(v[1..9].try_into().unwrap());
    let digest: [u8; 32] = v[9..41].try_into().unwrap();
    let threshold = u32::from_le_bytes(v[41..45].try_into().unwrap());
    let span = u64::from_le_bytes(v[45..53].try_into().unwrap());
    let max_selected = u32::from_le_bytes(v[53..57].try_into().unwrap());
    let selected_count = u64::from_le_bytes(v[57..65].try_into().unwrap());
    let policy = Policy {
        threshold,
        span,
        max_selected,
    };
    if policy.validate().is_err() {
        return Err(bad("extended occurrence seal policy"));
    }
    Ok(Seal {
        generation,
        digest,
        policy,
        selected_count,
    })
}

fn encode_seal(s: &Seal) -> [u8; SEAL_BYTES] {
    let mut v = [0u8; SEAL_BYTES];
    v[0] = VERSION;
    v[1..9].copy_from_slice(&s.generation.to_le_bytes());
    v[9..41].copy_from_slice(&s.digest);
    v[41..45].copy_from_slice(&s.policy.threshold.to_le_bytes());
    v[45..53].copy_from_slice(&s.policy.span.to_le_bytes());
    v[53..57].copy_from_slice(&s.policy.max_selected.to_le_bytes());
    v[57..65].copy_from_slice(&s.selected_count.to_le_bytes());
    v
}

/// Read the active seal only if it exists AND matches `sid.generation`.
/// Stale generations return `Ok(None)` so queries fall back safely.
pub(super) fn seal(tables: Tables, t: &RoTxn, sid: Snapshot) -> Result<Option<Seal>> {
    let Some(v) = tables.meta.get(t, SEAL_KEY).map_err(io)? else {
        return Ok(None);
    };
    let parsed = decode_seal(v)?;
    if parsed.generation != sid.generation {
        return Ok(None);
    }
    Ok(Some(parsed))
}

/// Validate seal format if present (regardless of generation) during open.
pub(super) fn validate_on_open(tables: Tables, t: &RoTxn) -> Result<()> {
    if let Some(v) = tables.meta.get(t, SEAL_KEY).map_err(io)? {
        decode_seal(v)?;
    }
    Ok(())
}

pub(super) fn selected_count(tables: Tables, t: &RoTxn, sid: Snapshot) -> Result<u64> {
    Ok(seal(tables, t, sid)?.map_or(0, |s| s.selected_count))
}

pub(super) fn finish(tables: Tables, t: &mut RwTxn, mut s: Seal, sid: Snapshot) -> Result<()> {
    s.generation = sid.generation;
    tables.meta.put(t, SEAL_KEY, &encode_seal(&s)).map_err(io)
}

pub(super) fn advance(
    tables: Tables,
    t: &mut RwTxn,
    expected: Snapshot,
    sid: Snapshot,
) -> Result<()> {
    if let Some(s) = seal(tables, t, expected)? {
        finish(tables, t, s, sid)?;
    }
    Ok(())
}

/// Atomically remove all `pbyte-occ-v1-*` keys inside the current write transaction.
pub(super) fn clear(tables: Tables, t: &mut RwTxn, c: &Cancel) -> Result<()> {
    tables.meta.delete(t, SEAL_KEY).map_err(io)?;
    for prefix in [DIR_PREFIX, OCC_PREFIX] {
        loop {
            c.check()?;
            let mut batch = Vec::with_capacity(512);
            for row in tables.meta.prefix_iter(t, prefix).map_err(io)?.take(512) {
                let (k, _) = row.map_err(io)?;
                batch.push(k.to_vec());
            }
            if batch.is_empty() {
                break;
            }
            for k in batch {
                tables.meta.delete(t, &k).map_err(io)?;
            }
        }
    }
    Ok(())
}

fn write_occ_row(
    tables: Tables,
    t: &mut RwTxn,
    s: &mut Seal,
    k: &[u8],
    new: Option<&[u8]>,
) -> Result<()> {
    if let Some(old) = tables.meta.get(t, k).map_err(io)? {
        xor_record(&mut s.digest, DOMAIN_OCC, k, old);
    }
    if let Some(v) = new {
        tables.meta.put(t, k, v).map_err(io)?;
        xor_record(&mut s.digest, DOMAIN_OCC, k, v);
    } else {
        tables.meta.delete(t, k).map_err(io)?;
    }
    Ok(())
}

fn anchor_seed_keys() -> Result<BTreeSet<Key>> {
    let mut keys = BTreeSet::new();
    let start = gigachess::Board::startpos();
    keys.insert(Index::compact_key(&Start::Standard)?);
    for uci in ["e2e4", "d2d4", "c2c4", "g1f3"] {
        let mut b = start;
        if let Some(m) = b.legal_moves().into_iter().find(|m| format!("{m}") == uci) {
            b.play(m).map_err(|_| bad("seed anchor move"))?;
            keys.insert(Index::compact_key(&Start::Fen {
                fen: b.to_fen(),
                chess960: false,
            })?);
        }
    }
    Ok(keys)
}

/// Saturating frequency sketch used by the existing selector, optionally
/// filled during the same exact all-variation hybrid observation traversal.
pub(super) struct FrequencySketch(Vec<u8>);
impl FrequencySketch {
    const SLOTS: usize = 1 << 26;
    fn slot(k: &Key) -> usize {
        let a = u64::from_le_bytes(k[0..8].try_into().unwrap());
        let b = u64::from_le_bytes(k[8..16].try_into().unwrap());
        let h = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.rotate_left(29);
        (h as usize) & (Self::SLOTS - 1)
    }
    pub(super) fn for_profile(records: usize, policy: Policy) -> Option<Self> {
        (records > 30_000 && policy.threshold >= 4).then(|| Self(vec![0; Self::SLOTS]))
    }
    pub(super) fn observe(&mut self, k: &Key) {
        let idx = Self::slot(k);
        self.0[idx] = self.0[idx].saturating_add(1);
    }
    fn admits(&self, k: &Key, need: u8) -> bool {
        self.0[Self::slot(k)] >= need
    }
}

/// Select recurring positions with occurrences >= `policy.threshold` (up to `policy.max_selected`)
/// using bounded memory (direct exact map for small corpora; zero-false-negative sketch +
/// exact pass-2 verification for larger corpora).
fn select_positions(
    tables: Tables,
    t: &RoTxn,
    ids: &[GameId],
    policy: Policy,
    precomputed: Option<FrequencySketch>,
    c: &Cancel,
) -> Result<BTreeSet<Key>> {
    if ids.is_empty() {
        return anchor_seed_keys();
    }
    let min_occ = u64::from(policy.threshold);
    let counts: HashMap<Key, u64> = if ids.len() <= 30_000 {
        let mut map = HashMap::<Key, u64>::new();
        for &id in ids {
            c.check()?;
            let g = tables.game(t, id)?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                *map.entry(k).or_insert(0) += 1;
                Ok(())
            })?;
        }
        map.retain(|_, v| *v >= min_occ);
        map
    } else if policy.threshold <= 3 {
        // 3-hash 2-bit Count-Min Sketch: 3 x 32 MiB = 96 MiB bounded RAM, zero false negatives.
        const COUNTERS: usize = 1 << 27;
        const MASK: usize = COUNTERS - 1;
        const BYTES_PER_TABLE: usize = COUNTERS / 4;
        let mut sk = vec![vec![0u8; BYTES_PER_TABLE]; 3];
        let hashes = |k: &Key| -> [usize; 3] {
            let a = u64::from_le_bytes(k[0..8].try_into().unwrap());
            let b = u64::from_le_bytes(k[8..16].try_into().unwrap());
            let d = u64::from_le_bytes(k[16..24].try_into().unwrap());
            let e = u64::from_le_bytes(k[24..32].try_into().unwrap());
            let h0 = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.rotate_left(29) ^ d;
            let h1 = b.wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ d.rotate_left(17) ^ e;
            let h2 = d.wrapping_mul(0x94d0_49bb_1331_11eb) ^ e.rotate_left(41) ^ a;
            [
                (h0 as usize) & MASK,
                (h1 as usize) & MASK,
                (h2 as usize) & MASK,
            ]
        };
        let get2 = |tbl: &[u8], idx: usize| -> u8 { (tbl[idx >> 2] >> ((idx & 3) * 2)) & 3 };
        let inc2 = |tbl: &mut [u8], idx: usize| {
            let shift = (idx & 3) * 2;
            let cur = (tbl[idx >> 2] >> shift) & 3;
            if cur < 3 {
                tbl[idx >> 2] = (tbl[idx >> 2] & !(3 << shift)) | ((cur + 1) << shift);
            }
        };
        for &id in ids {
            c.check()?;
            let g = tables.game(t, id)?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                let hs = hashes(&k);
                for (tbl, idx) in sk.iter_mut().zip(hs) {
                    inc2(tbl, idx);
                }
                Ok(())
            })?;
        }
        let mut map = HashMap::<Key, u64>::new();
        let need = policy.threshold.min(3) as u8;
        for &id in ids {
            c.check()?;
            let g = tables.game(t, id)?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                let hs = hashes(&k);
                if get2(&sk[0], hs[0]) >= need
                    && get2(&sk[1], hs[1]) >= need
                    && get2(&sk[2], hs[2]) >= need
                {
                    *map.entry(k).or_insert(0) += 1;
                }
                Ok(())
            })?;
        }
        map.retain(|_, v| *v >= min_occ);
        map
    } else {
        // 64 MiB saturating byte sketch for thresholds >= 4, zero false negatives.
        // The optional sketch is built from the identical observations in the
        // same immutable logical record set inside this write transaction.
        let sketch = if let Some(sketch) = precomputed {
            sketch
        } else {
            let mut sketch = FrequencySketch::for_profile(ids.len(), policy).unwrap();
            for &id in ids {
                c.check()?;
                let g = tables.game(t, id)?;
                Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                    sketch.observe(&k);
                    Ok(())
                })?;
            }
            sketch
        };
        let need = policy.threshold.min(u32::from(u8::MAX)) as u8;
        let mut map = HashMap::<Key, u64>::new();
        for &id in ids {
            c.check()?;
            let g = tables.game(t, id)?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                if sketch.admits(&k, need) {
                    *map.entry(k).or_insert(0) += 1;
                }
                Ok(())
            })?;
        }
        map.retain(|_, v| *v >= min_occ);
        map
    };

    let mut ranked: Vec<(Key, u64)> = counts.into_iter().collect();
    ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut selected: BTreeSet<Key> = ranked
        .into_iter()
        .take(policy.max_selected as usize)
        .map(|(k, _)| k)
        .collect();
    // Always seed standard opening anchors when the corpus is below threshold
    // so small Extended databases still demonstrate and exercise live coverage.
    if selected.is_empty() {
        selected = anchor_seed_keys()?;
    }
    Ok(selected)
}

/// Build or rebuild the production Extended occurrence layer atomically
/// inside the caller's write transaction.
pub(super) fn configure(
    tables: Tables,
    t: &mut RwTxn,
    sid: Snapshot,
    policy: Policy,
    c: &Cancel,
) -> Result<Seal> {
    configure_with_sketch(tables, t, sid, policy, None, c)
}
pub(super) fn configure_with_sketch(
    tables: Tables,
    t: &mut RwTxn,
    sid: Snapshot,
    policy: Policy,
    sketch: Option<FrequencySketch>,
    c: &Cancel,
) -> Result<Seal> {
    policy.validate()?;
    clear(tables, t, c)?;
    let ids = tables.ids(t)?;
    let selected = select_positions(tables, t, &ids, policy, sketch, c)?;
    let mut s = Seal {
        generation: sid.generation,
        digest: [0; 32],
        policy,
        selected_count: selected.len() as u64,
    };
    for k in &selected {
        c.check()?;
        let dk = dir_key(k);
        tables.meta.put(t, &dk, b"").map_err(io)?;
        xor_record(&mut s.digest, DOMAIN_DIR, &dk, b"");
    }

    let mut group: Option<u64> = None;
    let mut blocks: BTreeMap<Key, Vec<Hit>> = BTreeMap::new();
    let mut charged = 0usize;
    let flush = |t: &mut RwTxn,
                 s: &mut Seal,
                 grp: u64,
                 blocks: &mut BTreeMap<Key, Vec<Hit>>|
     -> Result<()> {
        for (k, mut hs) in std::mem::take(blocks) {
            c.check()?;
            hs.sort_unstable();
            let v = encode_occurrences(&hs)?;
            let rk = occ_key(&k, grp);
            write_occ_row(tables, t, s, &rk, Some(&v))?;
        }
        Ok(())
    };

    for id in ids {
        c.check()?;
        let next_group = id.0 / policy.span;
        if group.is_some_and(|old| old != next_group) {
            flush(t, &mut s, group.unwrap(), &mut blocks)?;
            charged = 0;
        }
        group = Some(next_group);
        let g = tables.game(t, id)?;
        let mut game_hits = 0usize;
        Index::visit_game_positions(&g, Scope::AllVariations, c, |k, h| {
            if selected.contains(&k) {
                game_hits += 1;
                if game_hits > MAX_GAME_OCCURRENCES {
                    return Err(Error::Invalid("extended occurrence game limit".into()));
                }
                charged = charged
                    .checked_add(std::mem::size_of::<Hit>() + h.variation.len() * 4)
                    .ok_or_else(|| Error::Invalid("extended occurrence buffer overflow".into()))?;
                if charged > MAX_GROUP_BUFFER_BYTES {
                    return Err(Error::Invalid(
                        "extended occurrence group memory limit".into(),
                    ));
                }
                blocks.entry(k).or_default().push(h);
            }
            Ok(())
        })?;
    }
    if let Some(grp) = group {
        flush(t, &mut s, grp, &mut blocks)?;
    }
    finish(tables, t, s, sid)?;
    Ok(s)
}

fn collect_covered_hits(
    tables: Tables,
    t: &RoTxn,
    g: &Game,
    c: &Cancel,
) -> Result<BTreeMap<Key, Vec<Hit>>> {
    let mut out: BTreeMap<Key, Vec<Hit>> = BTreeMap::new();
    let mut checked: HashMap<Key, bool> = HashMap::new();
    let mut total = 0usize;
    Index::visit_game_positions(g, Scope::AllVariations, c, |k, h| {
        let covered = match checked.get(&k) {
            Some(&v) => v,
            None => {
                let present = tables.meta.get(t, &dir_key(&k)).map_err(io)?.is_some();
                checked.insert(k, present);
                present
            }
        };
        if covered {
            total += 1;
            if total > MAX_GAME_OCCURRENCES {
                return Err(Error::Invalid("extended occurrence game limit".into()));
            }
            out.entry(k).or_default().push(h);
        }
        Ok(())
    })?;
    for hs in out.values_mut() {
        hs.sort_unstable();
    }
    Ok(out)
}

/// Incrementally update covered occurrence rows for one logical record mutation
/// inside the same LMDB write transaction.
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
    let id = old
        .or(new)
        .ok_or_else(|| bad("empty occurrence edit"))?
        .header
        .id;
    let old_map = old
        .map(|g| collect_covered_hits(tables, t, g, c))
        .transpose()?
        .unwrap_or_default();
    let new_map = new
        .map(|g| collect_covered_hits(tables, t, g, c))
        .transpose()?
        .unwrap_or_default();
    let keys: BTreeSet<Key> = old_map.keys().chain(new_map.keys()).copied().collect();
    let grp = id.0 / s.policy.span;
    for k in keys {
        c.check()?;
        let prior = old_map.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        let next = new_map.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        if prior == next {
            continue;
        }
        let rk = occ_key(&k, grp);
        let mut hits = tables
            .meta
            .get(t, &rk)
            .map_err(io)?
            .map(|v| decode_occurrences(v, c))
            .transpose()?
            .unwrap_or_default();
        let mut existing_for_id = Vec::new();
        hits.retain(|h| {
            if h.game == id {
                existing_for_id.push(h.clone());
                false
            } else {
                true
            }
        });
        if existing_for_id.as_slice() != prior {
            return Err(bad("extended occurrence prior state mismatch"));
        }
        hits.extend_from_slice(next);
        if hits.is_empty() {
            write_occ_row(tables, t, s, &rk, None)?;
        } else {
            hits.sort_unstable();
            let encoded = encode_occurrences(&hits)?;
            write_occ_row(tables, t, s, &rk, Some(&encoded))?;
        }
    }
    Ok(())
}

pub(super) fn covers_key(
    tables: Tables,
    t: &RoTxn,
    sid: Snapshot,
    target: &q::ExactPosition,
) -> Result<bool> {
    if seal(tables, t, sid)?.is_none() {
        return Ok(false);
    }
    let k = exact_position_key(target);
    Ok(tables.meta.get(t, &dir_key(&k)).map_err(io)?.is_some())
}

fn build_witnesses_for_game(
    id: GameId,
    block: &[Hit],
    window: &q::Window,
    labels: &q::MoveLabels,
    first_only: bool,
    c: &impl QueryCancel,
) -> Result<Vec<q::Witness>> {
    let mut ws = Vec::new();
    let mut charged = 0usize;
    for h in block {
        c.check()?;
        if window.scope() == q::VariationScope::Mainline && !h.variation.is_empty() {
            continue;
        }
        let label = labels.at(h.ply, window.numbering());
        if !(u32::from(window.first())..=u32::from(window.last())).contains(&label) {
            continue;
        }
        let w = q::Witness {
            clause: 0,
            game: chessdb::GameId(id.0),
            variation: h.variation.clone(),
            ply: h.ply,
            next: h.next,
            start_ply: h.ply,
        };
        if first_only {
            if ws.first().is_none_or(|old: &q::Witness| {
                (&w.variation, w.ply, w.next) < (&old.variation, old.ply, old.next)
            }) {
                ws.clear();
                ws.push(w);
            }
        } else {
            charged = charged
                .checked_add(std::mem::size_of::<q::Witness>() + w.variation.len() * 4)
                .ok_or_else(|| shared_query_error(q::QueryError::ResourceLimit))?;
            if charged > q::MAX_WITNESS_BYTES {
                return Err(shared_query_error(q::QueryError::ResourceLimit));
            }
            ws.push(w);
        }
    }
    ws.sort_unstable_by(|a, b| {
        (&a.variation, a.ply, a.next, a.clause).cmp(&(&b.variation, b.ply, b.next, b.clause))
    });
    Ok(ws)
}

/// Accelerated per-record witness lookup when the target position is covered by
/// an active, generation-matched `pbyte-occ-v1` seal. Returns `Ok(None)` when the
/// query is not covered (caller falls back to exact canonical replay).
pub(super) fn try_record_witnesses(
    p: &Pinned<'_>,
    id: GameId,
    query: &q::Query,
    c: &impl QueryCancel,
) -> Result<Option<Option<Vec<q::Witness>>>> {
    let Some(s) = seal(p.tables, p.tx, p.sid)? else {
        return Ok(None);
    };
    let q::Expr::Atom(q::RecordAtom::Exists(search)) = query.expression() else {
        return Ok(None);
    };
    let q::Expr::Atom(q::BoardAtom::Exact(target)) = &search.expression else {
        return Ok(None);
    };
    if search.window.length() != 1
        || !matches!(
            query.projection(),
            q::Projection::AllWitnesses | q::Projection::FirstWitnessPerClause
        )
    {
        return Ok(None);
    }
    let k = exact_position_key(target);
    if p.tables.meta.get(p.tx, &dir_key(&k)).map_err(io)?.is_none() {
        return Ok(None);
    }
    let bytes = p
        .tables
        .header
        .get(p.tx, &key(id))
        .map_err(io)?
        .ok_or(Error::NotFound)?;
    if !query.eligibility().accepts(p.tables.record_kind(p.tx, id)?) {
        return Ok(Some(None));
    }
    let (_, plies) = compact_record::header_identity(bytes)?;
    let (start, _) = p.tables.borrowed_moves(p.tx, id, plies)?;
    let board = start.board()?;
    let labels = q::MoveLabels::new(&board);
    let rk = occ_key(&k, id.0 / s.policy.span);
    let Some(raw) = p.tables.meta.get(p.tx, &rk).map_err(io)? else {
        return Ok(Some(None));
    };
    c.check()?;
    let fallback_cancel = Cancel::default();
    let hits = decode_occurrences(raw, c.native().unwrap_or(&fallback_cancel))?;
    let start_idx = hits.partition_point(|h| h.game < id);
    let end_idx = hits[start_idx..].partition_point(|h| h.game == id) + start_idx;
    if start_idx == end_idx {
        return Ok(Some(None));
    }
    let first_only = query.projection() == q::Projection::FirstWitnessPerClause;
    let ws = build_witnesses_for_game(
        id,
        &hits[start_idx..end_idx],
        &search.window,
        &labels,
        first_only,
        c,
    )?;
    Ok(Some((!ws.is_empty()).then_some(ws)))
}

/// Accelerated corpus-wide ordered witness streaming for a covered exact position.
/// Returns `Ok(true)` if served completely, or `Ok(false)` to use exact fallback.
pub(super) fn try_visit_exact_witnesses(
    p: &Pinned<'_>,
    query: &q::Query,
    c: &Cancel,
    mut visit: impl FnMut(GameId, &[q::Witness]) -> Result<()>,
) -> Result<bool> {
    let Some(s) = seal(p.tables, p.tx, p.sid)? else {
        return Ok(false);
    };
    let q::Expr::Atom(q::RecordAtom::Exists(search)) = query.expression() else {
        return Ok(false);
    };
    let q::Expr::Atom(q::BoardAtom::Exact(target)) = &search.expression else {
        return Ok(false);
    };
    if search.window.length() != 1
        || query.sort() != q::Sort::Id
        || !matches!(
            query.projection(),
            q::Projection::AllWitnesses | q::Projection::FirstWitnessPerClause
        )
    {
        return Ok(false);
    }
    let k = exact_position_key(target);
    if p.tables.meta.get(p.tx, &dir_key(&k)).map_err(io)?.is_none() {
        return Ok(false);
    }
    let domain = NativeDomain::get(p.tables, p.tx, p.sid)?;
    let all_standard = domain.standard();
    let all_games = domain.all_games() && query.eligibility().accepts(RecordKind::Game);
    let std_labels = q::MoveLabels::new(&gigachess::Board::startpos());
    let first_only = query.projection() == q::Projection::FirstWitnessPerClause;
    let mut last_id: Option<GameId> = None;

    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, &occ_prefix(&k))
        .map_err(io)?
    {
        c.check()?;
        let (rk, v) = row.map_err(io)?;
        let (row_key, grp) = parse_occ_key(rk)?;
        if row_key != k {
            return Err(bad("extended occurrence prefix mismatch"));
        }
        let hs = decode_occurrences(v, c)?;
        for block in hs.chunk_by(|a, b| a.game == b.game) {
            let id = block[0].game;
            if id.0 / s.policy.span != grp {
                return Err(bad("extended occurrence span group mismatch"));
            }
            if last_id.is_some_and(|prev| prev >= id) {
                return Err(bad("extended occurrence game order"));
            }
            last_id = Some(id);
            if !all_games && !query.eligibility().accepts(p.tables.record_kind(p.tx, id)?) {
                continue;
            }
            let ws = if all_standard {
                build_witnesses_for_game(id, block, &search.window, &std_labels, first_only, c)?
            } else {
                let bytes = p
                    .tables
                    .header
                    .get(p.tx, &key(id))
                    .map_err(io)?
                    .ok_or_else(|| bad("extended occurrence header missing"))?;
                let (_, plies) = compact_record::header_identity(bytes)?;
                let (start, _) = p.tables.borrowed_moves(p.tx, id, plies)?;
                let labels = q::MoveLabels::new(&start.board()?);
                build_witnesses_for_game(id, block, &search.window, &labels, first_only, c)?
            };
            if !ws.is_empty() {
                visit(id, &ws)?;
            }
        }
    }
    c.check()?;
    Ok(true)
}

/// Accelerated exact-position ID page using covered `pbyte-occ-v1` occurrence rows
/// (handles both `Mainline` and `AllVariations`, finite windows, and `Sort::Id`).
pub(super) fn try_exact_page(
    p: &Pinned<'_>,
    query: &q::Query,
    request: &q::PageRequest,
    c: &impl QueryCancel,
) -> Result<Option<chessdb_exec::query::MeasuredPage>> {
    let Some(s) = seal(p.tables, p.tx, p.sid)? else {
        return Ok(None);
    };
    let q::Expr::Atom(q::RecordAtom::Exists(search)) = query.expression() else {
        return Ok(None);
    };
    let q::Expr::Atom(q::BoardAtom::Exact(target)) = &search.expression else {
        return Ok(None);
    };
    if query.sort() != q::Sort::Id
        || query.projection() != q::Projection::Ids
        || search.window.length() != 1
    {
        return Ok(None);
    }
    let k = exact_position_key(target);
    if p.tables.meta.get(p.tx, &dir_key(&k)).map_err(io)?.is_none() {
        return Ok(None);
    }
    let domain = NativeDomain::get(p.tables, p.tx, p.sid)?;
    if !domain.standard() || !domain.all_games() || query.eligibility() != q::Eligibility::Games {
        return Ok(None);
    }
    q::validate_capabilities(query, &NativeQueryCapabilities::page())
        .map_err(shared_query_error)?;
    let prepared = request
        .prepare(p.sid, query, None)
        .map_err(shared_query_error)?;
    let after = prepared.boundary().map(|k| k.id());
    let limit = request.limit();
    let wants_total = request.wants_total();
    let std_labels = q::MoveLabels::new(&gigachess::Board::startpos());
    let first_move = u32::from(search.window.first());
    let last_move = u32::from(search.window.last());
    let mainline_only = search.window.scope() == q::VariationScope::Mainline;
    let full_window = first_move <= 1 && last_move == u32::from(u16::MAX);
    let fallback_cancel = Cancel::default();
    let decode_cancel = c.native().unwrap_or(&fallback_cancel);

    let mut keys = Vec::new();
    let mut total = 0u64;
    let mut last_id: Option<GameId> = None;

    for row in p
        .tables
        .meta
        .prefix_iter(p.tx, &occ_prefix(&k))
        .map_err(io)?
    {
        c.check()?;
        let (rk, v) = row.map_err(io)?;
        let (row_key, grp) = parse_occ_key(rk)?;
        if row_key != k {
            return Err(bad("extended occurrence prefix mismatch"));
        }
        if !wants_total && after.is_some_and(|a| grp < a.0 / s.policy.span) {
            continue;
        }
        if !wants_total && keys.len() > limit {
            break;
        }
        let hs = decode_occurrences(v, decode_cancel)?;
        for block in hs.chunk_by(|a, b| a.game == b.game) {
            c.check()?;
            let id = block[0].game;
            if id.0 / s.policy.span != grp {
                return Err(bad("extended occurrence span group mismatch"));
            }
            if last_id.is_some_and(|prev| prev >= id) {
                return Err(bad("extended occurrence game order"));
            }
            last_id = Some(id);
            let matched = if full_window && !mainline_only {
                true
            } else {
                block.iter().any(|h| {
                    if mainline_only && !h.variation.is_empty() {
                        return false;
                    }
                    let label = std_labels.at(h.ply, search.window.numbering());
                    (first_move..=last_move).contains(&label)
                })
            };
            if !matched {
                continue;
            }
            total = total
                .checked_add(1)
                .ok_or_else(|| bad("extended occurrence total overflow"))?;
            if limit > 0 && after.is_none_or(|a| id > a) && keys.len() <= limit {
                keys.push(q::SortKey::by_id(id));
            }
            if !wants_total && keys.len() > limit {
                break;
            }
        }
    }
    c.check()?;
    let more = keys.len() > limit;
    keys.truncate(limit);
    let exact_total = wants_total.then_some(total);
    let mut diagnostics = chessdb_exec::query::ExecutionDiagnostics::default();
    diagnostics.matches = exact_total.unwrap_or(keys.len() as u64 + u64::from(more));
    diagnostics.resumed_id_scan = after.is_some() && !wants_total;
    let page = prepared
        .finish_ordered(keys.into_iter(), more, exact_total)
        .map_err(shared_query_error)?;
    Ok(Some(chessdb_exec::query::MeasuredPage {
        page,
        diagnostics,
    }))
}

/// Independently reconstruct and verify every `pbyte-occ-v1/k/*` directory entry,
/// every `pbyte-occ-v1/o/*` span row, and the sealed XOR-SHA256 digest.
pub(super) fn verify(p: &Pinned<'_>, c: &Cancel) -> Result<usize> {
    let s = seal(p.tables, p.tx, p.sid)?
        .ok_or_else(|| bad("extended occurrence seal missing or stale"))?;
    let mut covered = BTreeSet::new();
    let mut digest = [0u8; 32];
    for row in p.tables.meta.prefix_iter(p.tx, DIR_PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        if !v.is_empty() {
            return Err(bad("extended occurrence directory value"));
        }
        let key = parse_dir_key(k)?;
        if !covered.insert(key) {
            return Err(bad("extended occurrence duplicate directory key"));
        }
        xor_record(&mut digest, DOMAIN_DIR, k, v);
    }
    if covered.len() as u64 != s.selected_count {
        return Err(bad("extended occurrence directory count mismatch"));
    }

    let mut expected_rows = 0u64;
    let mut game_count = 0usize;
    let mut group: Option<u64> = None;
    let mut blocks: BTreeMap<Key, Vec<Hit>> = BTreeMap::new();
    let check_group = |grp: u64,
                       blocks: &mut BTreeMap<Key, Vec<Hit>>,
                       digest: &mut [u8; 32],
                       expected_rows: &mut u64|
     -> Result<()> {
        for (k, mut hs) in std::mem::take(blocks) {
            c.check()?;
            hs.sort_unstable();
            let expected = encode_occurrences(&hs)?;
            let rk = occ_key(&k, grp);
            let actual = p
                .tables
                .meta
                .get(p.tx, &rk)
                .map_err(io)?
                .ok_or_else(|| bad("extended occurrence missing row"))?;
            if actual != expected.as_slice() {
                return Err(bad("extended occurrence row mismatch"));
            }
            xor_record(digest, DOMAIN_OCC, &rk, actual);
            *expected_rows += 1;
        }
        Ok(())
    };

    for id in p.tables.ids(p.tx)? {
        c.check()?;
        game_count += 1;
        let next_group = id.0 / s.policy.span;
        if group.is_some_and(|old| old != next_group) {
            check_group(group.unwrap(), &mut blocks, &mut digest, &mut expected_rows)?;
        }
        group = Some(next_group);
        let g = p.tables.game(p.tx, id)?;
        Index::visit_game_positions(&g, Scope::AllVariations, c, |k, h| {
            if covered.contains(&k) {
                blocks.entry(k).or_default().push(h);
            }
            Ok(())
        })?;
    }
    if let Some(grp) = group {
        check_group(grp, &mut blocks, &mut digest, &mut expected_rows)?;
    }

    let mut actual_rows = 0u64;
    for row in p.tables.meta.prefix_iter(p.tx, OCC_PREFIX).map_err(io)? {
        c.check()?;
        let (k, _) = row.map_err(io)?;
        let (key, _) = parse_occ_key(k)?;
        if !covered.contains(&key) {
            return Err(bad("extended occurrence orphan row"));
        }
        actual_rows += 1;
    }
    if actual_rows != expected_rows || digest != s.digest {
        return Err(bad("extended occurrence digest or cardinality mismatch"));
    }
    Ok(game_count)
}
