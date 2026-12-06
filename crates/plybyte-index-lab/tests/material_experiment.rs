#![cfg(feature = "experiments")]
use gigachess::{Color, Move};
use plybyte_core::*;
use plybyte_index_lab::{
    advanced::{EarlySummary, MoveNumbering, Work},
    material_experiment::*,
};

fn side(q: i8, r: i8, m: i8) -> SideMaterial {
    SideMaterial {
        queens: Some(Count::exactly(q)),
        rooks: Some(Count::exactly(r)),
        minors: Some(Count::exactly(m)),
        ..Default::default()
    }
}
fn queries() -> Vec<MaterialQuery> {
    let mut qs = vec![
        MaterialQuery::default(),
        MaterialQuery {
            white: side(0, 1, 0),
            black: side(0, 1, 0),
            ..Default::default()
        },
        MaterialQuery {
            white: SideMaterial {
                rooks: Some(Count::exactly(2)),
                ..Default::default()
            },
            black: SideMaterial {
                rooks: Some(Count::exactly(-1)),
                pawns: Some(Count::exactly(1)),
                ..Default::default()
            },
            difference: true,
            ignore_colours: true,
            ..Default::default()
        },
        MaterialQuery {
            white: SideMaterial {
                queens: Some(Count::exactly(0)),
                total: Some(Count::exactly(4)),
                ..Default::default()
            },
            total: true,
            ..Default::default()
        },
        MaterialQuery {
            opposite_bishops: true,
            ..Default::default()
        },
        MaterialQuery {
            even_bishops: true,
            ..Default::default()
        },
        MaterialQuery {
            good_bishop: true,
            bad_bishop: true,
            ..Default::default()
        },
        MaterialQuery {
            symmetric: true,
            both_wings: true,
            ..Default::default()
        },
        MaterialQuery {
            not_symmetric: true,
            one_wing: true,
            ..Default::default()
        },
    ];
    for want in [true, false] {
        for flags in [
            PawnFlags {
                doubled: Some(want),
                ..Default::default()
            },
            PawnFlags {
                passed: Some(want),
                ..Default::default()
            },
            PawnFlags {
                connected: Some(want),
                ..Default::default()
            },
            PawnFlags {
                isolated: Some(want),
                ..Default::default()
            },
            PawnFlags {
                backward: Some(want),
                ..Default::default()
            },
        ] {
            qs.push(MaterialQuery {
                white: SideMaterial {
                    pawn_flags: flags,
                    ..Default::default()
                },
                ignore_colours: true,
                ..Default::default()
            });
        }
    }
    for n in 0..=9 {
        qs.push(MaterialQuery {
            white: SideMaterial {
                pawns: Some(Count::exactly(n)),
                ..Default::default()
            },
            ..Default::default()
        });
    }
    qs
}

#[test]
fn conservative_bounds_and_borrowed_endpoints_match_checked_replay() {
    let c = Cancel::default();
    let mut gs = plybyte_conformance::fixtures::semantic_games().unwrap();
    let pgn=b"[SetUp \"1\"]\n[FEN \"4k3/P7/8/8/8/8/8/4K3 w - - 0 12\"]\n\n12. a8=N Kd7 *\n\n1. e4 (1. d4 d5) a6 2. e5 d5 3. exd6 *\n";
    pgn::read_pgn(&pgn[..], &c, |g| {
        gs.push(g);
        Ok(())
    })
    .unwrap();
    let mut tests = 0;
    for g in gs {
        let (full, early) = EarlySummary::build(&g, &c).unwrap();
        let packed = early.encode_sparse_early(&full, 32).unwrap();
        let bytes: Vec<_> = g
            .line
            .moves
            .iter()
            .flat_map(|n| n.word.to_le_bytes())
            .collect();
        let pawn = plybyte_index_lab::material_experiment::pawn_summary::PawnPossibility::build(
            &g.start, &bytes, &c,
        )
        .unwrap();
        let mut qs = queries();
        qs.push(MaterialQuery::from_board(&g.start.board().unwrap()));
        for q in qs {
            for numbering in [MoveNumbering::Fen, MoveNumbering::Relative] {
                for (last, length) in [(1, 1), (2, 2), (10, 3), (12, 1), (999, 1), (999, 4)] {
                    let m = CompiledMaterial::new(MaterialQuery {
                        numbering,
                        last,
                        length,
                        ..q.clone()
                    })
                    .unwrap();
                    let mut b = g.start.board().unwrap();
                    let first = if numbering == MoveNumbering::Fen {
                        u32::from(b.fullmove_number())
                    } else {
                        1
                    };
                    let black = u32::from(b.turn() == Color::Black);
                    let mut expected = vec![];
                    let mut run = 0u16;
                    for (i, node) in g
                        .line
                        .moves
                        .iter()
                        .map(Some)
                        .chain(std::iter::once(None))
                        .enumerate()
                    {
                        let label = if i == 0 {
                            first
                        } else {
                            first + (i as u32 - 1 + black) / 2
                        };
                        run = if label <= u32::from(last) && m.holds(&b) {
                            run.saturating_add(1)
                        } else {
                            0
                        };
                        if run >= length {
                            expected.push(Hit {
                                game: g.header.id,
                                variation: vec![],
                                ply: i as u32,
                                next: node.map(|n| n.word),
                            });
                        }
                        if let Some(node) = node {
                            let m = Move::from_word(node.word);
                            if m.is_null() {
                                b.make_null_move_hashed().unwrap();
                            } else {
                                assert!(b.legal_moves().contains(&m));
                                b.play(m).unwrap();
                            }
                        }
                    }
                    for occ in [Occurrences::All, Occurrences::FirstPerGame] {
                        let mut got = vec![];
                        m.visit_mainline(
                            (g.header.id, &g.start, &bytes),
                            occ,
                            &c,
                            &mut Work::default(),
                            |h| {
                                got.push(h);
                                Ok(())
                            },
                        )
                        .unwrap();
                        let want = if occ == Occurrences::All {
                            &expected[..]
                        } else {
                            &expected[..expected.len().min(1)]
                        };
                        assert_eq!(got, want, "{:?} {:?}", g.header.id, m.query());
                        let mut old = vec![];
                        m.visit_mainline_uncached(
                            (g.header.id, &g.start, &bytes),
                            occ,
                            &c,
                            &mut Work::default(),
                            |h| {
                                old.push(h);
                                Ok(())
                            },
                        )
                        .unwrap();
                        assert_eq!(old, got);
                    }
                    if !expected.is_empty() {
                        assert!(full.may_match_material(&m));
                        assert!(pawn.possible(m.query()));
                        assert!(
                            EarlySummary::sparse_material_possible(&packed, 32, &m, true).unwrap(),
                            "false negative {:?}",
                            m.query()
                        );
                    }
                    tests += 1;
                }
            }
        }
    }
    assert!(tests > 1000);
}

