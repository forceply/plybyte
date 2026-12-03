use plybyte_conformance::{
    fixtures::{semantic_games, semantic_queries},
    memory::MemoryReference,
    suite::{assert_query_path, assert_records},
};
use plybyte_core::*;
#[test]
fn rich_shared_semantic_fixture() {
    let games = semantic_games().unwrap();
    assert_eq!(games.len(), 11);
    let db = MemoryReference::new([23; 16]);
    let mut tx = db.begin_write().unwrap();
    for g in &games {
        projection::validate_game(g, &Cancel::default()).unwrap();
        assert_eq!(tx.insert(g.clone()).unwrap(), g.header.id);
    }
    tx.commit().unwrap();
    let snap = db.snapshot().unwrap();
    assert_records(snap.as_ref(), &games).unwrap();
    for q in semantic_queries(&games) {
        for size in [1, 3, 50] {
            assert_query_path(
                snap.id(),
                &games,
                &q,
                size,
                |q, p, c| snap.query(q, p, c),
                |q, c| snap.aggregate(q, c),
            )
            .unwrap();
        }
    }
}
