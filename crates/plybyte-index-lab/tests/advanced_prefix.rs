#![cfg(feature = "experiments")]
use plybyte_core::*;
use plybyte_index_lab::advanced::*;
fn queries() -> Vec<FragmentQuery> {
    let mut qs = vec![];
    for text in [
        "Pe2",
        "Pe4 pe5 Nf3",
        "Bc4",
        "Na8",
        "Qa8",
        "kg8",
        "Kg1",
        "Kc1",
        "Pd6",
        "Xe4",
        "Ke1",
    ] {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            for numbering in [MoveNumbering::Fen, MoveNumbering::Relative] {
                for (first, last, length) in [(1, 1, 1), (1, 2, 2), (2, 3, 3), (10, 10, 1)] {
                    qs.push(FragmentQuery {
                        look_for: parse_fragment(text).unwrap(),
                        scope,
                        numbering,
                        first,
                        last,
                        length,
                        ..Default::default()
                    });
                }
            }
        }
    }
    qs.push(FragmentQuery {
        exclude: parse_fragment("Xd5 xd5").unwrap(),
        length: 2,
        scope: Scope::AllVariations,
        ..Default::default()
    });
    qs.push(FragmentQuery {
        look_for: parse_fragment("Ke1").unwrap(),
        vertical: true,
        length: 2,
        ..Default::default()
    });
    qs
}
fn games() -> Vec<Game> {
    let mut gs = plybyte_conformance::fixtures::semantic_games().unwrap();
    let pgn=b"[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 b - - 0 10\"]\n\n10... Kd8 11. e4 *\n\n1. e4 e5 2. Nf3 Nf6 *\n";
    pgn::read_pgn(&pgn[..], &Cancel::default(), |mut g| {
        g.header.id = GameId(gs.len() as u64 + 1);
        if g.line.moves.len() == 4 {
            g.line.moves[2].word = gigachess::Move::NULL.word();
        }
        gs.push(g);
        Ok(())
    })
    .unwrap();
    gs
}
#[test]
fn prefix_proofs_match_exact_replay_and_capped_catalog_is_conservative() {
    let c = Cancel::default();
    let gs = games();
    let id = SnapshotId {
        source: [71; 16],
        generation: 1,
    };
    for depth in [0, 1, 2, 4, 8] {
        let mut complete = PrefixCatalog::new(id, depth, 16384).unwrap();
        let mut capped = PrefixCatalog::new(id, depth, 1).unwrap();
        for g in &gs {
            let p = MainlinePrefix::from_game(g, depth).unwrap();
            complete.observe(g.header.id, p.clone(), &c).unwrap();
            capped.observe(g.header.id, p, &c).unwrap();
        }
        assert_eq!(capped.games(), gs.len() as u64);
        assert!(capped.start_groups() <= 1 && capped.prefix_groups() <= 1);
        for q in queries() {
            let fragment = CompiledFragment::new(q.clone()).unwrap();
            let a = complete.resolve(&fragment, &c).unwrap();
            let b = capped.resolve(&fragment, &c).unwrap();
            for g in &gs {
                let expected = fragment.matches(g, &c, &mut Work::default()).unwrap();
                let proof = MainlinePrefix::from_game(g, depth)
                    .unwrap()
                    .classify(&fragment, &c, &mut Work::default())
                    .unwrap();
                if proof != PrefixVerdict::Unresolved {
                    assert_eq!(
                        proof == PrefixVerdict::Match,
                        expected,
                        "{q:?} {:?} depth {depth}",
                        g.header.id
                    );
                }
                for r in [&a, &b] {
                    assert!(
                        !(r.matches.contains(g.header.id.0) && r.rejected.contains(g.header.id.0))
                    );
                    assert!(!r.matches.contains(g.header.id.0) || expected);
                    assert!(!r.rejected.contains(g.header.id.0) || !expected);
                }
            }
        }
    }
}
#[test]
fn prefix_catalog_invalid_inputs_and_cancel() {
    let c = Cancel::default();
    let g = games().remove(0);
    let id = SnapshotId {
        source: [9; 16],
        generation: 2,
    };
    assert!(PrefixCatalog::new(id, 9, 1).is_err());
    assert!(PrefixCatalog::new(id, 0, 0).is_err());
    let mut catalog = PrefixCatalog::new(id, 4, 1).unwrap();
    let p = MainlinePrefix::from_game(&g, 4).unwrap();
    catalog.observe(g.header.id, p.clone(), &c).unwrap();
    assert!(catalog.observe(g.header.id, p, &c).is_err());
    let p = MainlinePrefix::new(&Start::Standard, vec![0; 9], false);
    assert!(p.is_err());
    let q = CompiledFragment::new(FragmentQuery {
        look_for: parse_fragment("Pe2").unwrap(),
        ..Default::default()
    })
    .unwrap();
    c.cancel();
    assert!(matches!(catalog.resolve(&q, &c), Err(Error::Cancelled)));
}

