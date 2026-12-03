#![cfg(feature = "experiments")]
use gigachess::{Board, Move, Role, Square};
use plybyte_core::*;
use plybyte_index_lab::*;
use std::{cell::Cell, collections::BTreeMap};

struct Memory {
    id: SnapshotId,
    games: BTreeMap<GameId, Game>,
    reads: Cell<usize>,
}
impl Source for Memory {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.reads.set(self.reads.get() + 1);
        self.games.get(&id).cloned().ok_or(Error::NotFound)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.games
            .get(&id)
            .map(|g| g.header.clone())
            .ok_or(Error::NotFound)
    }
}
fn make(start: Start, words: Vec<u16>, id: u64) -> Game {
    let mut g = plybyte_conformance::sample_game();
    g.header.id = GameId(id);
    g.start = start;
    g.header.mainline_plies = words.len() as u32;
    g.line.moves = words
        .into_iter()
        .map(|word| Node {
            word,
            annotation: Annotation {
                before: vec![],
                after: vec![],
                nags: vec![],
            },
            alternatives: vec![],
        })
        .collect();
    g
}
fn fen(f: &str) -> Start {
    let b = gigachess::fen::parse_fen(f).unwrap();
    Start::Board96(b.to_board96().unwrap().to_vec())
}
fn word(a: &str, b: &str, r: Option<Role>) -> u16 {
    Move::new(
        Square::from_alg(a).unwrap(),
        Square::from_alg(b).unwrap(),
        r,
    )
    .word()
}
fn q(p: Position, s: Scope, o: Occurrences) -> Query {
    Query {
        position: Some(PositionQuery {
            position: p,
            scope: s,
            occurrences: o,
        }),
        filter: Filter::All,
        sort: Sort::Id,
    }
}
#[test]
fn all_modes_against_oracle() {
    let mut games = Vec::new();
    for i in 1..=12 {
        let mut g = plybyte_conformance::sample_game();
        g.header.id = GameId(i);
        g.header.date.year = Some(2000 + i as u16);
        games.push(g);
    }
    let ep = fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1");
    let no_ep = fen("4k3/8/8/3pP3/8/8/8/4K3 w - - 8 9");
    let rights = fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
    let no_rights = fen("r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1");
    let x960 = fen("rkr5/8/8/8/8/8/8/RKR5 w ACac - 0 1");
    for (i, s) in [
        ep.clone(),
        no_ep.clone(),
        rights.clone(),
        no_rights.clone(),
        x960.clone(),
    ]
    .into_iter()
    .enumerate()
    {
        games.push(make(s, vec![], 100 + i as u64));
    }
    let promo = fen("4k3/P7/8/8/8/8/8/4K3 w - - 0 1");
    for (i, r) in [Role::Knight, Role::Bishop, Role::Rook, Role::Queen]
        .into_iter()
        .enumerate()
    {
        games.push(make(
            promo.clone(),
            vec![word("a7", "a8", Some(r))],
            200 + i as u64,
        ));
    }
    let mut transposed = Vec::new();
    for seq in [
        [("g1", "f3"), ("g8", "f6"), ("b1", "c3"), ("b8", "c6")],
        [("b1", "c3"), ("b8", "c6"), ("g1", "f3"), ("g8", "f6")],
    ] {
        let words: Vec<_> = seq.into_iter().map(|(a, b)| word(a, b, None)).collect();
        let mut board = Board::startpos();
        for &w in &words {
            board.play(Move::from_word(w)).unwrap();
        }
        transposed.push(Start::Board96(board.to_board96().unwrap().to_vec()));
        games.push(make(Start::Standard, words, 300 + transposed.len() as u64));
    }
    let mut queries = vec![];
    for p in [
        Start::Standard,
        ep,
        no_ep,
        rights,
        no_rights,
        x960,
        promo,
        transposed[0].clone(),
    ] {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                queries.push(q(Position::Exact(p.clone()), scope, occ));
            }
        }
    }
    queries.push(q(
        Position::Partial {
            masks: vec![PieceMask {
                color: 0,
                role: 1,
                required: 1 << 21,
                forbidden: 1 << 6,
            }],
            turn: None,
        },
        Scope::AllVariations,
        Occurrences::All,
    ));
    let mut filtered = queries[3].clone();
    filtered.filter = Filter::Year {
        min: 2002,
        max: 2008,
    };
    filtered.sort = Sort::YearDescending;
    queries.push(filtered);
    let id = SnapshotId {
        source: [42; 16],
        generation: 9,
    };
    let mut source = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    let cancel = Cancel::default();
    for mode in [
        Mode::GameIds,
        Mode::Ply,
        Mode::NextMove,
        Mode::Adaptive,
        Mode::AdaptiveCached,
        Mode::Roaring,
    ] {
        let idx = Index::build(id, games.iter().cloned().rev(), mode, &cancel).unwrap();
        for query in &queries {
            let exp = plybyte_conformance::query(&games, query, &cancel).unwrap();
            source.reads.set(0);
            assert_eq!(
                idx.query(&source, query, &cancel).unwrap(),
                exp,
                "{mode:?} {query:?}"
            );
            assert_eq!(
                idx.aggregate(&source, query, &cancel).unwrap(),
                plybyte_conformance::aggregate(&exp)
            );
            if matches!(mode, Mode::NextMove | Mode::Adaptive | Mode::AdaptiveCached) {
                assert_eq!(source.reads.get(), 0);
            }
            let mut all = vec![];
            let mut after = None;
            loop {
                let p = idx
                    .page(
                        &source,
                        query,
                        &PageRequest {
                            limit: 3,
                            after,
                            exact_total: true,
                        },
                        &cancel,
                    )
                    .unwrap();
                assert_eq!(p.exact_total, Some(exp.len() as u64));
                all.extend(p.rows);
                after = p.next;
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(all, exp);
        }
        let stale = idx
            .page(
                &source,
                &queries[3],
                &PageRequest {
                    limit: 1,
                    after: None,
                    exact_total: true,
                },
                &cancel,
            )
            .unwrap()
            .next
            .unwrap();
        assert_eq!(
            idx.page(
                &source,
                &queries[0],
                &PageRequest {
                    limit: 1,
                    after: Some(stale),
                    exact_total: true
                },
                &cancel
            ),
            Err(Error::StaleCursor)
        );
        source.id.generation += 1;
        assert_eq!(
            idx.query(&source, &queries[0], &cancel),
            Err(Error::Conflict)
        );
        source.id.generation -= 1;
        let stop = Cancel::default();
        stop.cancel();
        assert_eq!(
            idx.query(&source, &queries[0], &stop),
            Err(Error::Cancelled)
        );
    }
}
#[test]
fn streaming_pages_cross_checkpoints_and_validate_cursor() {
    let c = Cancel::default();
    let id = SnapshotId {
        source: [3; 16],
        generation: 1,
    };
    let games: Vec<_> = (0..700)
        .map(|i| {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId(i * 3 + 5);
            g.header.date.year = Some(2000 + (i % 20) as u16);
            // A different setup and no moves on some IDs; initial position occurs only in the remaining games.
            if i % 13 == 0 {
                g = make(fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1"), vec![], g.header.id.0);
            }
            g
        })
        .collect();
    let source = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    for mode in [Mode::NextMove, Mode::Adaptive, Mode::AdaptiveCached] {
        let idx = Index::build(id, games.iter().cloned(), mode, &c).unwrap();
        for scope in [Scope::Mainline, Scope::AllVariations] {
            let mut query = q(Position::Exact(Start::Standard), scope, Occurrences::All);
            for filter in [
                Filter::All,
                Filter::Year {
                    min: 2007,
                    max: 2010,
                },
            ] {
                query.filter = filter;
                let expected = plybyte_conformance::query(&games, &query, &c).unwrap();
                let mut after = None;
                let mut rows = vec![];
                let mut page_num = 0;
                loop {
                    let exact_total = page_num % 2 == 0;
                    let p = idx
                        .page(
                            &source,
                            &query,
                            &PageRequest {
                                limit: 47,
                                after,
                                exact_total,
                            },
                            &c,
                        )
                        .unwrap();
                    assert_eq!(p.exact_total, exact_total.then_some(expected.len() as u64));
                    rows.extend(p.rows);
                    after = p.next;
                    page_num += 1;
                    if after.is_none() {
                        break;
                    }
                }
                assert_eq!(rows, expected);
                let first = idx
                    .page(
                        &source,
                        &query,
                        &PageRequest {
                            limit: 2,
                            after: None,
                            exact_total: false,
                        },
                        &c,
                    )
                    .unwrap();
                let mut invalid = first.next.unwrap();
                invalid.opaque[1..9].copy_from_slice(&0u64.to_le_bytes());
                assert_eq!(
                    idx.page(
                        &source,
                        &query,
                        &PageRequest {
                            limit: 2,
                            after: Some(invalid),
                            exact_total: false
                        },
                        &c
                    ),
                    Err(Error::StaleCursor)
                );
            }
        }
    }
}

#[test]
fn immutable_generations_preserve_edits_deletes_and_old_readers() {
    let c = Cancel::default();
    let id = SnapshotId {
        source: [4; 16],
        generation: 10,
    };
    let a = plybyte_conformance::sample_game();
    let mut b = a.clone();
    b.header.id = GameId(2);
    let source = Memory {
        id,
        games: [(GameId(1), a.clone()), (GameId(2), b.clone())]
            .into_iter()
            .collect(),
        reads: Cell::new(0),
    };
    let base = GenerationIndex::build(id, [a.clone(), b.clone()], &c).unwrap();
    let query = q(
        Position::Exact(Start::Standard),
        Scope::AllVariations,
        Occurrences::All,
    );
    let before = base.query(&source, &query, &c).unwrap();
    let changed = make(fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1"), vec![], 1);
    let mut inserted = a.clone();
    inserted.header.id = GameId(3);
    let mut next_id = id;
    next_id.generation += 1;
    let next = base
        .apply(
            next_id,
            [
                Change::Replace(changed.clone()),
                Change::Delete(GameId(2)),
                Change::Insert(inserted.clone()),
            ],
            &c,
        )
        .unwrap();
    let new_games = vec![changed, inserted.clone()];
    let next_source = Memory {
        id: next_id,
        games: new_games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    let expected = plybyte_conformance::query(&new_games, &query, &c).unwrap();
    assert_eq!(next.query(&next_source, &query, &c).unwrap(), expected);
    assert_eq!(
        next.aggregate(&next_source, &query, &c).unwrap(),
        plybyte_conformance::aggregate(&expected)
    );
    assert_eq!(base.query(&source, &query, &c).unwrap(), before);
    assert_eq!(base.query(&next_source, &query, &c), Err(Error::Conflict));
    assert_eq!(next.query(&source, &query, &c), Err(Error::Conflict));
    let mut third_id = next_id;
    third_id.generation += 1;
    inserted.header.white_elo = Some(1800);
    inserted.header.result = GameResult::BlackWin;
    let third = next
        .apply(third_id, [Change::Replace(inserted.clone())], &c)
        .unwrap();
    let third_games = vec![new_games[0].clone(), inserted];
    let third_source = Memory {
        id: third_id,
        games: third_games
            .iter()
            .map(|g| (g.header.id, g.clone()))
            .collect(),
        reads: Cell::new(0),
    };
    let expected = plybyte_conformance::query(&third_games, &query, &c).unwrap();
    assert_eq!(
        third.aggregate(&third_source, &query, &c).unwrap(),
        plybyte_conformance::aggregate(&expected)
    );
    let compacted = third.compact(&third_source, &c).unwrap();
    assert_eq!(compacted.segment_count(), 1);
    assert_eq!(
        compacted.query(&third_source, &query, &c).unwrap(),
        expected
    );
    let mut fourth_id = third_id;
    fourth_id.generation += 1;
    assert!(matches!(
        compacted.apply(fourth_id, [Change::Insert(b)], &c),
        Err(Error::Conflict)
    ));
    let stopped = Cancel::default();
    stopped.cancel();
    assert!(matches!(
        third.apply(fourth_id, [Change::Delete(GameId(3))], &stopped),
        Err(Error::Cancelled)
    ));
    assert_eq!(third.query(&third_source, &query, &c).unwrap(), expected);
}
