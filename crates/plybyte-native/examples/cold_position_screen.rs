//! B04: independent bit-sliced Bloom candidate screen on a native snapshot.
//! Exact canonical keys, all branches, checked replay. Not a production format.
//! Candidate hashes are never treated as position identity.
use chessdb::query::ExactPosition;
use gigachess::{Board, Move};
use heed::{types::Bytes, CompactionOption, EnvFlags, EnvOpenOptions};
use plybyte_core::{Cancel, Game, GameId, Line, Start};
use plybyte_native::{NativeDatabase, NativeOptions};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
type Key = [u8; 104];
const LANES: usize = 64;
fn key(b: &Board) -> Key {
    ExactPosition::from_board(b).key()
}
fn walk(mut b: Board, line: &Line, visit: &mut impl FnMut(Key) -> bool) -> bool {
    for node in &line.moves {
        if !visit(key(&b)) {
            return false;
        }
        for alt in &node.alternatives {
            if !walk(b, alt, visit) {
                return false;
            }
        }
        b.play(Move::from_word(node.word))
            .expect("valid stored move");
    }
    visit(key(&b))
}
fn keys(g: &Game) -> BTreeSet<Key> {
    let mut set = BTreeSet::new();
    walk(g.start.board().unwrap(), &g.line, &mut |k| {
        set.insert(k);
        true
    });
    set
}
fn contains(g: &Game, target: &Key) -> bool {
    !walk(g.start.board().unwrap(), &g.line, &mut |k| &k != target)
}
fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn hash(key: &Key) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in key {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    mix(h)
}
fn probes(h: u64, m: usize, k: usize) -> impl Iterator<Item = usize> {
    (0..k).map(move |i| {
        (mix(h.wrapping_add((i as u64).wrapping_mul(0x9e3779b97f4a7c15))) % m as u64) as usize
    })
}
fn nh(bits: usize) -> usize {
    match bits {
        8 => 6,
        10 => 7,
        12 => 8,
        _ => panic!("unsupported bits"),
    }
}
fn class(n: usize) -> usize {
    n.max(1).div_ceil(16) * 16
}
struct Block {
    ids: Vec<GameId>,
    slices: Vec<u64>,
}
impl Block {
    fn new(bits: usize, capacity: usize) -> Self {
        Self {
            ids: Vec::new(),
            slices: vec![0; bits * capacity],
        }
    }
    fn push(&mut self, id: GameId, hashes: &[u64], bits: usize) {
        assert!(self.ids.len() < LANES);
        assert!(self.ids.last().is_none_or(|last| *last < id));
        let mask = 1u64 << self.ids.len();
        self.ids.push(id);
        for &h in hashes {
            for p in probes(h, self.slices.len(), nh(bits)) {
                self.slices[p] |= mask;
            }
        }
    }
    fn encode(&self) -> Vec<u8> {
        let n = self.ids.len();
        assert!((1..=LANES).contains(&n));
        let width = n.div_ceil(8);
        let mut bytes = Vec::with_capacity(5 + 8 * n + width * self.slices.len());
        bytes.extend((self.slices.len() as u32).to_le_bytes());
        bytes.push(n as u8);
        for id in &self.ids {
            bytes.extend(id.0.to_le_bytes());
        }
        for &s in &self.slices {
            bytes.extend(&s.to_le_bytes()[..width]);
        }
        bytes
    }
}
struct View<'a> {
    n: usize,
    m: usize,
    width: usize,
    ids: &'a [u8],
    slices: &'a [u8],
}
impl<'a> View<'a> {
    fn decode(v: &'a [u8]) -> Option<Self> {
        let m = u32::from_le_bytes(v.get(..4)?.try_into().ok()?) as usize;
        let n = *v.get(4)? as usize;
        if !(1..=LANES).contains(&n) || m == 0 {
            return None;
        }
        let width = n.div_ceil(8);
        let end = 5 + n * 8;
        let ids = v.get(5..end)?;
        let slices = v.get(end..)?;
        if slices.len() != m.checked_mul(width)? {
            return None;
        }
        Some(Self {
            n,
            m,
            width,
            ids,
            slices,
        })
    }
    fn mask(&self, h: u64, bits: usize) -> u64 {
        let mut mask = u64::MAX >> (64 - self.n);
        for p in probes(h, self.m, nh(bits)) {
            let mut b = [0u8; 8];
            b[..self.width].copy_from_slice(&self.slices[p * self.width..(p + 1) * self.width]);
            mask &= u64::from_le_bytes(b);
            if mask == 0 {
                break;
            }
        }
        mask
    }
    fn collect(&self, h: u64, bits: usize, out: &mut Vec<GameId>) {
        let mut mask = self.mask(h, bits);
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            out.push(GameId(u64::from_le_bytes(
                self.ids[i * 8..(i + 1) * 8].try_into().unwrap(),
            )));
        }
    }
}
struct Arm {
    bits: usize,
    pending: BTreeMap<usize, Block>,
    blocks: Vec<Vec<u8>>,
    distinct: u64,
    capacity: u64,
}
impl Arm {
    fn new(bits: usize) -> Self {
        Self {
            bits,
            pending: BTreeMap::new(),
            blocks: Vec::new(),
            distinct: 0,
            capacity: 0,
        }
    }
    fn add(&mut self, id: GameId, hashes: &[u64]) {
        let capacity = class(hashes.len());
        self.distinct += hashes.len() as u64;
        self.capacity += capacity as u64;
        let b = self
            .pending
            .entry(capacity)
            .or_insert_with(|| Block::new(self.bits, capacity));
        b.push(id, hashes, self.bits);
        if b.ids.len() == LANES {
            self.blocks.push(b.encode());
            self.pending.remove(&capacity);
        }
    }
    fn finish(&mut self) {
        for (_, block) in std::mem::take(&mut self.pending) {
            self.blocks.push(block.encode());
        }
    }
}
fn env(path: &Path, read_only: bool) -> heed::Env {
    let flags = EnvFlags::NO_SUB_DIR
        | if read_only {
            EnvFlags::READ_ONLY
        } else {
            EnvFlags::empty()
        };
    unsafe {
        EnvOpenOptions::new()
            .map_size(16usize << 30)
            .max_dbs(2)
            .flags(flags)
            .open(path)
    }
    .unwrap()
}
fn targets(g: &Game, result: &mut BTreeMap<Key, String>) {
    let mut b = g.start.board().unwrap();
    let n = g.line.moves.len();
    for i in 0..=n {
        if [0, 8, n / 2, n].contains(&i) {
            result
                .entry(key(&b))
                .or_insert_with(|| format!("game{}-ply{}", g.header.id.0, i));
        }
        if i < n {
            b.play(Move::from_word(g.line.moves[i].word)).unwrap();
        }
    }
}
// Bounded discovery is only a performance heuristic. Complete memberships
// for selected exact keys are built from every game in a second pass.
// Unselected keys always take the unchanged conservative cold path.
fn sample_openings(g: &Game, frequencies: &mut BTreeMap<Key, u64>) {
    let mut b = g.start.board().unwrap();
    let mut unique = BTreeSet::new();
    unique.insert(key(&b));
    for node in g.line.moves.iter().take(16) {
        b.play(Move::from_word(node.word)).unwrap();
        unique.insert(key(&b));
    }
    for k in unique {
        *frequencies.entry(k).or_default() += 1;
    }
}
fn encode_members(ids: &[GameId]) -> Vec<u8> {
    let mut v = (ids.len() as u64).to_le_bytes().to_vec();
    let mut previous = 0;
    for id in ids {
        assert!(id.0 > previous);
        let mut d = id.0 - previous;
        while d >= 128 {
            v.push((d as u8 & 127) | 128);
            d >>= 7;
        }
        v.push(d as u8);
        previous = id.0;
    }
    v
}
fn decode_members(v: &[u8]) -> Vec<GameId> {
    let count = u64::from_le_bytes(v[..8].try_into().unwrap());
    let mut out = Vec::new();
    let mut at = 8;
    let mut prev = 0u64;
    while at < v.len() {
        let mut d = 0u64;
        for shift in (0..64).step_by(7) {
            let b = v[at];
            at += 1;
            assert!(shift != 63 || b <= 1);
            d |= u64::from(b & 127) << shift;
            if b < 128 {
                break;
            }
        }
        assert!(d > 0);
        prev = prev.checked_add(d).unwrap();
        out.push(GameId(prev));
    }
    assert_eq!(out.len() as u64, count);
    out
}
fn screen(
    db: &NativeDatabase,
    source_id: plybyte_core::Snapshot,
    arm: Arm,
    targets: &BTreeMap<Key, String>,
    oracle: &BTreeMap<Key, Vec<GameId>>,
    dir: &Path,
    c: &Cancel,
    hot: Option<&BTreeMap<Key, Vec<GameId>>>,
) -> Value {
    let bits = arm.bits;
    let prefix = if hot.is_some() { "hybrid" } else { "bloom" };
    let path = dir.join(format!("{prefix}-{bits}.pb"));
    assert!(!path.exists());
    let e = env(&path, false);
    let mut w = e.write_txn().unwrap();
    let t = e
        .create_database::<Bytes, Bytes>(&mut w, Some("blocks"))
        .unwrap();
    let start = Instant::now();
    let payload: usize = arm.blocks.iter().map(Vec::len).sum();
    for (i, v) in arm.blocks.iter().enumerate() {
        t.put(&mut w, &(i as u64).to_be_bytes(), v).unwrap();
    }
    let hot_payload = if let Some(hot) = hot {
        let ht = e
            .create_database::<Bytes, Bytes>(&mut w, Some("hot"))
            .unwrap();
        let mut payload = 0;
        for (k, ids) in hot {
            let v = encode_members(ids);
            payload += k.len() + v.len();
            ht.put(&mut w, k, &v).unwrap();
        }
        payload
    } else {
        0
    };
    w.commit().unwrap();
    let commit_ns = start.elapsed().as_nanos() as u64;
    let allocated = fs::metadata(&path).unwrap().len();
    let copy = dir.join(format!("{prefix}-{bits}.compact.pb"));
    assert!(!copy.exists());
    e.copy_to_path(&copy, CompactionOption::Enabled).unwrap();
    drop(e);
    let compacted = fs::metadata(&copy).unwrap().len();
    let e = env(&copy, true);
    let tx = e.read_txn().unwrap();
    let table = e
        .open_database::<Bytes, Bytes>(&tx, Some("blocks"))
        .unwrap()
        .unwrap();
    let mut blocks = Vec::new();
    for (i, row) in table.iter(&tx).unwrap().enumerate() {
        let (k, v) = row.unwrap();
        assert_eq!(k, &(i as u64).to_be_bytes());
        assert_eq!(v, &arm.blocks[i]);
        blocks.push(View::decode(v).expect("valid block"));
    }
    assert_eq!(blocks.len(), arm.blocks.len());
    let hot_table = hot.map(|expected| {
        let ht = e
            .open_database::<Bytes, Bytes>(&tx, Some("hot"))
            .unwrap()
            .unwrap();
        assert_eq!(ht.len(&tx).unwrap(), expected.len() as u64);
        for (k, ids) in expected {
            assert_eq!(decode_members(ht.get(&tx, k).unwrap().unwrap()), *ids);
        }
        ht
    });
    let mut reports = Vec::new();
    for (target, label) in targets {
        let h = hash(target);
        let mut expected = oracle[target].clone();
        expected.sort_unstable();
        // Route exact canonical keys through the bounded hot dictionary.
        // Missing dictionary keys always fall back to the full cold filter.
        let direct = hot_table
            .and_then(|t| t.get(&tx, target).unwrap())
            .is_some();
        if direct {
            let mut samples = Vec::new();
            let mut counts = Vec::new();
            for i in 0..31 {
                let start = Instant::now();
                let v = hot_table.unwrap().get(&tx, target).unwrap().unwrap();
                let got = decode_members(v);
                let elapsed = start.elapsed().as_nanos() as u64;
                assert_eq!(got, expected);
                let start = Instant::now();
                let v = hot_table.unwrap().get(&tx, target).unwrap().unwrap();
                let count = std::hint::black_box(u64::from_le_bytes(v[..8].try_into().unwrap()));
                let count_ns = start.elapsed().as_nanos() as u64;
                assert_eq!(count, expected.len() as u64);
                if i > 0 {
                    samples.push(elapsed);
                    counts.push(count_ns);
                }
            }
            // Replay all members as a direct-positive control; completeness
            // was established by the independent full-record oracle below.
            db.read(c, |s| {
                assert_eq!(s.id(), source_id);
                for id in &expected {
                    assert!(contains(&s.game(*id)?, target));
                }
                Ok(())
            })
            .unwrap();
            reports.push(json!({"label":label,"route":"hot-exact","expected_members":expected.len(),
                "candidate_members":expected.len(),"false_positives":0,"membership_samples_ns":samples,"count_samples_ns":counts}));
            continue;
        }
        let mut samples = Vec::new();
        let mut candidates = Vec::new();
        for run in 0..31 {
            let start = Instant::now();
            let mut ids = Vec::new();
            for b in &blocks {
                b.collect(h, bits, &mut ids);
            }
            ids.sort_unstable();
            let ns = start.elapsed().as_nanos() as u64;
            if run == 0 {
                candidates = ids;
            } else {
                assert_eq!(ids, candidates);
                samples.push(ns);
            }
        }
        assert!(candidates.windows(2).all(|w| w[0] < w[1]));
        assert!(
            expected
                .iter()
                .all(|id| candidates.binary_search(id).is_ok()),
            "false negative"
        );
        let start = Instant::now();
        let verified = db
            .read(c, |s| {
                assert_eq!(s.id(), source_id);
                let mut got = Vec::new();
                for &id in &candidates {
                    c.check()?;
                    if contains(&s.game(id)?, target) {
                        got.push(id);
                    }
                }
                Ok(got)
            })
            .unwrap();
        let verify_ns = start.elapsed().as_nanos() as u64;
        assert_eq!(verified, expected);
        reports.push(json!({"label":label,"route":"cold-verified","expected_members":expected.len(),"candidate_members":candidates.len(),
            "false_positives":candidates.len()-expected.len(),"candidate_samples_ns":samples,"verification_ns":verify_ns}));
    }
    let set_bits: u64 = blocks
        .iter()
        .flat_map(|b| b.slices.iter())
        .map(|b| u64::from(b.count_ones()))
        .sum();
    let logical_bits: u64 = blocks.iter().map(|b| (b.m * b.n) as u64).sum();
    json!({"bits_per_capacity_position":bits,"hashes":nh(bits),"distinct_per_game_positions":arm.distinct,
        "capacity_positions":arm.capacity,"blocks":blocks.len(),"payload_bytes":payload,"allocated_file_bytes":allocated,
        "compacted_file_bytes":compacted,"commit_ns":commit_ns,"set_bits":set_bits,"logical_bits":logical_bits,
        "hot_exact_keys":hot.map_or(0,|h|h.len()),"hot_key_and_value_payload_bytes":hot_payload,"queries":reports})
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert!(args.len() == 3 || args.len() == 4);
    let hybrid = args.get(3).is_some_and(|a| a == "--hybrid");
    assert!(args.len() == 3 || hybrid);
    let src = PathBuf::from(&args[1]);
    let dir = PathBuf::from(&args[2]);
    fs::create_dir_all(&dir).unwrap();
    let db = NativeDatabase::open_read_only(
        &src,
        NativeOptions {
            max_read_age: std::time::Duration::from_secs(900),
            ..Default::default()
        },
    )
    .unwrap();
    let c = Cancel::default();
    let source_id = db.snapshot_id().unwrap();
    let mut wanted = BTreeMap::new();
    let mut frequencies = BTreeMap::new();
    let count = db
        .read(&c, |s| {
            assert_eq!(s.id(), source_id);
            let n = s.count()?;
            let mut ordinal = 0;
            s.visit(|r| {
                if [0, n / 4, n / 2, 3 * n / 4].contains(&ordinal) {
                    targets(&r.game, &mut wanted);
                }
                if hybrid && ordinal % n.div_ceil(512).max(1) == 0 {
                    sample_openings(&r.game, &mut frequencies);
                }
                ordinal += 1;
                Ok(())
            })?;
            assert_eq!(ordinal, n);
            Ok(n)
        })
        .unwrap();
    let kings = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();
    wanted.insert(key(&kings), "kings-only-probe".into());
    let mut ranked: Vec<_> = frequencies.into_iter().collect();
    ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.truncate(512);
    for rank in [0, 1, 15, 63, 127, 511] {
        if let Some((k, _)) = ranked.get(rank) {
            wanted
                .entry(*k)
                .or_insert_with(|| format!("hot-rank-{rank}"));
        }
    }
    let mut hot: BTreeMap<Key, Vec<GameId>> =
        ranked.iter().map(|(k, _)| (*k, Vec::new())).collect();
    let mut oracle: BTreeMap<Key, Vec<GameId>> = wanted.keys().map(|k| (*k, Vec::new())).collect();
    let mut arms = if hybrid {
        vec![Arm::new(12)]
    } else {
        vec![Arm::new(8), Arm::new(10), Arm::new(12)]
    };
    let start = Instant::now();
    db.read(&c, |s| {
        assert_eq!(s.id(), source_id);
        let mut seen = 0;
        s.visit(|r| {
            let set = keys(&r.game);
            let id = r.game.header.id;
            for k in &set {
                if let Some(members) = hot.get_mut(k) {
                    members.push(id);
                }
                if let Some(members) = oracle.get_mut(k) {
                    members.push(id);
                }
            }
            let hashes: Vec<_> = set.iter().map(hash).collect();
            for arm in &mut arms {
                arm.add(id, &hashes);
            }
            seen += 1;
            Ok(())
        })?;
        assert_eq!(seen, count);
        Ok(())
    })
    .unwrap();
    for arm in &mut arms {
        arm.finish();
    }
    if hybrid {
        // Separate replay pass: establish complete membership for every hot
        // key, not merely the selected timed queries. No hash identity.
        let mut verified: BTreeMap<Key, Vec<GameId>> =
            hot.keys().map(|k| (*k, Vec::new())).collect();
        db.read(&c, |s| {
            assert_eq!(s.id(), source_id);
            s.visit(|r| {
                let mut hits = BTreeSet::new();
                walk(r.game.start.board()?, &r.game.line, &mut |k| {
                    if verified.contains_key(&k) {
                        hits.insert(k);
                    }
                    true
                });
                for k in hits {
                    verified.get_mut(&k).unwrap().push(r.game.header.id);
                }
                Ok(())
            })?;
            Ok(())
        })
        .unwrap();
        assert_eq!(verified, hot);
    }
    let shared_build_ns = start.elapsed().as_nanos() as u64;
    let results: Vec<_> = arms
        .into_iter()
        .map(|arm| {
            screen(
                &db,
                source_id,
                arm,
                &wanted,
                &oracle,
                &dir,
                &c,
                hybrid.then_some(&hot),
            )
        })
        .collect();
    println!(
        "{}",
        json!({"games":count,"source_file_bytes":fs::metadata(src).unwrap().len(),"shared_three_arm_build_ns":shared_build_ns,"hybrid":hybrid,"hot_discovery_limit_games":512,"hot_discovery_max_plies":16,
        "scope":"all stored branches, exact game membership only; same canonical key oracle and checked replay, offline separate index, no transactional production admission",
        "results":results})
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hot_membership_codec() {
        let ids = vec![
            GameId(1),
            GameId(2),
            GameId(128),
            GameId(1 << 40),
            GameId(u64::MAX),
        ];
        assert_eq!(decode_members(&encode_members(&ids)), ids);
        assert!(decode_members(&encode_members(&[])).is_empty());
    }
    #[test]
    fn sparse_lanes_and_collisions() {
        for bits in [8, 10, 12] {
            let mut block = Block::new(bits, 16);
            for i in 0..64 {
                block.push(GameId(i * 17 + 1), &[1, i + 2], bits);
            }
            let bytes = block.encode();
            let v = View::decode(&bytes).unwrap();
            let mut out = Vec::new();
            v.collect(1, bits, &mut out);
            assert_eq!(out, (0..64).map(|i| GameId(i * 17 + 1)).collect::<Vec<_>>());
            for i in 0..64 {
                assert_ne!(v.mask(i + 2, bits) & (1 << i), 0);
            }
            assert!(View::decode(&bytes[..bytes.len() - 1]).is_none());
            let mut partial = Block::new(bits, 16);
            partial.push(GameId(999), &[1], bits);
            let b = partial.encode();
            let v = View::decode(&b).unwrap();
            assert_eq!(v.mask(1, bits), 1);
        }
    }
}
