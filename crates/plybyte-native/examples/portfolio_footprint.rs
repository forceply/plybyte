//! Offline physical attribution of mixed meta-table packing; never rewrite source.
use heed::{types::Bytes, Env, EnvFlags, EnvOpenOptions};
use plybyte_core::{Cancel, Start};
use plybyte_native::{NativeDatabase, NativeOptions};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};
fn env(path: &Path, ro: bool) -> Env {
    unsafe {
        EnvOpenOptions::new()
            .map_size(16usize << 30)
            .max_dbs(12)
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
fn kind(k: &[u8]) -> String {
    for (p, n) in [
        (b"research-hybrid-v7/f/".as_slice(), "cold-route"),
        (b"research-hybrid-v7/d/".as_slice(), "cold-delta"),
        (b"research-hybrid-v7/c/".as_slice(), "cold-bloom"),
        (b"research-hybrid-v7/h/".as_slice(), "hot"),
        (b"research-hybrid-v7/r/".as_slice(), "first-row"),
        (b"research-metadata-v1/".as_slice(), "metadata"),
    ] {
        if k.starts_with(p) {
            return if n == "metadata" {
                format!("{n}-{}", k[p.len()])
            } else {
                n.to_owned()
            };
        }
    }
    "other".into()
}
fn audit(path: &Path, repack: &Path) -> Value {
    let src = env(path, true);
    let t = src.read_txn().unwrap();
    let mut tables = BTreeMap::new();
    let mut groups = BTreeMap::<String, [u64; 5]>::new();
    for name in [
        "meta",
        "headers",
        "moves",
        "annotations",
        "variation-moves",
        "entity-names",
        "position-index",
        "secondary",
        "fragment-summary",
        "record-facts",
    ] {
        let table = src
            .open_database::<Bytes, Bytes>(&t, Some(name))
            .unwrap()
            .unwrap();
        let s = table.stat(&t).unwrap();
        tables.insert(name,json!({"entries":s.entries,"branch":s.branch_pages,"leaf":s.leaf_pages,"overflow":s.overflow_pages,"page_size":s.page_size}));
        if name == "meta" {
            for row in table.iter(&t).unwrap() {
                let (k, v) = row.unwrap();
                let m = groups.entry(kind(k)).or_default();
                m[0] += 1;
                m[1] += k.len() as u64;
                m[2] += v.len() as u64;
                m[3] += u64::from(v.len() > 2048);
                m[4] = m[4].max(v.len() as u64);
            }
        }
    }
    // Same raw key/value stream in ascending order in a fresh named table.
    // This is attribution, not a supported database or a migration proposal.
    let meta = src
        .open_database::<Bytes, Bytes>(&t, Some("meta"))
        .unwrap()
        .unwrap();
    let dst = env(repack, false);
    let mut w = dst.write_txn().unwrap();
    let out = dst
        .create_database::<Bytes, Bytes>(&mut w, Some("meta"))
        .unwrap();
    for row in meta.iter(&t).unwrap() {
        let (k, v) = row.unwrap();
        out.put(&mut w, k, v).unwrap();
    }
    w.commit().unwrap();
    let r = dst.read_txn().unwrap();
    let a = meta.iter(&t).unwrap();
    let b = out.iter(&r).unwrap();
    assert_eq!(meta.len(&t).unwrap(), out.len(&r).unwrap());
    for (a, b) in a.zip(b) {
        assert_eq!(a.unwrap(), b.unwrap());
    }
    let s = out.stat(&r).unwrap();
    json!({"file_bytes":std::fs::metadata(path).unwrap().len(),"tables":tables,"meta_groups":groups,
        "meta_group_fields":["rows","key_bytes","value_bytes","values_over_2048","max_value_bytes"],
        "sorted_repack":{"branch":s.branch_pages,"leaf":s.leaf_pages,"overflow":s.overflow_pages,"page_size":s.page_size,"raw_parity":true}})
}
// Identical full 22-bit fingerprints, varying only bucket suffix bits.
// The 25K screen is deliberately bounded; do not use this in production.
const ROUTE: &[u8] = b"research-hybrid-v7/f/";
type Pair = (u32, u64);
fn decode_route(v: &[u8], bits: usize) -> Vec<Pair> {
    assert!(v.len() >= 5);
    let n = u32::from_le_bytes(v[..4].try_into().unwrap()) as usize;
    let width = v[4] as usize;
    let slots = 1usize << bits;
    assert!(n > 0 && n <= 1_048_576 && (1..=64).contains(&width));
    let u = (slots + n).div_ceil(8);
    assert_eq!(v.len(), 5 + u + (n * width).div_ceil(8));
    let unary = &v[5..5 + u];
    let ids = &v[5 + u..];
    let (mut suffix, mut out) = (0u32, Vec::with_capacity(n));
    for bit in 0..slots + n {
        if unary[bit / 8] & (1 << (bit % 8)) == 0 {
            suffix += 1;
            continue;
        }
        assert!((suffix as usize) < slots && out.len() < n);
        let p = out.len() * width;
        let at = p / 8;
        let shift = p % 8;
        let len = (width + shift).div_ceil(8);
        let mut b = [0u8; 16];
        b[..len].copy_from_slice(&ids[at..at + len]);
        let id = ((u128::from_le_bytes(b) >> shift) & ((1u128 << width) - 1)) as u64;
        out.push((suffix, id));
    }
    assert_eq!(suffix as usize, slots);
    assert_eq!(out.len(), n);
    assert!(out.windows(2).all(|w| w[0] < w[1]));
    out
}
fn encode_route(rows: &[Pair], bits: usize) -> Vec<u8> {
    assert!(!rows.is_empty() && rows.len() <= 1_048_576 && rows.windows(2).all(|w| w[0] < w[1]));
    let slots = 1usize << bits;
    let n = rows.len();
    let width = (64 - rows.iter().map(|r| r.1).max().unwrap().leading_zeros()).max(1) as usize;
    let u = (slots + n).div_ceil(8);
    let mut v = vec![0u8; 5 + u + (n * width).div_ceil(8)];
    v[..4].copy_from_slice(&(n as u32).to_le_bytes());
    v[4] = width as u8;
    for (i, &(suffix, id)) in rows.iter().enumerate() {
        assert!((suffix as usize) < slots);
        let bit = suffix as usize + i;
        v[5 + bit / 8] |= 1 << (bit % 8);
        let p = i * width;
        let shift = p % 8;
        let at = 5 + u + p / 8;
        let bytes = (u128::from(id) << shift).to_le_bytes();
        for j in 0..(width + shift).div_ceil(8) {
            v[at + j] |= bytes[j];
        }
    }
    v
}
fn route_fanout(path: &Path, dir: &Path) -> Value {
    use sha2::{Digest, Sha256};
    use std::time::Instant;
    let src = env(path, true);
    let t = src.read_txn().unwrap();
    let meta = src
        .open_database::<Bytes, Bytes>(&t, Some("meta"))
        .unwrap()
        .unwrap();
    let mut pairs = Vec::<Pair>::new();
    let mut baseline = Sha256::new();
    let mut original_routes = 0u64;
    for row in meta.prefix_iter(&t, ROUTE).unwrap() {
        let (k, v) = row.unwrap();
        original_routes += 1;
        assert_eq!(k.len(), ROUTE.len() + 4);
        let p = u32::from_be_bytes(k[ROUTE.len()..].try_into().unwrap());
        for (s, id) in decode_route(v, 10) {
            let f = (p << 10) | s;
            assert!(f < 1 << 22);
            pairs.push((f, id));
            assert!(pairs.len() <= 3_000_000, "25K screen pair budget");
            baseline.update(f.to_le_bytes());
            baseline.update(id.to_le_bytes());
        }
    }
    assert!(!pairs.is_empty() && pairs.windows(2).all(|w| w[0] < w[1]));
    let baseline = baseline.finalize();
    let original = meta.stat(&t).unwrap();
    let base_bytes = std::fs::metadata(path).unwrap().len();
    let mut arms = Vec::new();
    for bits in [9usize, 10, 11, 12] {
        let dstpath = dir.join(format!("fanout-{bits}.pbyte"));
        let dst = env(&dstpath, false);
        let mut w = dst.write_txn().unwrap();
        let out = dst
            .create_database::<Bytes, Bytes>(&mut w, Some("meta"))
            .unwrap();
        // Keep ordinary state and hot rows first, cold routing next, metadata last:
        // identical phase order for all arms, no claim of production file validity.
        for row in meta.iter(&t).unwrap() {
            let (k, v) = row.unwrap();
            if !k.starts_with(ROUTE) && !k.starts_with(b"research-metadata-v1/") {
                out.put(&mut w, k, v).unwrap();
            }
        }
        let mut payload = 0u64;
        let mut row_count = 0u64;
        let start = Instant::now();
        for block in pairs.chunk_by(|a, b| a.0 >> bits == b.0 >> bits) {
            let prefix = block[0].0 >> bits;
            let mask = (1 << bits) - 1;
            let rows: Vec<_> = block.iter().map(|&(f, id)| (f & mask, id)).collect();
            let value = encode_route(&rows, bits);
            let mut key = ROUTE.to_vec();
            key.extend(prefix.to_be_bytes());
            payload += value.len() as u64;
            row_count += 1;
            out.put(&mut w, &key, &value).unwrap();
        }
        let build_ns = start.elapsed().as_nanos() as u64;
        for row in meta.prefix_iter(&t, b"research-metadata-v1/").unwrap() {
            let (k, v) = row.unwrap();
            out.put(&mut w, k, v).unwrap();
        }
        w.commit().unwrap();
        let compact = dir.join(format!("fanout-{bits}-compact.pbyte"));
        dst.copy_to_path(&compact, heed::CompactionOption::Enabled)
            .unwrap();
        let copy = env(&compact, true);
        let r = copy.read_txn().unwrap();
        let table = copy
            .open_database::<Bytes, Bytes>(&r, Some("meta"))
            .unwrap()
            .unwrap();
        let mut h = Sha256::new();
        let mut count = 0usize;
        for row in table.prefix_iter(&r, ROUTE).unwrap() {
            let (k, v) = row.unwrap();
            let p = u32::from_be_bytes(k[ROUTE.len()..].try_into().unwrap());
            for (s, id) in decode_route(v, bits) {
                let f = (p << bits) | s;
                assert_eq!(pairs[count], (f, id));
                count += 1;
                h.update(f.to_le_bytes());
                h.update(id.to_le_bytes());
            }
        }
        assert_eq!(count, pairs.len());
        assert_eq!(h.finalize(), baseline);
        for row in meta.iter(&t).unwrap() {
            let (k, v) = row.unwrap();
            if !k.starts_with(ROUTE) {
                assert_eq!(table.get(&r, k).unwrap(), Some(v));
            }
        }
        assert_eq!(
            table.len(&r).unwrap(),
            meta.len(&t).unwrap() - original_routes + row_count
        );
        let s = table.stat(&r).unwrap();
        let pages = s.branch_pages + s.leaf_pages + s.overflow_pages;
        let original_pages = original.branch_pages + original.leaf_pages + original.overflow_pages;
        let estimate =
            (base_bytes as i64) + (pages as i64 - original_pages as i64) * i64::from(s.page_size);
        arms.push(json!({"suffix_bits":bits,"fingerprint_bits":22,"route_rows":row_count,"route_payload_bytes":payload,
            "meta_branch":s.branch_pages,"meta_leaf":s.leaf_pages,"meta_overflow":s.overflow_pages,
            "meta_live_bytes":pages as u64*u64::from(s.page_size),"estimated_full_bytes":estimate,
            "build_ns":build_ns,"full_fingerprint_id_parity":true,"nonroute_raw_parity":true}));
    }
    json!({"pairs":pairs.len(),"sha256":format!("{baseline:x}"),"arms":arms,"scope":"isolated meta packing screen; estimated full file replaces actual original meta live pages; no query or mutable layout promotion"})
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 3);
    let dir = PathBuf::from(&args[2]);
    std::fs::create_dir_all(&dir).unwrap();
    let opts = NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    };
    let c = Cancel::default();
    let src = NativeDatabase::open_read_only(Path::new(&args[1]), opts).unwrap();
    let root = dir.join("compact.pbyte");
    src.compact_copy(&root).unwrap();
    let mut result = BTreeMap::new();
    for (label, routed) in [("bloom", false), ("routed", true)] {
        let path = dir.join(format!("{label}.pbyte"));
        src.compact_copy(&path).unwrap();
        let db = NativeDatabase::open(&path, opts).unwrap();
        let sid = db
            .configure_research_hybrid_layout(
                db.snapshot_id().unwrap(),
                &[
                    Start::Standard,
                    Start::Fen {
                        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
                        chess960: false,
                    },
                ],
                512,
                routed,
                &c,
            )
            .unwrap();
        let before = dir.join(format!("{label}-positions.pbyte"));
        db.compact_copy(&before).unwrap();
        db.configure_research_metadata(sid, &c).unwrap();
        let after = dir.join(format!("{label}-complete.pbyte"));
        db.compact_copy(&after).unwrap();
        db.close();
        result.insert(
            format!("{label}-positions"),
            audit(&before, &dir.join(format!("{label}-positions-meta.pbyte"))),
        );
        result.insert(
            format!("{label}-complete"),
            audit(&after, &dir.join(format!("{label}-complete-meta.pbyte"))),
        );
    }
    src.close();
    result.insert(
        "compact".into(),
        audit(&root, &dir.join("compact-meta.pbyte")),
    );
    println!(
        "{}",
        json!({"files":result,"fanout":route_fanout(&dir.join("routed-complete.pbyte"),&dir),"scope":"actual compacted named-table pages; per-prefix logical payload only; isolated sorted meta repack is not an integrated format"})
    );
}
