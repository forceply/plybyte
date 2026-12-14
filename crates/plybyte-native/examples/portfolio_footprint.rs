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
    let root = dir.join("compact.pb");
    src.compact_copy(&root).unwrap();
    let mut result = BTreeMap::new();
    for (label, routed) in [("bloom", false), ("routed", true)] {
        let path = dir.join(format!("{label}.pb"));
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
        let before = dir.join(format!("{label}-positions.pb"));
        db.compact_copy(&before).unwrap();
        db.configure_research_metadata(sid, &c).unwrap();
        let after = dir.join(format!("{label}-complete.pb"));
        db.compact_copy(&after).unwrap();
        db.close();
        result.insert(
            format!("{label}-positions"),
            audit(&before, &dir.join(format!("{label}-positions-meta.pb"))),
        );
        result.insert(
            format!("{label}-complete"),
            audit(&after, &dir.join(format!("{label}-complete-meta.pb"))),
        );
    }
    src.close();
    result.insert("compact".into(), audit(&root, &dir.join("compact-meta.pb")));
    println!(
        "{}",
        json!({"files":result,"scope":"actual compacted named-table pages; per-prefix logical payload only; isolated sorted meta repack is not an integrated format"})
    );
}
