#![cfg(all(feature = "integration-lab", feature = "duckdb-engine"))]
//! Integration conformance, separate from timed runs.
use plybyte_conformance::{
    fixtures::{semantic_games, semantic_queries},
    suite::{assert_query_path, assert_records},
};
use plybyte_core::*;
use plybyte_index_lab::{Index, Mode, SnapshotSource};
use plybyte_sealed_experiment::{create, ReadStrategy, Sealed};
use plybyte_transactional_experiments::{self as p1, semantic::ExperimentalDb};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "plybyte-integrated-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn p1_semantics_and_physical_read_only() {
    let games = semantic_games().unwrap();
    let queries = semantic_queries(&games);
    let c = Cancel::default();
    for engine in ["sqlite-optimized", "redb", "lmdb", "duckdb"] {
        eprintln!("P1: {engine}");
        let scratch = Scratch::new();
        let db = ExperimentalDb::open(engine, &scratch.path().join("semantic"), [11; 16]).unwrap();
        let mut tx = db.begin_write().unwrap();
        for g in &games {
            assert_eq!(tx.insert(g.clone()).unwrap(), g.header.id);
        }
        tx.commit().unwrap();
        let snapshot = db.snapshot().unwrap();
        assert_records(snapshot.as_ref(), &games).unwrap();
        for q in &queries {
            assert_query_path(
                snapshot.id(),
                &games,
                q,
                3,
                |q, p, c| snapshot.query(q, p, c),
                |q, c| snapshot.aggregate(q, c),
            )
            .unwrap();
        }
        drop(snapshot);
        drop(db);
        let path = scratch.path().join("raw");
        let mut w = p1::open(engine, &path).unwrap();
        let changes = games
            .iter()
            .map(p1::put)
            .collect::<p1::Result<Vec<_>>>()
            .unwrap();
        w.apply(&changes, true).unwrap();
        drop(w);
        let (mut reader, native) = p1::open_readonly(engine, &path).unwrap();
        assert_eq!(native, engine != "redb");
        assert!(reader.apply(&[], true).is_err());
        let mut n = 0;
        reader
            .scan(&mut |id, b| {
                let expected = &games[n];
                assert_eq!(id, expected.header.id);
                assert_eq!(p1::decode(b)?, *expected);
                n += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(n, games.len());
        for g in &games {
            let b = reader.get(g.header.id).unwrap().unwrap();
            assert_eq!(p1::decode_header(&b).unwrap(), g.header);
            assert_eq!(p1::decode(&b).unwrap(), *g);
        }
        c.check().unwrap();
    }
}
#[test]
fn p2_p3_rich_semantic_composition() {
    let games = semantic_games().unwrap();
    let queries = semantic_queries(&games);
    let c = Cancel::default();
    let scratch = Scratch::new();
    let path = scratch.path().join("packed");
    let sid = SnapshotId {
        source: [23; 16],
        generation: 1,
    };
    create(
        &path,
        sid,
        games.len() as u64,
        games.clone().into_iter().map(Ok),
        &c,
    )
    .unwrap();
    let snapshot = Sealed::open_with(&path, ReadStrategy::Buffered).unwrap();
    assert_records(&snapshot, &games).unwrap();
    for q in queries.iter().filter(|q| q.position.is_none()) {
        assert_query_path(
            sid,
            &games,
            q,
            3,
            |q, p, c| snapshot.query(q, p, c),
            |q, c| snapshot.aggregate(q, c),
        )
        .unwrap();
    }
    let source = SnapshotSource(&snapshot);
    for mode in [
        Mode::GameIds,
        Mode::Ply,
        Mode::NextMove,
        Mode::Adaptive,
        Mode::AdaptiveCached,
        Mode::AdaptiveMeta,
        Mode::Sparse,
        Mode::SparseSorted,
        Mode::Roaring,
        Mode::Hybrid,
    ] {
        eprintln!("P3: {mode:?}");
        let mut stored = vec![];
        snapshot
            .stream(&c, &mut |g| {
                stored.push(g);
                Ok(())
            })
            .unwrap();
        let index = Index::build(sid, stored, mode, &c).unwrap();
        for q in &queries {
            assert_query_path(
                sid,
                &games,
                q,
                3,
                |q, p, c| index.page(&source, q, p, c),
                |q, c| index.aggregate(&source, q, c),
            )
            .unwrap_or_else(|e| panic!("{mode:?} {q:?}: {e}"));
        }
    }
}