#[test]
fn compact_roundtrip_and_early_window_are_conservative() {
    let c = Cancel::default();
    for g in games() {
        let (summary, early) = EarlySummary::build(&g, &c).unwrap();
        let full = summary.encode();
        assert_eq!(full, FragmentSummary::build(&g, &c).unwrap().encode());
        let packed = summary.encode_compact();
        assert_eq!(
            full,
            FragmentSummary::decode_compact(&packed).unwrap().encode()
        );
        assert!(FragmentSummary::decode_compact(&packed[..packed.len() - 1]).is_err());
        let mut extra = packed.clone();
        extra.push(0);
        assert!(FragmentSummary::decode_compact(&extra).is_err());
        let sparse = summary.encode_sparse();
        assert_eq!(
            full,
            FragmentSummary::decode_sparse(&sparse).unwrap().encode()
        );
        assert!(FragmentSummary::decode_sparse(&sparse[..sparse.len() - 1]).is_err());
        let mut bad = sparse.clone();
        bad[97] |= 0x80;
        assert!(FragmentSummary::decode_sparse(&bad).is_err());
        let early = EarlySummary::decode(&early.encode()).unwrap();
        assert!(EarlySummary::decode(&[0; 98]).is_err());
        for q in queries() {
            let f = CompiledFragment::new(q).unwrap();
            let yes = f.matches(&g, &c, &mut Work::default()).unwrap();
            let masks = FragmentSummary::may_match_masks(&full[..192], &f).unwrap();
            let ever = FragmentSummary::may_match_ever(&full[..96], &f).unwrap();
            assert_eq!(masks, summary.may_match(&f));
            assert_eq!(
                masks,
                FragmentSummary::may_match_compact_verified(&packed, &f).unwrap()
            );
            assert_eq!(
                masks,
                FragmentSummary::may_match_sparse_verified(&sparse, &f).unwrap()
            );
            assert!(!masks || ever);
            assert!(!yes || (masks && early.may_match(&f).unwrap_or(true)));
        }
    }
}

#[test]
fn bounded_early_subsets_and_first_hit_agree_with_canonical_tree() {
    let c = Cancel::default();
    for g in games() {
        let (full, early) = EarlySummary::build(&g, &c).unwrap();
        for cap in [16, 32, 64, 98] {
            let packed = early.encode_sparse_early(&full, cap).unwrap();
            let (decoded, extension) = EarlySummary::decode_sparse_early(&packed, cap).unwrap();
            assert_eq!(decoded.encode(), full.encode());
            assert!(packed.len() <= full.encode_sparse().len() + cap);
            if let Some(e) = &extension {
                assert_eq!(e.encode(), early.encode());
            }
            for query in queries() {
                let f = CompiledFragment::new(query).unwrap();
                let mut hits = vec![];
                f.visit_hits(
                    &g,
                    Occurrences::FirstPerGame,
                    &c,
                    &mut Work::default(),
                    |h| {
                        hits.push(h);
                        Ok(())
                    },
                )
                .unwrap();
                assert!(
                    hits.is_empty()
                        || decoded.may_match(&f)
                            && extension
                                .as_ref()
                                .and_then(|e| e.may_match(&f))
                                .unwrap_or(true)
                );
                for plies in [0, 1, 2, 4, 8] {
                    let prefix = MainlinePrefix::from_game(&g, plies).unwrap();
                    match prefix
                        .first_hit(g.header.id, &f, &c, &mut Work::default())
                        .unwrap()
                    {
                        PrefixFirst::Hit(h) => assert_eq!(hits, vec![h]),
                        PrefixFirst::NoMatch => assert!(hits.is_empty()),
                        PrefixFirst::Unresolved => {}
                    }
                }
            }
        }
    }
}

