// Copied into an isolated integration checkout by P2 CI, not into P3's branch.
use plybyte_conformance::{aggregate, query, sample_game};
use plybyte_core::*;
use plybyte_index_lab::{Index, Mode, SnapshotSource};
use plybyte_sealed_experiment::{append, create, Sealed};

#[test]
fn pinned_index_matches_replay_oracle_and_rejects_new_generation() {
    let root = std::env::temp_dir().join(format!("plybyte-p2-p3-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let c = Cancel::default();
    let sid = SnapshotId {
        source: [71; 16],
        generation: 1,
    };
    let games: Vec<_> = (1..=32)
        .map(|i| {
            let mut g = sample_game();
            g.header.id = GameId(i);
            g.header.date.year = Some(1990 + i as u16);
            g
        })
        .collect();
    create(&root, sid, 32, games.clone().into_iter().map(Ok), &c).unwrap();
    let old = Sealed::open(&root).unwrap();
    let source = SnapshotSource(&old);
    let q = Query {
        filter: Filter::Year {
            min: 1995,
            max: 2010,
        },
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::YearDescending,
    };
    let expected = query(&games, &q, &c).unwrap();
    for mode in [Mode::Adaptive, Mode::AdaptiveCached, Mode::Roaring] {
        let index = Index::build(sid, games.clone(), mode, &c).unwrap();
        assert_eq!(index.query(&source, &q, &c).unwrap(), expected);
        assert_eq!(
            index.aggregate(&source, &q, &c).unwrap(),
            aggregate(&expected)
        );
        let mut after = None;
        let mut actual = Vec::new();
        loop {
            let page = index
                .page(
                    &source,
                    &q,
                    &PageRequest {
                        limit: 3,
                        after,
                        exact_total: true,
                    },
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
    let index = Index::build(sid, games, Mode::Adaptive, &c).unwrap();
    let mut g = sample_game();
    g.header.id = GameId(33);
    append(&root, sid, [Ok(g)], &c).unwrap();
    let new = Sealed::open(&root).unwrap();
    assert_ne!(new.id(), old.id());
    assert!(index.query(&SnapshotSource(&new), &q, &c).is_err());
    assert_eq!(index.query(&source, &q, &c).unwrap(), expected);
}

#[test]
fn shared_rich_fixture_composed_queries() {
    use plybyte_conformance::{
        fixtures::{semantic_games, semantic_queries},
        suite::assert_query_path,
    };
    let root = std::env::temp_dir().join(format!("plybyte-p2-p3-rich-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let c = Cancel::default();
    let games = semantic_games().unwrap();
    let sid = SnapshotId {
        source: [73; 16],
        generation: 1,
    };
    create(
        &root,
        sid,
        games.len() as u64,
        games.clone().into_iter().map(Ok),
        &c,
    )
    .unwrap();
    let store = Sealed::open(&root).unwrap();
    let source = SnapshotSource(&store);
    for mode in [
        Mode::Adaptive,
        Mode::AdaptiveMeta,
        Mode::Hybrid,
        Mode::SparseSorted,
    ] {
        let idx = Index::build(sid, games.clone(), mode, &c).unwrap();
        for q in semantic_queries(&games) {
            assert_query_path(
                sid,
                &games,
                &q,
                3,
                |q, p, c| idx.page(&source, q, p, c),
                |q, c| idx.aggregate(&source, q, c),
            )
            .unwrap();
        }
    }
}
