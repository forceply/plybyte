//! B05: experimental conservative reachability projections, never equality.
use chessdb::query::ExactPosition;
use gigachess::{Board, Move};
use heed::{types::Bytes, CompactionOption, Env, EnvFlags, EnvOpenOptions};
use plybyte_core::{Cancel, Game, GameId, Line, Start};
use plybyte_index::advanced::FragmentSummary;
use plybyte_native::{NativeDatabase, NativeOptions};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
type Key = [u8; 104];
const SIZES: [usize; 4] = [16, 24, 32, 56];
const BLOCK: usize = 256;
fn exact(b: &Board) -> Key {
    ExactPosition::from_board(b).key()
}
fn walk(mut b: Board, line: &Line, depth: usize, visit: &mut impl FnMut(&Board, usize)) {
    for node in &line.moves {
        visit(&b, depth);
        for alt in &node.alternatives {
            walk(b, alt, depth + 1, visit);
        }
        b.play(Move::from_word(node.word)).unwrap();
    }
    visit(&b, depth);
}
#[derive(Clone, Copy)]
struct Features {
    pieces: [u64; 12],
    counts: [u8; 12],
    home: [u8; 2],
    total: [u8; 2],
    rights: u8,
    turn_variant: u8,
    ep: u8,
}
impl Features {
    fn new(k: &Key) -> Self {
        let pieces: [u64; 12] =
            std::array::from_fn(|i| u64::from_le_bytes(k[i * 8..i * 8 + 8].try_into().unwrap()));
        let counts = pieces.map(|b| b.count_ones() as u8);
        Self {
            pieces,
            counts,
            home: [(pieces[0] >> 8) as u8, (pieces[6] >> 48) as u8],
            total: [counts[..6].iter().sum(), counts[6..].iter().sum()],
            rights: k[98],
            turn_variant: 1 << (k[96] + 2 * k[97]),
            ep: if k[99] == 64 { 1 } else { 2 },
        }
    }
    fn joint(pair: [u8; 2]) -> u64 {
        let mut x = u64::from(pair[0]) | (u64::from(pair[1]) << 8);
        x = (x ^ (x >> 7)).wrapping_mul(0x9e3779b97f4a7c15);
        (1u64 << (x >> 58)) | (1u64 << ((x >> 24) & 63))
    }
}
struct Summary {
    min: [u8; 12],
    max: [u8; 12],
    home_any: [u8; 2],
    home_all: [u8; 2],
    total_min: [u8; 2],
    total_max: [u8; 2],
    rights_any: u8,
    rights_all: u8,
    turn_variant: u8,
    ep: u8,
    home_joint: u64,
    pawn_any: [u64; 2],
    phase_joint: u64,
}
impl Summary {
    fn new() -> Self {
        Self {
            min: [64; 12],
            max: [0; 12],
            home_any: [0; 2],
            home_all: [255; 2],
            total_min: [64; 2],
            total_max: [0; 2],
            rights_any: 0,
            rights_all: 15,
            turn_variant: 0,
            ep: 0,
            home_joint: 0,
            pawn_any: [0; 2],
            phase_joint: 0,
        }
    }
    fn observe(&mut self, f: &Features) {
        for i in 0..12 {
            self.min[i] = self.min[i].min(f.counts[i]);
            self.max[i] = self.max[i].max(f.counts[i]);
        }
        for i in 0..2 {
            self.home_any[i] |= f.home[i];
            self.home_all[i] &= f.home[i];
            self.total_min[i] = self.total_min[i].min(f.total[i]);
            self.total_max[i] = self.total_max[i].max(f.total[i]);
            self.pawn_any[i] |= f.pieces[i * 6];
        }
        self.rights_any |= f.rights;
        self.rights_all &= f.rights;
        self.turn_variant |= f.turn_variant;
        self.ep |= f.ep;
        self.home_joint |= Features::joint(f.home);
        self.phase_joint |= Features::joint(f.total);
    }
    fn encode(&self) -> [u8; 56] {
        let mut out = [0; 56];
        // Saturation at 15 is a conservative interval, not a claim that
        // exotic/custom starts cannot have more than 15 pieces of a role.
        for i in 0..12 {
            out[i] = self.min[i].min(15) | (self.max[i].min(15) << 4);
        }
        out[12..14].copy_from_slice(&self.home_any);
        out[14..16].copy_from_slice(&self.home_all);
        out[16..18].copy_from_slice(&self.total_min);
        out[18..20].copy_from_slice(&self.total_max);
        out[20..24].copy_from_slice(&[
            self.rights_any,
            self.rights_all,
            self.turn_variant,
            self.ep,
        ]);
        out[24..32].copy_from_slice(&self.home_joint.to_le_bytes());
        out[32..40].copy_from_slice(&self.pawn_any[0].to_le_bytes());
        out[40..48].copy_from_slice(&self.pawn_any[1].to_le_bytes());
        out[48..56].copy_from_slice(&self.phase_joint.to_le_bytes());
        out
    }
}
fn possible(s: &[u8], f: &Features) -> bool {
    assert!(SIZES.contains(&s.len()));
    for i in 0..12 {
        let n = f.counts[i].min(15);
        if n < s[i] & 15 || n > s[i] >> 4 {
            return false;
        }
    }
    for i in 0..2 {
        if f.home[i] & !s[12 + i] != 0 || s[14 + i] & !f.home[i] != 0 {
            return false;
        }
    }
    if s.len() >= 24 {
        for i in 0..2 {
            if f.total[i] < s[16 + i] || f.total[i] > s[18 + i] {
                return false;
            }
        }
        if f.rights & !s[20] != 0
            || s[21] & !f.rights != 0
            || f.turn_variant & s[22] == 0
            || f.ep & s[23] == 0
        {
            return false;
        }
    }
    if s.len() >= 32 {
        let h = Features::joint(f.home);
        if h & !u64::from_le_bytes(s[24..32].try_into().unwrap()) != 0 {
            return false;
        }
    }
    if s.len() >= 56 {
        for i in 0..2 {
            if f.pieces[i * 6] & !u64::from_le_bytes(s[32 + i * 8..40 + i * 8].try_into().unwrap())
                != 0
            {
                return false;
            }
        }
        if Features::joint(f.total) & !u64::from_le_bytes(s[48..56].try_into().unwrap()) != 0 {
            return false;
        }
    }
    true
}
fn legacy_possible(s: &[u8; 217], f: &Features) -> bool {
    for i in 0..12 {
        let ever = u64::from_le_bytes(s[i * 8..i * 8 + 8].try_into().unwrap());
        let always = u64::from_le_bytes(s[96 + i * 8..104 + i * 8].try_into().unwrap());
        if f.pieces[i] & !ever != 0
            || always & !f.pieces[i] != 0
            || f.counts[i] < s[192 + i]
            || f.counts[i] > s[204 + i]
        {
            return false;
        }
    }
    let turn = if f.turn_variant & 0b0101 != 0 { 1 } else { 2 };
    s[216] & turn != 0
}
fn open(path: &Path, ro: bool) -> Env {
    let flags = EnvFlags::NO_SUB_DIR
        | if ro {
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
fn options() -> NativeOptions {
    NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    }
}
fn select(g: &Game, wanted: &mut BTreeMap<Key, String>) {
    let mut b = g.start.board().unwrap();
    let n = g.line.moves.len();
    for i in 0..=n {
        if [0, 8, n / 2, n].contains(&i) {
            wanted
                .entry(exact(&b))
                .or_insert_with(|| format!("game{}-ply{}", g.header.id.0, i));
        }
        if i < n {
            b.play(Move::from_word(g.line.moves[i].word)).unwrap();
        }
    }
    let mut seen = false;
    walk(g.start.board().unwrap(), &g.line, 0, &mut |board, depth| {
        if depth > 0 && !seen {
            wanted
                .entry(exact(board))
                .or_insert_with(|| format!("game{}-branch", g.header.id.0));
            seen = true;
        }
    });
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 3);
    let src = PathBuf::from(&args[1]);
    let dir = PathBuf::from(&args[2]);
    fs::create_dir_all(&dir).unwrap();
    let db = NativeDatabase::open_read_only(&src, options()).unwrap();
    let c = Cancel::default();
    let sid = db.snapshot_id().unwrap();
    let mut wanted = BTreeMap::new();
    let count = db
        .read(&c, |s| {
            assert_eq!(s.id(), sid);
            let n = s.count()?;
            let mut i = 0;
            s.visit(|r| {
                if [0, n / 4, n / 2, 3 * n / 4].contains(&i) {
                    select(&r.game, &mut wanted);
                }
                i += 1;
                Ok(())
            })?;
            assert_eq!(i, n);
            Ok(n)
        })
        .unwrap();
    let absent = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();
    wanted.insert(exact(&absent), "kings-only-probe".into());
    let targets: Vec<_> = wanted
        .iter()
        .map(|(k, label)| (*k, label.clone(), Features::new(k)))
        .collect();
    let mut truth = vec![Vec::<GameId>::new(); targets.len()];
    let mut legacy_candidates = vec![0u64; targets.len()];
    let mut rows = Vec::new();
    let mut checked = 0u64;
    let mut branches = 0u64;
    let mut legacy_sparse_bytes = 0u64;
    let mut legacy_ns = 0u64;
    let mut project_ns = 0u64;
    db.read(&c, |s| {
        assert_eq!(s.id(), sid);
        s.visit(|r| {
            let g = &r.game;
            let id = g.header.id;
            let t = Instant::now();
            let mut summary = Summary::new();
            let mut keys = BTreeSet::new();
            let mut has_branch = false;
            walk(g.start.board()?, &g.line, 0, &mut |b, d| {
                let k = exact(b);
                summary.observe(&Features::new(&k));
                keys.insert(k);
                checked += 1;
                has_branch |= d > 0;
            });
            branches += u64::from(has_branch);
            let bytes = summary.encode();
            project_ns += t.elapsed().as_nanos() as u64;
            // Exhaustive per-record no-false-negative check, including terminal
            // positions, custom starts, and every observed variation.
            for k in &keys {
                let f = Features::new(k);
                for n in SIZES {
                    assert!(possible(&bytes[..n], &f), "false negative: {}", id.0);
                }
            }
            let t = Instant::now();
            let legacy = FragmentSummary::build(g, &c)?;
            let full = legacy.encode();
            legacy_sparse_bytes += legacy.encode_sparse().len() as u64;
            legacy_ns += t.elapsed().as_nanos() as u64;
            for (i, (k, _, f)) in targets.iter().enumerate() {
                let yes = keys.contains(k);
                if yes {
                    truth[i].push(id);
                }
                let lp = legacy_possible(&full, f);
                assert!(!yes || lp);
                legacy_candidates[i] += u64::from(lp);
            }
            rows.push((id, bytes));
            Ok(())
        })?;
        Ok(())
    })
    .unwrap();
    assert_eq!(rows.len() as u64, count);
    assert!(rows.windows(2).all(|w| w[0].0 < w[1].0));
    let mut arms = Vec::new();
    for n in SIZES {
        let path = dir.join(format!("summary-{n}.pb"));
        assert!(!path.exists());
        let e = open(&path, false);
        let mut w = e.write_txn().unwrap();
        let t = e
            .create_database::<Bytes, Bytes>(&mut w, Some("blocks"))
            .unwrap();
        for (i, chunk) in rows.chunks(BLOCK).enumerate() {
            let mut v = Vec::with_capacity(chunk.len() * (8 + n));
            for (id, b) in chunk {
                v.extend(id.0.to_le_bytes());
                v.extend(&b[..n]);
            }
            t.put(&mut w, &(i as u64).to_be_bytes(), &v).unwrap();
        }
        w.commit().unwrap();
        let allocated = fs::metadata(&path).unwrap().len();
        let copy = dir.join(format!("summary-{n}.compact.pb"));
        e.copy_to_path(&copy, CompactionOption::Enabled).unwrap();
        drop(e);
        let size = fs::metadata(&copy).unwrap().len();
        let e = open(&copy, true);
        let r = e.read_txn().unwrap();
        let t = e
            .open_database::<Bytes, Bytes>(&r, Some("blocks"))
            .unwrap()
            .unwrap();
        let mut blocks = Vec::new();
        let mut at = 0;
        for row in t.iter(&r).unwrap() {
            let (_, v) = row.unwrap();
            assert_eq!(v.len() % (8 + n), 0);
            for entry in v.chunks_exact(8 + n) {
                assert_eq!(&entry[..8], &rows[at].0 .0.to_le_bytes());
                assert_eq!(&entry[8..], &rows[at].1[..n]);
                at += 1;
            }
            blocks.push(v);
        }
        assert_eq!(at, rows.len());
        let mut queries = Vec::new();
        for (i, (_, label, f)) in targets.iter().enumerate() {
            let mut samples = Vec::new();
            let mut candidate = Vec::new();
            for pass in 0..31 {
                let start = Instant::now();
                let mut ids = Vec::new();
                for block in &blocks {
                    for entry in block.chunks_exact(8 + n) {
                        if possible(&entry[8..], f) {
                            ids.push(GameId(u64::from_le_bytes(entry[..8].try_into().unwrap())));
                        }
                    }
                }
                let ns = start.elapsed().as_nanos() as u64;
                if pass == 0 {
                    candidate = ids;
                } else {
                    assert_eq!(ids, candidate);
                    samples.push(ns);
                }
            }
            assert!(truth[i]
                .iter()
                .all(|id| candidate.binary_search(id).is_ok()));
            queries.push(json!({"label":label,"true_members":truth[i].len(),"candidate_members":candidate.len(),"legacy_candidates":legacy_candidates[i],"samples_ns":samples}));
        }
        arms.push(json!({"bytes_per_summary":n,"compacted_file_bytes":size,"allocated_file_bytes":allocated,"queries":queries}));
    }
    println!(
        "{}",
        json!({"games":count,"games_with_variations":branches,"all_observed_positions_checked":checked,"source_file_bytes":fs::metadata(src).unwrap().len(),
        "legacy_sparse_payload_bytes":legacy_sparse_bytes,"legacy_build_ns":legacy_ns,"projection_build_and_distinct_oracle_ns":project_ns,"arms":arms,
        "scope":"all-branch exact-position conservative bounds; no terminal classification, learned prefix or temporal pruning; separate snapshot experiment"})
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_custom_start_and_underpromotion() {
        let b = Start::Fen {
            fen: "7k/P7/8/8/8/8/8/7K w - - 0 1".into(),
            chess960: false,
        }
        .board()
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("plybyte-reach-screen-{}", std::process::id()));
        assert!(!path.exists());
        let db = NativeDatabase::create(
            &path,
            plybyte_native::unified_api::IndexOptions::COMPACT,
            options(),
        )
        .unwrap();
        let pgn=b"[Event \"Promotion\"]\n[SetUp \"1\"]\n[FEN \"7k/P7/8/8/8/8/8/7K w - - 0 1\"]\n[Result \"*\"]\n\n1. a8=N (1. a8=B) *\n";
        let c = Cancel::default();
        db.import_pgn(std::io::Cursor::new(pgn), 16, &c).unwrap();
        db.read(&c, |s| {
            let g = s.game(GameId(1))?;
            let mut summary = Summary::new();
            let mut keys = Vec::new();
            let mut branch = false;
            walk(b, &g.line, 0, &mut |board, d| {
                branch |= d > 0;
                let f = Features::new(&exact(board));
                summary.observe(&f);
                keys.push(f);
            });
            assert!(branch);
            assert!(keys.iter().any(|f| f.counts[1] == 1));
            assert!(keys.iter().any(|f| f.counts[2] == 1));
            for f in keys {
                for n in SIZES {
                    assert!(possible(&summary.encode()[..n], &f));
                }
            }
            Ok(())
        })
        .unwrap();
        db.close();
        fs::remove_file(&path).unwrap();
        let lock = PathBuf::from(format!("{}-lock", path.display()));
        let _ = fs::remove_file(lock);
    }
    #[test]
    fn saturation_is_conservative() {
        let mut f = Features::new(&exact(&Board::startpos()));
        f.counts[4] = 18;
        let mut s = Summary::new();
        s.observe(&f);
        assert!(possible(&s.encode()[..16], &f));
        f.counts[4] = 14;
        assert!(!possible(&s.encode()[..16], &f));
    }
}