#[test]
fn combined_mainline_does_not_confuse_independent_and_simultaneous_matches() {
    use plybyte_index_lab::{
        advanced::{parse_fragment, FragmentQuery},
        material_experiment::events::*,
    };
    let c = Cancel::default();
    let mut gs = vec![];
    // White's pawn reaches e4 while all 8 pawns remain. Later it is
    // captured. Each page matches, but never simultaneously.
    pgn::read_pgn(&b"1. e4 d5 2. exd5 Qxd5 *"[..], &c, |g| {
        gs.push(g);
        Ok(())
    })
    .unwrap();
    let g = &gs[0];
    let words: Vec<_> = g
        .line
        .moves
        .iter()
        .flat_map(|n| n.word.to_le_bytes())
        .collect();
    let m = CompiledMaterial::new(MaterialQuery {
        white: SideMaterial {
            pawns: Some(Count::exactly(7)),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let f = FragmentQuery {
        look_for: parse_fragment("Pe4").unwrap(),
        ..Default::default()
    };
    let both = combined_mainline(g.header.id, &g.start, &words, &m, f, 1, &c).unwrap();
    assert_eq!(
        both.material.iter().map(|h| h.ply).collect::<Vec<_>>(),
        vec![4]
    );
    assert_eq!(
        both.position.iter().map(|h| h.ply).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(both.simultaneous.is_empty());
    let mut old = None;
    let mut capture = false;
    visit_mainline_events(&g.start, &words, MoveNumbering::Fen, &c, |e| {
        if let Some(b) = old {
            let delta = placement_delta(&b, e.board);
            if e.ply == 4 {
                assert_eq!(delta.removed[0].count_ones(), 1);
                assert_eq!(delta.added[0], 0);
                capture = true;
            }
        }
        old = Some(*e.board);
        Ok(true)
    })
    .unwrap();
    assert!(capture);
    let stop = Cancel::default();
    assert!(matches!(
        visit_mainline_events(&g.start, &words, MoveNumbering::Fen, &stop, |_| {
            stop.cancel();
            Ok(false)
        }),
        Err(Error::Cancelled)
    ));
}

#[test]
fn standard_first_move_pair_never_changes_material_counts() {
    use gigachess::{Board, Role};
    let base = Board::startpos();
    let counts = |b: &Board| {
        [Color::White, Color::Black]
            .into_iter()
            .flat_map(|color| {
                [
                    Role::Pawn,
                    Role::Knight,
                    Role::Bishop,
                    Role::Rook,
                    Role::Queen,
                    Role::King,
                ]
                .map(|r| b.piece_bb(color, r).count_ones())
            })
            .collect::<Vec<_>>()
    };
    let expected = counts(&base);
    let mut n = 0;
    for m in base
        .legal_moves()
        .iter()
        .copied()
        .chain(std::iter::once(Move::NULL))
    {
        let mut b = base;
        if m.is_null() {
            b.make_null_move_hashed().unwrap();
        } else {
            b.play(m).unwrap();
        }
        assert_eq!(counts(&b), expected);
        for m in b
            .legal_moves()
            .iter()
            .copied()
            .chain(std::iter::once(Move::NULL))
        {
            let mut next = b;
            if m.is_null() {
                next.make_null_move_hashed().unwrap();
            } else {
                next.play(m).unwrap();
            }
            assert_eq!(counts(&next), expected);
            n += 1;
        }
    }
    assert!(n > 400);
}

#[test]
fn borrowed_combined_branch_endpoints_match_independent_walks() {
    use plybyte_index_lab::{
        advanced::{parse_fragment, records::classify_ending, CompiledFragment, FragmentQuery},
        material_experiment::events::*,
    };
    let c = Cancel::default();
    let mut games = vec![];
    pgn::read_pgn(
        &b"1. e4 (1. d4 d5 2. e4 (2. c4 dxc4) dxe4) e5 (1... d5 2. exd5 Qxd5) 2. Nf3 Nc6 *"[..],
        &c,
        |g| {
            games.push(g);
            Ok(())
        },
    )
    .unwrap();
    let g = &games[0];
    fn words(l: &Line) -> Vec<u8> {
        l.moves.iter().flat_map(|n| n.word.to_le_bytes()).collect()
    }
    fn collect(l: &Line, path: &mut Vec<u32>, out: &mut Vec<(Vec<u32>, Vec<u8>)>) {
        for (i, n) in l.moves.iter().enumerate() {
            for (j, a) in n.alternatives.iter().enumerate() {
                path.extend([i as u32, j as u32]);
                out.push((path.clone(), words(a)));
                collect(a, path, out);
                path.truncate(path.len() - 2);
            }
        }
    }
    let main = words(&g.line);
    let mut lines = vec![];
    collect(&g.line, &mut vec![], &mut lines);
    let mut lanes = BranchLanes::default();
    for (path, w) in &lines {
        lanes.insert(path, w).unwrap();
    }
    let m = CompiledMaterial::new(MaterialQuery {
        white: SideMaterial {
            pawns: Some(Count::exactly(7)),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    for length in [1, 2, 3] {
        for last in [1, 2, 40] {
            for scope in [Scope::Mainline, Scope::AllVariations] {
                let p = FragmentQuery {
                    look_for: parse_fragment("Pe4").unwrap(),
                    length,
                    last,
                    scope,
                    ..Default::default()
                };
                let compiled = CompiledFragment::new(p.clone()).unwrap();
                let mut want = vec![];
                compiled
                    .visit_hits(g, Occurrences::All, &c, &mut Work::default(), |h| {
                        want.push(h);
                        Ok(())
                    })
                    .unwrap();
                let (got, end) = combined_borrowed(
                    g.header.id,
                    &g.start,
                    &main,
                    &lanes,
                    &m,
                    &p,
                    &compiled,
                    1,
                    true,
                    &c,
                    &mut Work::default(),
                )
                .unwrap();
                assert_eq!(got.position, want);
                assert!(
                    got.material.is_empty(),
                    "variation-only pawn loss must not satisfy Material"
                );
                assert!(got.simultaneous.is_empty());
                assert_eq!(end, Some(classify_ending(g, &c).unwrap()));
            }
        }
    }
}

#[test]
fn temporal_piece_identity_and_bounded_branch_history() {
    use gigachess::Square;
    use plybyte_index_lab::material_experiment::temporal::*;
    let c = Cancel::default();
    let mut gs = vec![];
    pgn::read_pgn(
        include_bytes!("../../../benchmarks/lmdb-qualification/material-fixture.pgn").as_slice(),
        &c,
        |g| {
            gs.push(g);
            Ok(())
        },
    )
    .unwrap();
    fn walk(b: gigachess::Board, l: &Line, tracks: PieceTracks) {
        let (mut b, mut tracks) = (b, tracks);
        for n in &l.moves {
            for alt in &n.alternatives {
                walk(b, alt, tracks.clone());
            }
            let before = b;
            let m = Move::from_word(n.word);
            let moved = (!m.is_null()).then(|| tracks.at(m.from()).unwrap());
            b.play_fast(m).unwrap();
            let old = tracks.clone();
            tracks.advance(&before, n.word, &b).unwrap();
            if let Some(id) = moved {
                assert!((0..64).any(|s| tracks.at(Square(s)) == Some(id)));
                if m.promotion().is_some() {
                    assert_eq!(tracks.at(m.to()), Some(id));
                }
            } else {
                assert_eq!(old, tracks);
            }
        }
    }
    for g in gs {
        let b = g.start.board().unwrap();
        walk(b, &g.line, PieceTracks::new(&b));
    }
    let mut h = BoundedEvents::new(2, 4).unwrap();
    h.advance(1, true).unwrap();
    h.advance(2, true).unwrap();
    let mut fork = h.clone();
    h.advance(5, false).unwrap();
    assert_eq!(h.eligible().collect::<Vec<_>>(), vec![1, 2]);
    h.advance(6, false).unwrap();
    assert_eq!(h.eligible().collect::<Vec<_>>(), vec![2]);
    fork.advance(3, false).unwrap();
    assert_eq!(fork.eligible().collect::<Vec<_>>(), vec![1]);
    fork.advance(4, true).unwrap();
    assert_eq!(fork.eligible().collect::<Vec<_>>(), vec![1, 2]);
    assert!(fork.advance(3, false).is_err());
}