#[test]
fn borrowed_moves_match_canonical_occurrences_and_lazy_early_masks() {
    let c = Cancel::default();
    for g in games() {
        let bytes: Vec<_> = g
            .line
            .moves
            .iter()
            .flat_map(|n| n.word.to_le_bytes())
            .collect();
        let (full, early) = EarlySummary::build(&g, &c).unwrap();
        for q in queries() {
            let f = CompiledFragment::new(q.clone()).unwrap();
            for cap in [16, 32, 64, 98] {
                let packed = early.encode_sparse_early(&full, cap).unwrap();
                let (full, e) = EarlySummary::decode_sparse_early(&packed, cap).unwrap();
                assert_eq!(
                    EarlySummary::sparse_early_may_match(&packed, cap, &f).unwrap(),
                    full.may_match(&f) && e.as_ref().and_then(|v| v.may_match(&f)).unwrap_or(true)
                );
            }
            if q.scope != Scope::Mainline {
                continue;
            }
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                let mut old = vec![];
                let mut new = vec![];
                let mut a = Work::default();
                let mut b = Work::default();
                f.visit_hits(&g, occ, &c, &mut a, |h| {
                    old.push(h);
                    Ok(())
                })
                .unwrap();
                f.visit_mainline_bytes((g.header.id, &g.start, &bytes), occ, &c, &mut b, |h| {
                    new.push(h);
                    Ok(())
                })
                .unwrap();
                assert_eq!(new, old, "{:?} {:?}", g.header.id, q);
                let mut optimized = vec![];
                let mut opt = Work::default();
                f.visit_validated_mainline_bytes(
                    (g.header.id, &g.start, &bytes),
                    occ,
                    &c,
                    &mut opt,
                    |h| {
                        optimized.push(h);
                        Ok(())
                    },
                )
                .unwrap();
                assert_eq!(optimized, old, "validated {:?} {:?}", g.header.id, q);
                assert!(opt.predicate_checks <= opt.positions_tested);
                assert!(opt.moves_replayed <= a.moves_replayed);
                assert_eq!(a, b);
            }
        }
    }
}

#[test]
fn terminal_codes_follow_actual_board_not_result_tags() {
    use plybyte_index_lab::advanced::records::{classify_ending, Ending};
    let c = Cancel::default();
    let mut cases = vec![];
    let pgn=b"[Result \"0-1\"]\n\n1. f3 e5 2. g4 Qh4# 0-1\n\n[SetUp \"1\"]\n[FEN \"7k/5Q2/6K1/8/8/8/8/8 b - - 0 1\"]\n\n*\n\n[SetUp \"1\"]\n[FEN \"4k3/4R3/8/8/8/8/8/4K3 b - - 0 1\"]\n\n*\n\n1. e4 *\n";
    pgn::read_pgn(&pgn[..], &c, |g| {
        cases.push(g);
        Ok(())
    })
    .unwrap();
    assert_eq!(cases.len(), 4);
    for (mut g, expected) in cases.into_iter().zip([
        Ending::Mate,
        Ending::Stalemate,
        Ending::Check,
        Ending::Other,
    ]) {
        g.header.result = GameResult::Draw;
        assert_eq!(classify_ending(&g, &c).unwrap(), expected);
    }
    let f = CompiledFragment::new(FragmentQuery {
        look_for: parse_fragment("Pe4").unwrap(),
        ..Default::default()
    })
    .unwrap();
    assert!(f
        .visit_mainline_bytes(
            (GameId(1), &Start::Standard, &[0]),
            Occurrences::All,
            &c,
            &mut Work::default(),
            |_| Ok(())
        )
        .is_err());
}

