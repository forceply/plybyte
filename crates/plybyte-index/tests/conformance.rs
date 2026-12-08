use gigachess::{Board, Move, Role, Square};
use plybyte_core::*;
use plybyte_index::*;
use std::{cell::Cell, collections::BTreeMap};

struct Memory {
    id: Snapshot,
    games: BTreeMap<GameId, Game>,
    reads: Cell<usize>,
}
impl Source for Memory {
    fn id(&self) -> Snapshot {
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
        g.header.date.year = 2000 + i as u16;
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
    let id = Snapshot {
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
        Mode::AdaptiveMeta,
        Mode::Sparse,
        Mode::SparseSorted,
        Mode::Hybrid,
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
            if matches!(
                mode,
                Mode::NextMove | Mode::Adaptive | Mode::AdaptiveCached | Mode::AdaptiveMeta
            ) {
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
    let id = Snapshot {
        source: [3; 16],
        generation: 1,
    };
    let games: Vec<_> = (0..700)
        .map(|i| {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId(i * 3 + 5);
            g.header.date.year = 2000 + (i % 20) as u16;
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
    let id = Snapshot {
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
    inserted.header.white_elo = Fact::Value(1800);
    inserted.header.result = Fact::Value(Score::BlackWin);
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

#[test]
fn forced_fingerprint_collisions_verify_exact_board_and_variation() {
    let c = Cancel::default();
    let id = Snapshot {
        source: [6; 16],
        generation: 2,
    };
    let mut games = vec![];
    let mut targets = vec![];
    for i in 0..12u64 {
        let mut g = plybyte_conformance::sample_game();
        g.header.id = GameId(100 + i);
        // distinct singleton custom positions, same fingerprint (0 bits).
        let mut b = Board::startpos();
        let mv = b.legal_moves()[i as usize];
        b.play(mv).unwrap();
        let start = Start::Board96(b.to_board96().unwrap().to_vec());
        g.start = start.clone();
        g.line.moves.clear();
        g.header.mainline_plies = 0;
        targets.push(start);
        games.push(g);
    }
    // A position seen only inside a variation, with a unique terminal hit.
    let variation = plybyte_conformance::sample_game();
    let mut vboard = Board::startpos();
    vboard
        .play(Move::from_word(
            variation.line.moves[0].alternatives[0].moves[0].word,
        ))
        .unwrap();
    let target = Start::Board96(vboard.to_board96().unwrap().to_vec());
    // Exclude any duplicate from the custom setup fixture.
    games.retain(|g| !plybyte_conformance::exact(&g.start.board().unwrap(), &vboard));
    games.push(variation);
    targets.push(target);
    targets.push(fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1"));
    let src = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    for mode in [Mode::Sparse, Mode::SparseSorted] {
        let idx =
            Index::build_with_fingerprint_bits(id, games.iter().cloned(), mode, 0, &c).unwrap();
        for start in &targets {
            for scope in [Scope::Mainline, Scope::AllVariations] {
                let query = q(Position::Exact(start.clone()), scope, Occurrences::All);
                let exp = plybyte_conformance::query(&games, &query, &c).unwrap();
                assert_eq!(idx.query(&src, &query, &c).unwrap(), exp);
                assert_eq!(
                    idx.page(
                        &src,
                        &query,
                        &PageRequest {
                            limit: 2,
                            after: None,
                            exact_total: true
                        },
                        &c
                    )
                    .unwrap()
                    .exact_total,
                    Some(exp.len() as u64)
                );
                assert_eq!(
                    idx.aggregate(&src, &query, &c).unwrap(),
                    plybyte_conformance::aggregate(&exp)
                );
            }
        }
    }
    assert!(src.reads.get() > 0);
}
#[test]
fn metadata_bitmap_counts_and_boolean_semantics() {
    let c = Cancel::default();
    let id = Snapshot {
        source: [8; 16],
        generation: 2,
    };
    let games: Vec<_> = (0..500u64)
        .map(|i| {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId((1u64 << 33) + i * 3);
            g.header.date.year = if i % 7 != 0 {
                1990 + (i % 25) as u16
            } else {
                0
            };
            g.header.white_elo = if i % 3 != 0 {
                Fact::Value(1800 + (i % 700) as u32)
            } else {
                Fact::Missing
            };
            g.header.black_elo = if i % 5 != 0 {
                Fact::Value(1900 + (i % 500) as u32)
            } else {
                Fact::Missing
            };
            g.header.result = [
                Fact::Value(Score::WhiteWin),
                Fact::Value(Score::BlackWin),
                Fact::Value(Score::Draw),
                Fact::Value(Score::Unfinished),
                Fact::Missing,
            ][i as usize % 5];
            g
        })
        .collect();
    let src = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    let idx = Index::build(id, games.iter().cloned(), Mode::AdaptiveMeta, &c).unwrap();
    let year = Filter::Year {
        min: 2000,
        max: 2010,
    };
    let elo = Filter::EloBoth {
        min: 2000,
        max: 2500,
    };
    let result = Filter::Result(Fact::Value(Score::Draw));
    let text = Filter::Text {
        field: Field::White,
        mode: TextMatch::Exact,
        value: "Åsa".into(),
    };
    let filters = vec![
        Filter::All,
        year.clone(),
        elo.clone(),
        result.clone(),
        Filter::And(vec![year.clone(), elo.clone(), result.clone()]),
        Filter::Or(vec![year.clone(), elo.clone()]),
        Filter::Not(Box::new(year.clone())),
        Filter::Not(Box::new(elo.clone())),
        Filter::Not(Box::new(Filter::Or(vec![year.clone(), result.clone()]))),
        Filter::Year {
            min: 2020,
            max: 1990,
        },
        Filter::And(vec![]),
        Filter::Or(vec![]),
        Filter::And(vec![year.clone(), text.clone()]),
        Filter::Not(Box::new(Filter::Or(vec![year, text]))),
    ];
    for f in filters {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                let mut query = q(Position::Exact(Start::Standard), scope, occ);
                query.filter = f.clone();
                let expected = plybyte_conformance::query(&games, &query, &c).unwrap();
                assert_eq!(
                    idx.aggregate(&src, &query, &c).unwrap(),
                    plybyte_conformance::aggregate(&expected)
                );
                let mut after = None;
                let mut all = vec![];
                loop {
                    let page = idx
                        .page(
                            &src,
                            &query,
                            &PageRequest {
                                limit: 37,
                                after,
                                exact_total: true,
                            },
                            &c,
                        )
                        .unwrap();
                    assert_eq!(page.exact_total, Some(expected.len() as u64));
                    all.extend(page.rows);
                    after = page.next;
                    if after.is_none() {
                        break;
                    }
                }
                assert_eq!(all, expected);
            }
        }
    }
}

#[test]
fn partitioned_hybrid_matches_oracle_and_cleans_scratch() {
    let c = Cancel::default();
    let id = Snapshot {
        source: [17; 16],
        generation: 3,
    };
    let games: Vec<_> = (1..=180)
        .map(|i| {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId(i);
            g.header.white_elo = Fact::Value(1800 + (i % 40) as u32);
            g
        })
        .collect();
    let src = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    let root = std::env::temp_dir().join(format!(
        "plybyte-spill-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let limits = BuildLimits {
        max_scratch_bytes: 8 * 1024 * 1024,
        max_partition_records: 10000,
    };
    let (idx, stats) = Index::build_partitioned(
        id,
        games.iter().rev().cloned(),
        Mode::Hybrid,
        &root,
        limits,
        &c,
    )
    .unwrap();
    assert!(stats.scratch_bytes > 0 && stats.max_partition_records > 0);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    let filters = [
        Filter::All,
        Filter::EloBoth {
            min: 1810,
            max: 1820,
        },
    ];
    for filter in filters {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            let mut query = q(Position::Exact(Start::Standard), scope, Occurrences::All);
            query.filter = filter.clone();
            let exp = plybyte_conformance::query(&games, &query, &c).unwrap();
            assert_eq!(idx.query(&src, &query, &c).unwrap(), exp);
            assert_eq!(
                idx.aggregate(&src, &query, &c).unwrap(),
                plybyte_conformance::aggregate(&exp)
            );
            let page = idx
                .page(
                    &src,
                    &query,
                    &PageRequest {
                        limit: 13,
                        after: None,
                        exact_total: true,
                    },
                    &c,
                )
                .unwrap();
            assert_eq!(page.rows, exp.iter().take(13).cloned().collect::<Vec<_>>());
            assert_eq!(page.exact_total, Some(exp.len() as u64));
        }
    }
    for limits in [
        BuildLimits {
            max_scratch_bytes: 1,
            max_partition_records: 10000,
        },
        BuildLimits {
            max_scratch_bytes: 8 * 1024 * 1024,
            max_partition_records: 1,
        },
    ] {
        assert!(matches!(
            Index::build_partitioned(id, games.iter().cloned(), Mode::Hybrid, &root, limits, &c),
            Err(Error::Invalid(_))
        ));
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    }
    let stopped = Cancel::default();
    stopped.cancel();
    assert!(matches!(
        Index::build_partitioned(
            id,
            games.iter().cloned(),
            Mode::Hybrid,
            &root,
            limits,
            &stopped
        ),
        Err(Error::Cancelled)
    ));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    std::fs::remove_dir(root).unwrap();
}
#[test]
fn reachability_is_conservative_for_material_pawns_and_variations() {
    let c = Cancel::default();
    let id = Snapshot {
        source: [19; 16],
        generation: 2,
    };
    let mut games = vec![];
    for i in 0..20u64 {
        let mut g = plybyte_conformance::sample_game();
        g.header.id = GameId(i + 1);
        games.push(g);
    }
    let mut g = plybyte_conformance::sample_game();
    g.header.id = GameId(100);
    g.start = fen("4k3/P7/8/8/8/8/8/4K3 w - - 0 1");
    g.line.moves = vec![Node {
        word: Move::new(
            gigachess::Square::from_alg("a7").unwrap(),
            gigachess::Square::from_alg("a8").unwrap(),
            Some(gigachess::Role::Queen),
        )
        .word(),
        annotation: Annotation {
            before: vec![],
            after: vec![],
            nags: vec![],
        },
        alternatives: vec![],
    }];
    g.header.mainline_plies = 1;
    games.push(g);
    let src = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    let full = Index::build(id, games.iter().cloned(), Mode::Adaptive, &c).unwrap();
    let hybrid = Index::build(id, games.iter().cloned(), Mode::Hybrid, &c).unwrap();
    let pattern = Pattern {
        material: vec![MaterialRange {
            color: 0,
            role: 4,
            min: 1,
            max: 1,
        }],
        pawns: [Some(0), Some(0)],
        ..Pattern::default()
    };
    assert_eq!(
        hybrid.pattern_candidates(&src, &pattern, &c).unwrap(),
        vec![GameId(100)]
    );
    let expected = full
        .pattern_hits(&src, &pattern, Scope::AllVariations, Occurrences::All, &c)
        .unwrap();
    assert_eq!(expected.len(), 1);
    assert_eq!(expected[&GameId(100)][0].ply, 1);
    assert_eq!(
        hybrid
            .pattern_hits(&src, &pattern, Scope::AllVariations, Occurrences::All, &c)
            .unwrap(),
        expected
    );
    let patterns = [
        vec![PieceMask {
            color: 0,
            role: 4,
            required: 1u64 << 56,
            forbidden: 0,
        }],
        vec![PieceMask {
            color: 0,
            role: 0,
            required: 0,
            forbidden: u64::MAX,
        }],
        vec![PieceMask {
            color: 1,
            role: 5,
            required: 1u64 << 60,
            forbidden: 0,
        }],
        vec![],
    ];
    for masks in patterns {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                let query = q(
                    Position::Partial {
                        masks: masks.clone(),
                        turn: None,
                    },
                    scope,
                    occ,
                );
                let expected = plybyte_conformance::query(&games, &query, &c).unwrap();
                assert_eq!(hybrid.query(&src, &query, &c).unwrap(), expected);
            }
        }
    }
}

#[test]
fn shared_rich_semantic_fixture_all_index_modes() {
    let c = Cancel::default();
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    let id = Snapshot {
        source: [21; 16],
        generation: 1,
    };
    let src = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    for mode in [
        Mode::GameIds,
        Mode::Ply,
        Mode::NextMove,
        Mode::Adaptive,
        Mode::AdaptiveCached,
        Mode::AdaptiveMeta,
        Mode::Roaring,
        Mode::Sparse,
        Mode::SparseSorted,
        Mode::Hybrid,
    ] {
        let idx = Index::build(id, games.iter().cloned(), mode, &c).unwrap();
        for q in plybyte_conformance::fixtures::semantic_queries(&games) {
            assert_eq!(
                idx.query(&src, &q, &c).unwrap(),
                plybyte_conformance::query(&games, &q, &c).unwrap(),
                "{mode:?} {q:?}"
            );
            plybyte_conformance::suite::assert_query_path(
                id,
                &games,
                &q,
                3,
                |q, p, c| idx.page(&src, q, p, c),
                |q, c| idx.aggregate(&src, q, c),
            )
            .unwrap();
        }
    }
}

#[test]
fn full_width_rating_projection_preserves_rank_and_aggregate() {
    let mut rows = Vec::new();
    for (id, rating) in [
        (1, Fact::Value(65_536)),
        (2, Fact::Value(u32::MAX)),
        (3, Fact::Undecodable),
        (4, Fact::Unsupported),
        (5, Fact::Missing),
        (6, Fact::Value(65_535)),
    ] {
        let mut g = plybyte_conformance::sample_game();
        g.header.id = GameId(id);
        g.header.white_elo = rating;
        g.header.black_elo = Fact::Missing;
        rows.push(Row {
            header: g.header,
            hits: Vec::new(),
        });
    }
    order_rows(&mut rows, Sort::WhiteEloDescending);
    assert_eq!(
        rows.iter().map(|r| r.header.id.0).collect::<Vec<_>>(),
        vec![2, 1, 6, 3, 4, 5]
    );
    let mut stats = BTreeMap::new();
    accumulate_numeric(
        &mut stats,
        None,
        Fact::Missing,
        [Some(u32::MAX), Some(65_536)],
    );
    assert_eq!(stats[&None].rating_sum, u64::from(u32::MAX) + 65_536);
    assert_eq!(stats[&None].rating_count, 2);
}
