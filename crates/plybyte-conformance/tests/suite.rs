use plybyte_conformance::{canonical, memory::MemoryReference, sample_game, suite::*};
use plybyte_core::*;
#[test]
fn shared_suite_memory_and_pgn() {
    let db = MemoryReference::new([7; 16]);
    let mut tx = db.begin_write().unwrap();
    let mut games = vec![];
    for i in 0..4 {
        let mut g = sample_game();
        g.header.date.year = if i != 0 { 2020 } else { 0 };
        g.header.white_elo = if i != 1 {
            Fact::Value(2400)
        } else {
            Fact::Missing
        };
        g.header.id = tx.insert(g.clone()).unwrap();
        games.push(g);
    }
    tx.commit().unwrap();
    let snap = db.snapshot().unwrap();
    assert_records(snap.as_ref(), &games).unwrap();
    for q in standard_queries() {
        assert_query_path(
            snap.id(),
            &games,
            &q,
            2,
            |q, p, c| snap.query(q, p, c),
            |q, c| snap.aggregate(q, c),
        )
        .unwrap();
    }
    let mut bytes = vec![];
    snap.export(ExchangeFormat::Pgn, &mut bytes, &Cancel::default())
        .unwrap();
    let other = MemoryReference::new([8; 16]);
    let mut tx = other.begin_write().unwrap();
    assert_eq!(
        tx.import(
            ExchangeFormat::Pgn,
            &mut bytes.as_slice(),
            &Cancel::default()
        )
        .unwrap(),
        4
    );
    tx.commit().unwrap();
    assert_records(other.snapshot().unwrap().as_ref(), &games).unwrap();
}
#[test]
fn canonical_transport_order() {
    let g = sample_game();
    let mut bytes = vec![];
    canonical::write_record(&mut bytes, &g).unwrap();
    let mut n = 0;
    canonical::read_records(bytes.as_slice(), &Cancel::default(), |copy| {
        assert_eq!(copy, g);
        n += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(n, 1);
    let duplicate = [bytes.clone(), bytes].concat();
    assert!(canonical::read_records(duplicate.as_slice(), &Cancel::default(), |_| Ok(())).is_err());
}
#[test]
fn explicit_chess960_without_castling() {
    let s = Start::Fen {
        fen: "4k3/8/8/8/8/8/8/4K3 w - - 0 1".into(),
        chess960: true,
    };
    let board = s.board().unwrap();
    assert!(board.is_chess960());
    assert!(gigachess::Board::from_board96(&board.to_board96().unwrap())
        .unwrap()
        .is_chess960());
}