#[test]
fn borrowed_material_and_pawn_patterns_preserve_exact_hits() {
    use plybyte_index_lab::{MaterialRange, Pattern};
    let c = Cancel::default();
    let mut qs = vec![
        Pattern::default(),
        Pattern {
            turn: Some(0),
            ..Default::default()
        },
        Pattern {
            turn: Some(1),
            ..Default::default()
        },
    ];
    for color in 0..2 {
        for role in 0..6 {
            for (min, max) in [(0, 0), (1, 1), (2, 8), (8, 64)] {
                qs.push(Pattern {
                    material: vec![MaterialRange {
                        color,
                        role,
                        min,
                        max,
                    }],
                    ..Default::default()
                });
            }
        }
        for pawns in [
            0,
            0x000000000000ff00,
            0x00ff000000000000,
            0x000000001000ef00,
        ] {
            let mut p = Pattern::default();
            p.pawns[color as usize] = Some(pawns);
            qs.push(p);
        }
    }
    for g in games() {
        let bytes: Vec<_> = g
            .line
            .moves
            .iter()
            .flat_map(|n| n.word.to_le_bytes())
            .collect();
        for q in &qs {
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                let mut a = vec![];
                let mut b = vec![];
                let mut wa = Work::default();
                let mut wb = Work::default();
                q.visit_hits(&g, Scope::Mainline, occ, &c, &mut wa, |h| {
                    a.push(h);
                    Ok(())
                })
                .unwrap();
                q.visit_mainline_bytes((g.header.id, &g.start, &bytes), occ, &c, &mut wb, |h| {
                    b.push(h);
                    Ok(())
                })
                .unwrap();
                assert_eq!(a, b, "game {:?}, {q:?}", g.header.id);
                assert_eq!(wa, wb);
            }
        }
    }
    assert!(Pattern::default()
        .visit_mainline_bytes(
            (GameId(1), &Start::Standard, &[1]),
            Occurrences::All,
            &c,
            &mut Work::default(),
            |_| Ok(())
        )
        .is_err());
}

