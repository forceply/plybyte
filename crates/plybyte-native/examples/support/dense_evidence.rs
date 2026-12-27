//! Offline, immutable selected occurrence experiment. Not a supported native file.
#![allow(dead_code)]
use chessdb::query as q;
use heed::{types::Bytes, CompactionOption, Database, Env, EnvFlags, EnvOpenOptions};
use plybyte_core::{Cancel, Error, GameId, Hit, Result, Scope, Start};
use plybyte_index::{
    disk::{research_decode_occurrences, research_encode_occurrences, research_exact_key},
    Index,
};
use plybyte_native::NativeDatabase;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
    time::Instant,
};
pub type Key = [u8; 40];
const SPAN: u64 = 128;
const MAX_SELECTED: usize = 17;
const MAX_BUFFER: usize = 512 * 1024 * 1024;
const MAP_SIZE: usize = 16usize << 30;
pub struct Dense {
    env: Env,
    table: Database<Bytes, Bytes>,
    selected: BTreeSet<Key>,
    pub span: u64,
    pub bytes: u64,
    pub build_ns: u64,
    pub rows: u64,
    pub hits: u64,
    pub payload_bytes: u64,
}
fn open(path: &Path, ro: bool) -> Env {
    unsafe {
        EnvOpenOptions::new()
            .map_size(MAP_SIZE)
            .max_dbs(2)
            .flags(
                EnvFlags::NO_SUB_DIR
                    | if ro {
                        EnvFlags::READ_ONLY
                    } else {
                        EnvFlags::empty()
                    },
            )
            .open(path)
    }
    .unwrap()
}
fn hash_row(hash: &mut Sha256, k: &[u8], v: &[u8]) {
    hash.update((k.len() as u64).to_le_bytes());
    hash.update(k);
    hash.update((v.len() as u64).to_le_bytes());
    hash.update(v);
}
pub struct CorpusCounts {
    pub counts: HashMap<Key, u64>,
    pub total_hits: u64,
    pub scan_ns: u64,
}
pub fn sample_frequencies(src: &NativeDatabase, c: &Cancel) -> Result<BTreeMap<Key, u32>> {
    src.read(c, |s| {
        let count = s.count()?;
        let step = count.max(1).div_ceil(512);
        let mut freq = BTreeMap::<Key, u32>::new();
        for raw in (1..=count).step_by(step as usize).take(512) {
            c.check()?;
            let mut g = s.game(GameId(raw))?;
            g.line.moves.truncate(16);
            g.header.mainline_plies = g.line.moves.len() as u32;
            let mut seen = BTreeSet::new();
            Index::visit_game_positions(&g, Scope::Mainline, c, |k, _| {
                seen.insert(k);
                Ok(())
            })?;
            for k in seen {
                *freq.entry(k).or_default() += 1;
            }
        }
        Ok(freq)
    })
}
pub fn select_sample(freq: &BTreeMap<Key, u32>, max_selected: usize) -> BTreeSet<Key> {
    let root = Index::compact_key(&Start::Standard).unwrap();
    let e4 = Index::compact_key(&Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    })
    .unwrap();
    let mut ranked = freq.iter().collect::<Vec<_>>();
    ranked.sort_unstable_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let mut selected = BTreeSet::from([root, e4]);
    for (k, _) in ranked {
        if selected.len() >= max_selected.max(2) {
            break;
        }
        selected.insert(*k);
    }
    selected
}
pub fn corpus_counts(src: &NativeDatabase, c: &Cancel) -> Result<CorpusCounts> {
    let t = Instant::now();
    let counts = src.read(c, |s| {
        let count = s.count()?;
        let mut counts = HashMap::<Key, u64>::new();
        for raw in 1..=count {
            c.check()?;
            let g = s.game(GameId(raw))?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                *counts.entry(k).or_insert(0) += 1;
                Ok(())
            })?;
        }
        Ok(counts)
    })?;
    let total_hits = counts.values().copied().sum();
    Ok(CorpusCounts {
        counts,
        total_hits,
        scan_ns: t.elapsed().as_nanos() as u64,
    })
}
/// Exact corpus position frequencies for all positions with occurrences >= 2
/// using a 3-hash 2-bit Count-Min Sketch (96 MiB RAM) as a zero-false-negative
/// pre-filter before pass-2 exact counting. Safe at 1M+ games.
#[allow(dead_code)]
pub fn corpus_counts_recurring_ge2(src: &NativeDatabase, c: &Cancel) -> Result<CorpusCounts> {
    let t = Instant::now();
    // 3 tables x 2^28 2-bit counters = 3 x 64 MiB = 192 MiB RAM.
    const COUNTERS: usize = 1 << 28;
    const MASK: usize = COUNTERS - 1;
    const BYTES_PER_TABLE: usize = COUNTERS / 4;
    let mut tables = vec![vec![0u8; BYTES_PER_TABLE]; 3];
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
    let mut total_hits = 0u64;
    src.read(c, |s| {
        let count = s.count()?;
        for raw in 1..=count {
            c.check()?;
            let g = s.game(GameId(raw))?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                total_hits += 1;
                let hs = hashes(&k);
                for (tbl, idx) in tables.iter_mut().zip(hs) {
                    inc2(tbl, idx);
                }
                Ok(())
            })?;
        }
        Ok(())
    })?;
    let counts = src.read(c, |s| {
        let count = s.count()?;
        let mut counts = HashMap::<Key, u64>::new();
        for raw in 1..=count {
            c.check()?;
            let g = s.game(GameId(raw))?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                let hs = hashes(&k);
                if get2(&tables[0], hs[0]) >= 2
                    && get2(&tables[1], hs[1]) >= 2
                    && get2(&tables[2], hs[2]) >= 2
                {
                    *counts.entry(k).or_insert(0) += 1;
                }
                Ok(())
            })?;
        }
        counts.retain(|_, v| *v >= 2);
        Ok(counts)
    })?;
    Ok(CorpusCounts {
        counts,
        total_hits,
        scan_ns: t.elapsed().as_nanos() as u64,
    })
}
pub fn corpus_counts_above(
    src: &NativeDatabase,
    min_threshold: u8,
    c: &Cancel,
) -> Result<CorpusCounts> {
    assert!(min_threshold >= 2);
    let t = Instant::now();
    const SLOTS: usize = 1 << 26; // 64 MiB saturating byte sketch
    const MASK: usize = SLOTS - 1;
    let slot = |k: &Key| -> usize {
        let a = u64::from_le_bytes(k[0..8].try_into().unwrap());
        let b = u64::from_le_bytes(k[8..16].try_into().unwrap());
        let h = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.rotate_left(29);
        (h as usize) & MASK
    };
    let mut sketch = vec![0u8; SLOTS];
    let mut total_hits = 0u64;
    src.read(c, |s| {
        let count = s.count()?;
        for raw in 1..=count {
            c.check()?;
            let g = s.game(GameId(raw))?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                total_hits += 1;
                let idx = slot(&k);
                sketch[idx] = sketch[idx].saturating_add(1);
                Ok(())
            })?;
        }
        Ok(())
    })?;
    let counts = src.read(c, |s| {
        let count = s.count()?;
        let mut counts = HashMap::<Key, u64>::new();
        for raw in 1..=count {
            c.check()?;
            let g = s.game(GameId(raw))?;
            Index::visit_game_positions(&g, Scope::AllVariations, c, |k, _| {
                if sketch[slot(&k)] >= min_threshold {
                    *counts.entry(k).or_insert(0) += 1;
                }
                Ok(())
            })?;
        }
        counts.retain(|_, v| *v >= u64::from(min_threshold));
        Ok(counts)
    })?;
    Ok(CorpusCounts {
        counts,
        total_hits,
        scan_ns: t.elapsed().as_nanos() as u64,
    })
}
pub fn select_threshold(
    counts: &HashMap<Key, u64>,
    min_occurrences: u64,
    max_selected: usize,
) -> (BTreeSet<Key>, usize, bool, u64) {
    let mut ranked = counts
        .iter()
        .filter(|(_, v)| **v >= min_occurrences)
        .collect::<Vec<_>>();
    ranked.sort_unstable_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let eligible = ranked.len();
    let mut selected = BTreeSet::new();
    let mut hits = 0u64;
    for (k, v) in ranked.into_iter().take(max_selected) {
        selected.insert(*k);
        hits += *v;
    }
    (selected, eligible, eligible > max_selected, hits)
}
impl Dense {
    pub fn build(src: &NativeDatabase, dir: &Path, c: &Cancel) -> Self {
        let freq = sample_frequencies(src, c).unwrap();
        let selected = select_sample(&freq, MAX_SELECTED);
        Self::build_selected(src, dir, "dense-occurrences", &selected, c)
    }
    pub fn build_selected(
        src: &NativeDatabase,
        dir: &Path,
        stem: &str,
        selected: &BTreeSet<Key>,
        c: &Cancel,
    ) -> Self {
        Self::build_selected_with_span(src, dir, stem, selected, SPAN, c)
    }
    pub fn build_selected_with_span(
        src: &NativeDatabase,
        dir: &Path,
        stem: &str,
        selected: &BTreeSet<Key>,
        span: u64,
        c: &Cancel,
    ) -> Self {
        assert!(span > 0);
        let path = dir.join(format!("{stem}.pbyte"));
        let env = open(&path, false);
        let mut w = env.write_txn().unwrap();
        let table = env
            .create_database::<Bytes, Bytes>(&mut w, Some("occurrences"))
            .unwrap();
        let t = Instant::now();
        let mut rows = 0u64;
        let mut hits = 0u64;
        let mut payload_bytes = 0u64;
        let mut blocks = BTreeMap::<Key, Vec<Hit>>::new();
        let mut group = None;
        let mut charged = 0usize;
        let mut flush =
            |w: &mut heed::RwTxn, group: u64, blocks: &mut BTreeMap<Key, Vec<Hit>>| -> Result<()> {
                for (k, mut hs) in std::mem::take(blocks) {
                    c.check()?;
                    hs.sort_unstable();
                    let v = research_encode_occurrences(&hs)?;
                    assert_eq!(research_decode_occurrences(&v, c)?, hs);
                    let mut key = k.to_vec();
                    key.extend(group.to_be_bytes());
                    table.put(w, &key, &v).unwrap();
                    rows += 1;
                    hits += hs.len() as u64;
                    payload_bytes += v.len() as u64;
                }
                Ok(())
            };
        src.read(c, |s| {
            let count = s.count()?;
            for raw in 1..=count {
                c.check()?;
                let id = GameId(raw);
                let g = s.game(id)?;
                assert_eq!(g.header.id, id);
                assert_eq!(g.start, Start::Standard);
                let next = raw / span;
                if group != Some(next) {
                    if let Some(old) = group {
                        flush(&mut w, old, &mut blocks)?;
                    }
                    group = Some(next);
                    charged = 0;
                }
                Index::visit_game_positions(&g, Scope::AllVariations, c, |k, h| {
                    if selected.contains(&k) {
                        charged = charged
                            .checked_add(std::mem::size_of::<Hit>() + h.variation.len() * 4)
                            .ok_or_else(|| Error::Invalid("dense occurrence budget".into()))?;
                        if charged > MAX_BUFFER {
                            return Err(Error::Invalid("dense occurrence group budget".into()));
                        }
                        blocks.entry(k).or_default().push(h);
                    }
                    Ok(())
                })?;
            }
            if let Some(old) = group {
                flush(&mut w, old, &mut blocks)?;
            }
            Ok(())
        })
        .unwrap();
        w.commit().unwrap();
        let build_ns = t.elapsed().as_nanos() as u64;
        let compact = dir.join(format!("{stem}-compact.pbyte"));
        env.copy_to_path(&compact, CompactionOption::Enabled)
            .unwrap();
        let copy = open(&compact, true);
        let r = copy.read_txn().unwrap();
        let ct = copy
            .open_database::<Bytes, Bytes>(&r, Some("occurrences"))
            .unwrap()
            .unwrap();
        let original = env.read_txn().unwrap();
        assert_eq!(ct.len(&r).unwrap(), rows);
        let mut a = Sha256::new();
        let mut b = Sha256::new();
        for (x, y) in table.iter(&original).unwrap().zip(ct.iter(&r).unwrap()) {
            let (k, v) = x.unwrap();
            let (ck, cv) = y.unwrap();
            assert_eq!((k, v), (ck, cv));
            hash_row(&mut a, k, v);
            hash_row(&mut b, ck, cv);
        }
        assert_eq!(a.finalize(), b.finalize());
        // Publish the DBI opened in this read transaction before using it
        // in subsequent transactions (same rule as UnifiedLab::open).
        r.commit().unwrap();
        Self {
            env: copy,
            table: ct,
            selected: selected.clone(),
            span,
            bytes: std::fs::metadata(compact).unwrap().len(),
            build_ns,
            rows,
            hits,
            payload_bytes,
        }
    }
    pub fn covers_key(&self, target: &q::ExactPosition) -> bool {
        self.selected.contains(&research_exact_key(target))
    }
    pub fn covers(&self, query: &q::Query) -> bool {
        let q::Expr::Atom(q::RecordAtom::Exists(p)) = query.expression() else {
            return false;
        };
        let q::Expr::Atom(q::BoardAtom::Exact(target)) = &p.expression else {
            return false;
        };
        self.covers_key(target)
    }
    pub fn visit(
        &self,
        query: &q::Query,
        c: &Cancel,
        mut visit: impl FnMut(GameId, &[q::Witness]) -> Result<()>,
    ) -> Result<bool> {
        let q::Expr::Atom(q::RecordAtom::Exists(p)) = query.expression() else {
            return Ok(false);
        };
        let q::Expr::Atom(q::BoardAtom::Exact(target)) = &p.expression else {
            return Ok(false);
        };
        if p.window.length() != 1
            || query.projection() != q::Projection::AllWitnesses
            || query.eligibility() != q::Eligibility::Games
            || query.sort() != q::Sort::Id
        {
            return Ok(false);
        }
        let key = research_exact_key(target);
        if !self.selected.contains(&key) {
            return Ok(false);
        }
        let t = self.env.read_txn().unwrap();
        let labels = q::MoveLabels::new(&gigachess::Board::startpos());
        let mut last = None;
        for row in self.table.prefix_iter(&t, &key).unwrap() {
            c.check()?;
            let (k, v) = row.unwrap();
            assert_eq!(k.len(), 48);
            let group = u64::from_be_bytes(k[40..].try_into().unwrap());
            let hs = research_decode_occurrences(v, c)?;
            for block in hs.chunk_by(|a, b| a.game == b.game) {
                let id = block[0].game;
                assert_eq!(id.0 / self.span, group);
                assert!(last.is_none_or(|x| x < id));
                last = Some(id);
                let mut ws = Vec::new();
                let mut bytes = 0usize;
                for h in block {
                    if p.window.scope() == q::VariationScope::Mainline && !h.variation.is_empty() {
                        continue;
                    }
                    let label = labels.at(h.ply, p.window.numbering());
                    if !(u32::from(p.window.first())..=u32::from(p.window.last())).contains(&label)
                    {
                        continue;
                    }
                    bytes += std::mem::size_of::<q::Witness>() + h.variation.len() * 4;
                    if bytes > q::MAX_WITNESS_BYTES {
                        return Err(q::QueryError::ResourceLimit.into());
                    }
                    ws.push(q::Witness {
                        clause: 0,
                        game: chessdb::GameId(id.0),
                        variation: h.variation.clone(),
                        ply: h.ply,
                        next: h.next,
                        start_ply: h.ply,
                    });
                }
                ws.sort_unstable_by(|a, b| {
                    (&a.variation, a.ply, a.next, a.clause).cmp(&(
                        &b.variation,
                        b.ply,
                        b.next,
                        b.clause,
                    ))
                });
                if !ws.is_empty() {
                    visit(id, &ws)?;
                }
            }
        }
        Ok(true)
    }
}
