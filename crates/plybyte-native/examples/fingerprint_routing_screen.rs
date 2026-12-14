//! B04 alternate: inverted short-fingerprint routing, not exact identity.
//! Frozen independent LMDB screen. All input memberships survive collisions.
use chessdb::query::ExactPosition;
use gigachess::{Board, Move};
use heed::{types::Bytes, CompactionOption, Env, EnvFlags, EnvOpenOptions};
use plybyte_core::{Cancel, GameId, Scope, Start};
use plybyte_index::Index;
use plybyte_native::{NativeDatabase, NativeOptions};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
type Key = [u8; 40];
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
fn key_of(b: &Board) -> Key {
    let k = ExactPosition::from_board(b).key();
    let mut out = [0; 40];
    for i in 0..12 {
        let mut bits = u64::from_le_bytes(k[i * 8..i * 8 + 8].try_into().unwrap());
        while bits != 0 {
            let s = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            out[s / 2] |= (i as u8 + 1) << ((s % 2) * 4);
        }
    }
    out[32..].copy_from_slice(&k[96..]);
    out
}
fn pack_id(out: &mut [u8], at: usize, width: usize, id: u64) {
    for i in 0..width {
        if id & (1 << i) != 0 {
            let p = at + i;
            out[p / 8] |= 1 << (p % 8);
        }
    }
}
fn read_id(v: &[u8], at: usize, width: usize) -> u64 {
    let byte = at / 8;
    let shift = at % 8;
    let mut buf = [0u8; 8];
    let n = (width + shift).div_ceil(8);
    buf[..n].copy_from_slice(&v[byte..byte + n]);
    (u64::from_le_bytes(buf) >> shift) & ((1u64 << width) - 1)
}
// Unary delimiter: one zero per suffix, one one per distinct (suffix,id).
// A bounded select-zero identifies the posting interval without decoding
// unrelated IDs. Fixed-width IDs allow random access to that interval.
fn encode(rows: &[(u32, u64)], slots: usize, width: usize) -> Vec<u8> {
    assert!(!rows.is_empty() && rows.windows(2).all(|w| w[0] < w[1]));
    let n = rows.len();
    let index = (slots + n).div_ceil(8);
    let mut out = vec![0; 4 + index + (n * width).div_ceil(8)];
    out[..4].copy_from_slice(&(n as u32).to_le_bytes());
    for (i, &(s, id)) in rows.iter().enumerate() {
        assert!((s as usize) < slots && id < (1u64 << width));
        let bit = s as usize + i;
        out[4 + bit / 8] |= 1 << (bit % 8);
        pack_id(&mut out[4 + index..], i * width, width, id);
    }
    out
}
struct View<'a> {
    n: usize,
    slots: usize,
    width: usize,
    unary: &'a [u8],
    ids: &'a [u8],
}
impl<'a> View<'a> {
    fn new(v: &'a [u8], slots: usize, width: usize) -> Self {
        assert!(v.len() >= 4);
        let n = u32::from_le_bytes(v[..4].try_into().unwrap()) as usize;
        let index = (n + slots).div_ceil(8);
        assert!(n > 0 && v.len() == 4 + index + (n * width).div_ceil(8));
        Self {
            n,
            slots,
            width,
            unary: &v[4..4 + index],
            ids: &v[4 + index..],
        }
    }
    fn zero(&self, mut rank: usize) -> usize {
        for (i, chunk) in self.unary.chunks(8).enumerate() {
            let mut b = [0; 8];
            b[..chunk.len()].copy_from_slice(chunk);
            let mut zeros = !u64::from_le_bytes(b);
            let count = zeros.count_ones() as usize;
            if rank >= count {
                rank -= count;
                continue;
            }
            for _ in 0..rank {
                zeros &= zeros - 1;
            }
            let bit = i * 64 + zeros.trailing_zeros() as usize;
            assert!(bit < self.slots + self.n);
            return bit;
        }
        panic!("missing unary delimiter")
    }
    fn range(&self, s: usize) -> std::ops::Range<usize> {
        assert!(s < self.slots);
        let end = self.zero(s) - s;
        let start = if s == 0 {
            0
        } else {
            self.zero(s - 1) - (s - 1)
        };
        assert!(start <= end && end <= self.n);
        start..end
    }
    fn ids(&self, s: usize) -> Vec<GameId> {
        self.range(s)
            .map(|i| GameId(read_id(self.ids, i * self.width, self.width)))
            .collect()
    }
}
fn env(path: &Path, ro: bool) -> Env {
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
fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    assert_eq!(a.len(), 3);
    let dir = PathBuf::from(&a[2]);
    std::fs::create_dir_all(&dir).unwrap();
    let opts = NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    };
    let db = NativeDatabase::open_read_only(Path::new(&a[1]), opts).unwrap();
    let c = Cancel::default();
    let mut targets = BTreeMap::<String, Key>::new();
    let root = key_of(&Board::startpos());
    targets.insert("root".into(), root);
    let absent = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    };
    targets.insert("absent".into(), Index::compact_key(&absent).unwrap());
    // Bounded real-game samples, distinct nonroot positions.
    db.read(&c, |s| {
        let n = s.count()?;
        let step = n.max(1).div_ceil(8);
        for (i, id) in (1..=n).step_by(step as usize).enumerate() {
            let v = s.mainline(GameId(id))?;
            if v.len() < 8 {
                continue;
            }
            let mut b = v.start().board()?;
            for (j, w) in v.moves().enumerate() {
                b.play(Move::from_word(w)).unwrap();
                if j == 0 || j == v.len() / 2 || j + 1 == v.len() {
                    let k = key_of(&b);
                    if k != root && !targets.values().any(|x| *x == k) {
                        targets.insert(format!("sample-{i}-{j}"), k);
                    }
                }
            }
        }
        Ok(())
    })
    .unwrap();
    let start = Instant::now();
    let mut raw = Vec::<(u64, u64)>::new();
    let mut max_id = 0;
    let mut oracle: BTreeMap<String, Vec<GameId>> =
        targets.keys().map(|k| (k.clone(), Vec::new())).collect();
    let records = db
        .read(&c, |s| {
            s.visit(|r| {
                let id = r.game.header.id;
                max_id = max_id.max(id.0);
                let mut keys = BTreeSet::new();
                Index::visit_game_positions(&r.game, Scope::AllVariations, &c, |k, _| {
                    keys.insert(k);
                    Ok(())
                })?;
                for (name, k) in &targets {
                    if keys.contains(k) {
                        oracle.get_mut(name).unwrap().push(id);
                    }
                }
                for k in keys {
                    if raw.len() >= 25_000_000 {
                        return Err(plybyte_core::Error::Invalid(
                            "routing screen 25M position memory bound".into(),
                        ));
                    }
                    raw.push((hash(&k), id.0));
                }
                Ok(())
            })?;
            s.count()
        })
        .unwrap();
    let extraction_ns = start.elapsed().as_nanos() as u64;
    let width = (64 - max_id.leading_zeros()) as usize;
    assert!((1..=48).contains(&width));
    let base = if records <= 30000 { 20 } else { 22 };
    let mut reports = Vec::new();
    for bits in base..=base + 2 {
        let prefix = if records <= 30000 { 10 } else { 12 };
        let suffix = bits - prefix;
        let slots = 1usize << suffix;
        let start = Instant::now();
        let mut pairs: Vec<_> = raw
            .iter()
            .map(|&(h, id)| ((h >> (64 - bits)) as u32, id))
            .collect();
        pairs.sort_unstable();
        pairs.dedup();
        let path = dir.join(format!("routing-{bits}.mdb"));
        let e = env(&path, false);
        let mut t = e.write_txn().unwrap();
        let table = e.create_database::<Bytes, Bytes>(&mut t, None).unwrap();
        let mut buckets = 0;
        let mut payload = 0usize;
        let mut largest = 0usize;
        for block in pairs.chunk_by(|a, b| a.0 >> suffix == b.0 >> suffix) {
            let p = block[0].0 >> suffix;
            let rows: Vec<_> = block
                .iter()
                .map(|&(fp, id)| (fp & ((1 << suffix) - 1), id))
                .collect();
            let bytes = encode(&rows, slots, width);
            payload += bytes.len();
            largest = largest.max(bytes.len());
            buckets += 1;
            table.put(&mut t, &p.to_be_bytes(), &bytes).unwrap();
        }
        t.commit().unwrap();
        let compact = dir.join(format!("routing-{bits}-compact.mdb"));
        e.copy_to_path(&compact, CompactionOption::Enabled).unwrap();
        drop(e);
        let build_ns = start.elapsed().as_nanos() as u64;
        let bytes = std::fs::metadata(&compact).unwrap().len();
        let e = env(&compact, true);
        let t = e.read_txn().unwrap();
        let table = e.open_database::<Bytes, Bytes>(&t, None).unwrap().unwrap();
        // Full byte-semantic verification: every suffix's exact hashed
        // membership list is decoded and compared to the source pairs.
        let mut at = 0;
        for row in table.iter(&t).unwrap() {
            let (k, v) = row.unwrap();
            let p = u32::from_be_bytes(k.try_into().unwrap());
            let view = View::new(v, slots, width);
            let mut i = 0;
            for s in 0..slots {
                for id in view.ids(s) {
                    assert_eq!(pairs[at], ((p << suffix) | s as u32, id.0));
                    at += 1;
                    i += 1;
                }
            }
            assert_eq!(i, view.n);
        }
        assert_eq!(at, pairs.len());
        let mut queries = Vec::new();
        for (name, target) in &targets {
            let fp = (hash(target) >> (64 - bits)) as u32;
            let p = fp >> suffix;
            let s = (fp & ((1 << suffix) - 1)) as usize;
            let lookup = || {
                table
                    .get(&t, &p.to_be_bytes())
                    .unwrap()
                    .map_or_else(Vec::new, |v| View::new(v, slots, width).ids(s))
            };
            let ids = lookup();
            assert!(oracle[name].iter().all(|id| ids.binary_search(id).is_ok()));
            let mut timing = Vec::new();
            for _ in 0..30 {
                let now = Instant::now();
                let got = lookup();
                timing.push(now.elapsed().as_nanos() as u64);
                assert_eq!(got, ids);
            }
            let verify_start = Instant::now();
            let exact = db
                .read(&c, |r| {
                    let mut out = Vec::new();
                    for &id in &ids {
                        let game = r.game(id)?;
                        let mut yes = false;
                        Index::visit_game_positions(&game, Scope::AllVariations, &c, |k, _| {
                            yes |= &k == target;
                            Ok(())
                        })?;
                        if yes {
                            out.push(id);
                        }
                    }
                    Ok(out)
                })
                .unwrap();
            let verify_ns = verify_start.elapsed().as_nanos() as u64;
            assert_eq!(exact, oracle[name]);
            queries.push(json!({"case":name,"candidates":ids.len(),"exact":exact.len(),"lookup_ns":timing,"verify_ns":verify_ns}));
        }
        reports.push(json!({"fingerprint_bits":bits,"prefix_bits":prefix,"id_bits":width,"pairs":pairs.len(),"buckets":buckets,"payload_bytes":payload,"largest_row":largest,"compacted_bytes":bytes,"build_ns":build_ns,"verified_pairs":at,"queries":queries}));
    }
    println!(
        "{}",
        json!({"records":records,"distinct_per_game_positions":raw.len(),"extraction_ns":extraction_ns,"arms":reports,"scope":"immutable conservative fingerprint routing; no transactional integration; exact verification mandatory"})
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unary_route() {
        let rows = vec![
            (0, 1),
            (0, 19),
            (1, 1),
            (63, 12345),
            (63, 65535),
            (65, 2),
            (1023, 65534),
        ];
        for width in [16, 17, 27] {
            let v = encode(&rows, 1024, width);
            let view = View::new(&v, 1024, width);
            for s in 0..1024 {
                assert_eq!(
                    view.ids(s),
                    rows.iter()
                        .filter(|r| r.0 == s as u32)
                        .map(|r| GameId(r.1))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}