#[test]
fn validated_mainline_reuses_predicates_and_prunes_false_suffixes() {
    let c = Cancel::default();
    let mut gs = games();
    let pgn=b"1. e4 e5 2. Bb5 Nf6 3. Ba4 Ng8 4. Nf3 Nf6 5. Ng1 Ng8 6. Nf3 Nf6 7. Ng1 Ng8 8. Nf3 Nf6 9. Ng1 Ng8 10. Nf3 Nf6 *";
    pgn::read_pgn(&pgn[..], &c, |g| {
        gs.push(g);
        Ok(())
    })
    .unwrap();
    let mut avoided = 0;
    let mut checks_saved = 0;
    for g in gs {
        let bytes: Vec<u8> = g
            .line
            .moves
            .iter()
            .flat_map(|n| n.word.to_le_bytes())
            .collect();
        for (look, or, exclude) in [
            ("Bb5", "", ""),
            ("Kg1", "", ""),
            ("Pd6", "", ""),
            ("", "Xe4 xe5", "Kd1"),
            ("", "", "Xd5 xd5"),
            ("Ke1", "Qa8", "pe4"),
        ] {
            for (h, v) in [(false, false), (true, false), (false, true), (true, true)] {
                for (first, last, length) in
                    [(1, 40, 1), (1, 40, 3), (2, 10, 2), (10, 10, 3), (20, 20, 1)]
                {
                    for numbering in [MoveNumbering::Fen, MoveNumbering::Relative] {
                        let q = CompiledFragment::new(FragmentQuery {
                            look_for: parse_fragment(look).unwrap(),
                            either: parse_fragment(or).unwrap(),
                            exclude: parse_fragment(exclude).unwrap(),
                            horizontal: h,
                            vertical: v,
                            first,
                            last,
                            length,
                            numbering,
                            ..Default::default()
                        })
                        .unwrap();
                        for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                            let (mut a, mut b) = (vec![], vec![]);
                            let (mut wa, mut wb) = (Work::default(), Work::default());
                            q.visit_mainline_bytes(
                                (g.header.id, &g.start, &bytes),
                                occ,
                                &c,
                                &mut wa,
                                |h| {
                                    a.push(h);
                                    Ok(())
                                },
                            )
                            .unwrap();
                            q.visit_validated_mainline_bytes(
                                (g.header.id, &g.start, &bytes),
                                occ,
                                &c,
                                &mut wb,
                                |h| {
                                    b.push(h);
                                    Ok(())
                                },
                            )
                            .unwrap();
                            assert_eq!(
                                a, b,
                                "{:?} {look} {or} {exclude} {h} {v} {first} {last} {length}",
                                g.header.id
                            );
                            assert!(wb.moves_replayed <= wa.moves_replayed);
                            assert!(wb.predicate_checks <= wa.predicate_checks);
                            avoided += wb.moves_avoided;
                            checks_saved += wa.predicate_checks - wb.predicate_checks;
                        }
                    }
                }
            }
        }
    }
    assert!(avoided > 0 && checks_saved > 0);
}

#[test]
fn validated_variations_and_branchless_replay_match_checked_tree() {
    let c = Cancel::default();
    let mut gs = games();
    let pgn = b"1. e4 (1. d4 d5 (1... Nf6 2. c4) 2. c4) e5 2. Nf3 (2. Bc4 Nf6 3. d3) Nc6 3. Bb5 *";
    pgn::read_pgn(&pgn[..], &c, |g| {
        gs.push(g);
        Ok(())
    })
    .unwrap();
    let mut checks = 0;
    for g in gs {
        let branchless = g.line.moves.iter().all(|n| n.alternatives.is_empty());
        let words: Vec<_> = g
            .line
            .moves
            .iter()
            .flat_map(|n| n.word.to_le_bytes())
            .collect();
        for mut q in queries() {
            q.scope = Scope::AllVariations;
            for (horizontal, vertical) in [(false, false), (true, true)] {
                q.horizontal = horizontal;
                q.vertical = vertical;
                let f = CompiledFragment::new(q.clone()).unwrap();
                for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                    let (mut a, mut b) = (vec![], vec![]);
                    let (mut wa, mut wb) = (Work::default(), Work::default());
                    f.visit_hits(&g, occ, &c, &mut wa, |h| {
                        a.push(h);
                        Ok(())
                    })
                    .unwrap();
                    f.visit_validated_line_hits(
                        (g.header.id, &g.start, &g.line),
                        occ,
                        &c,
                        &mut wb,
                        |h| {
                            b.push(h);
                            Ok(())
                        },
                    )
                    .unwrap();
                    assert_eq!(a, b, "tree {:?} {q:?}", g.header.id);
                    assert_eq!(wa, wb);
                    if branchless {
                        let mut direct = vec![];
                        f.visit_validated_branchless_bytes(
                            (g.header.id, &g.start, &words),
                            occ,
                            &c,
                            &mut Work::default(),
                            |h| {
                                direct.push(h);
                                Ok(())
                            },
                        )
                        .unwrap();
                        assert_eq!(a, direct, "branchless {:?} {q:?}", g.header.id);
                    }
                    checks += 1;
                }
            }
        }
    }
    assert!(checks > 1000);
}
