//! Deterministic repeated-corpus stress fixture, not a unique-game corpus.
use plybyte_core::{records::PlayableRecord, Cancel, GameId};
use plybyte_native::{
    unified_api::{IndexOptions, Mutation},
    NativeDatabase, NativeOptions,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    time::{Duration, Instant},
};
fn digest(h: &mut Sha256, r: &PlayableRecord) {
    let bytes = serde_json::to_vec(r).unwrap();
    h.update((bytes.len() as u64).to_le_bytes());
    h.update(bytes);
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 4);
    let projected = match a[3].as_str() {
        "rich" => false,
        "projected" => true,
        _ => panic!("rich or projected required"),
    };
    let opts = NativeOptions {
        max_read_age: Duration::from_secs(1800),
        ..Default::default()
    };
    let src = NativeDatabase::open_read_only(Path::new(&a[1]), opts).unwrap();
    let dst = NativeDatabase::create(Path::new(&a[2]), IndexOptions::COMPACT, opts).unwrap();
    let c = Cancel::default();
    let source_count = src.read(&c, |s| s.count()).unwrap();
    assert_eq!(source_count, 100000);
    let mut expected = Sha256::new();
    let mut n = 0u64;
    let mut plies = 0u64;
    let start = Instant::now();
    let report = dst
        .import_batches(dst.snapshot_id().unwrap(), 128, &c, |emit| {
            for _ in 0..10 {
                src.read(&c, |s| {
                    s.visit(|mut r| {
                        n += 1;
                        r.game.header.id = GameId(n);
                        plies += u64::from(r.game.header.mainline_plies);
                        if projected {
                            r.game.line.initial_comments.clear();
                            for node in &mut r.game.line.moves {
                                node.alternatives.clear();
                                node.annotation.before.clear();
                                node.annotation.after.clear();
                                node.annotation.nags.clear();
                            }
                        }
                        digest(&mut expected, &r);
                        emit(Mutation::InsertRecord(r))
                    })
                })?;
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(report.committed, 1000000);
    assert_eq!(n, 1000000);
    let import_ns = start.elapsed().as_nanos() as u64;
    let expected = expected.finalize();
    let start = Instant::now();
    let mut actual = Sha256::new();
    dst.read(&c, |s| {
        assert_eq!(s.verify()?, 1000000);
        let mut id = 0;
        s.visit(|r| {
            id += 1;
            assert_eq!(r.game.header.id, GameId(id));
            digest(&mut actual, &r);
            Ok(())
        })?;
        assert_eq!(id, 1000000);
        Ok(())
    })
    .unwrap();
    assert_eq!(actual.finalize(), expected);
    println!(
        "{}",
        json!({"source_count":source_count,"repetitions":10,"records":n,"mainline_plies":plies,
    "projected":projected,"canonical_record_sha256":format!("{expected:x}"),"import_ns":import_ns,"verification_ns":start.elapsed().as_nanos()as u64,
    "allocated_bytes":dst.allocated_bytes(),"scope":"ten ordered repetitions of public rich 100K; distinct destination IDs, repeated logical games; projected removes comments/NAGs/variations only; not a million independent games"})
    );
}
