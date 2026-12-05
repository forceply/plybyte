#![cfg(feature = "experiments")]
use plybyte_core::*;
use plybyte_index_lab::{Index, MainlineExact};
#[test]
fn borrowed_exact_matches_existing_key_visitor() {
    let c = Cancel::default();
    for game in plybyte_conformance::fixtures::semantic_games().unwrap() {
        let mut keys = std::collections::BTreeMap::<[u8; 40], Vec<Option<MoveWord>>>::new();
        Index::visit_game_positions(&game, Scope::Mainline, &c, |k, h| {
            keys.entry(k).or_default().push(h.next);
            Ok(())
        })
        .unwrap();
        let words: Vec<u8> = game
            .line
            .moves
            .iter()
            .flat_map(|n| n.word.to_le_bytes())
            .collect();
        let mut board = game.start.board().unwrap();
        for i in 0..=game.line.moves.len() {
            let start = Start::Board96(board.to_board96().unwrap().to_vec());
            let target = Index::compact_key(&start).unwrap();
            let exact = MainlineExact::new(&start).unwrap();
            for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                let mut next = vec![];
                exact
                    .visit_next(&game.start, &words, occurrences, &c, |n| {
                        next.push(n);
                        Ok(())
                    })
                    .unwrap();
                let expected = &keys[&target];
                assert_eq!(
                    next,
                    if occurrences == Occurrences::All {
                        expected.clone()
                    } else {
                        expected[..1].to_vec()
                    }
                );
            }
            if let Some(n) = game.line.moves.get(i) {
                board.play(gigachess::Move::from_word(n.word)).unwrap();
            }
        }
    }
}
