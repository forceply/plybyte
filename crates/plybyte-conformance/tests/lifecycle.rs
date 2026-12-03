use gigachess::{Board, Move, Square};
use plybyte_conformance::{
    exact,
    lifecycle::{assert_recovery, assert_transaction_lifecycle},
    memory::MemoryReference,
    sample_game,
};
use plybyte_core::*;

#[test]
fn lifecycle_oracle_self_test() {
    let db = MemoryReference::new([1; 16]);
    assert_transaction_lifecycle(&db).unwrap();
    assert!(!db.capabilities().durable);
}
#[test]
fn logical_recovery_and_conflict() {
    let db = MemoryReference::new([2; 16]);
    let empty = db.snapshot().unwrap();
    let mut a = db.begin_write().unwrap();
    let mut b = db.begin_write().unwrap();
    let mut game = sample_game();
    game.header.id = a.insert(game.clone()).unwrap();
    let lost = b.insert(game.clone()).unwrap();
    a.commit().unwrap();
    assert_eq!(b.commit(), Err(Error::Conflict));
    let current = db.snapshot().unwrap();
    assert_eq!(current.header(lost), Err(Error::NotFound));
    assert_recovery(empty.as_ref(), &[], std::slice::from_ref(&game), false).unwrap();
    assert!(assert_recovery(empty.as_ref(), &[], std::slice::from_ref(&game), true).is_err());
    assert_recovery(current.as_ref(), &[], std::slice::from_ref(&game), true).unwrap();
    let mut tx = db.begin_write().unwrap();
    let dropped = tx.insert(game.clone()).unwrap();
    drop(tx);
    let mut tx = db.begin_write().unwrap();
    let next = tx.insert(game).unwrap();
    tx.rollback().unwrap();
    assert!(next > dropped && dropped > lost);
}
#[test]
fn malformed_import_does_not_publish_prefix() {
    let db = MemoryReference::new([3; 16]);
    let mut tx = db.begin_write().unwrap();
    let input = format!(
        "{}\n{{bad\n",
        serde_json::to_string(&sample_game()).unwrap()
    );
    assert!(tx
        .import(
            ExchangeFormat::CanonicalV1,
            &mut input.as_bytes(),
            &Cancel::default()
        )
        .is_err());
    tx.commit().unwrap();
    assert_eq!(
        db.snapshot()
            .unwrap()
            .verify(&Cancel::default())
            .unwrap()
            .games,
        0
    );
}
#[test]
fn chess960_castling_and_board96() {
    let mut board = gigachess::fen::parse_fen("4k3/8/8/8/8/8/8/1R2K1R1 w GB - 0 1").unwrap();
    assert!(board.is_chess960());
    let bytes = board.to_board96().unwrap();
    let roundtrip = Board::from_board96(&bytes).unwrap();
    assert!(exact(&board, &roundtrip));
    let mv = Move::quiet(
        Square::from_alg("e1").unwrap(),
        Square::from_alg("b1").unwrap(),
    );
    assert!(board.legal_moves().contains(&mv));
    board.play(mv).unwrap();
    assert_eq!(
        board.king_square(gigachess::Color::White),
        Square::from_alg("c1").unwrap()
    );
}
#[test]
fn pinned_ep_and_clocks() {
    let a = gigachess::fen::parse_fen("k3r3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap();
    let b = gigachess::fen::parse_fen("k3r3/8/8/3pP3/8/8/8/4K3 w - - 12 20").unwrap();
    assert!(exact(&a, &b));
}
