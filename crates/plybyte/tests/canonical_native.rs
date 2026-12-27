#![cfg(feature = "native")]
use plybyte::*;
use std::{io::Cursor as Input, path::PathBuf};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scratch() -> Scratch {
    let p = std::env::temp_dir().join(format!(
        "plybyte-preview-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&p).unwrap();
    Scratch(p)
}
fn opts() -> NativeOptions {
    NativeOptions {
        map_bytes: 64 * 1024 * 1024,
        ..Default::default()
    }
}
const PGN: &str = r#"[Event "Test"]
[Site "Site"]
[Date "2024.01.??"]
[White "Alpha"]
[Black "Beta"]
[Result "*"]

1. e4 {main comment} (1. d4 d5 {variation comment}) e5 2. Nf3 Nc6 *

[Event "Other"]
[White "Gamma"]
[Black "Beta"]
[Result "*"]

1. d4 d5 2. c4 *
"#;
#[test]
fn canonical_session_identity_capabilities_and_scoped_cancellation() {
    use chessdb::query as q;
    use q::{Capabilities, QueryPages, QuerySession, QueryWitnesses};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("session.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    db.read(&c, |s| {
        fn canonical_snapshot(session: &impl QuerySession) -> chessdb::query::Snapshot {
            session.snapshot()
        }
        let shared_id: chessdb::GameId = GameId(1);
        let native_id: GameId = shared_id;
        assert_eq!(native_id, shared_id);
        assert_eq!(canonical_snapshot(s), s.id());
        assert!(QueryPages::capabilities(s).projection(q::Projection::Ids));
        assert!(!QueryPages::capabilities(s).projection(q::Projection::AllWitnesses));
        assert!(QueryWitnesses::witness_capabilities(s).projection(q::Projection::AllWitnesses));

        let query = q::Query::new(q::Expr::True);
        let req = q::PageRequest::new(10).unwrap().with_total();
        let page = QueryPages::page(s, &query, &req, q::Cancellation::default())?;
        assert_eq!(page.ids, vec![GameId(1), GameId(2)]);
        assert_eq!(page.exact_total, Some(2));

        // The closure starts reporting cancellation after preflight, not
        // just before the operation. Native scans must keep polling it.
        let checks = AtomicUsize::new(0);
        let cancelled = || checks.fetch_add(1, Ordering::Relaxed) >= 2;
        assert!(matches!(
            QueryPages::page(s, &query, &req, q::Cancellation(Some(&cancelled))),
            Err(Error::Cancelled)
        ));
        assert!(checks.load(Ordering::Relaxed) > 2);

        let window = q::Window::new(
            1,
            40,
            1,
            MoveNumbering::Fen,
            q::VariationScope::AllVariations,
        )
        .unwrap();
        let atom = q::BoardAtom::Fragment(q::FragmentCondition::new(
            chessdb::parse::parse_fragment("Pe4").unwrap(),
        ));
        let witnesses = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(q::Expr::atom(atom), window).unwrap(),
        )))
        .with_projection(q::Projection::AllWitnesses);
        assert!(matches!(
            QueryPages::page(s, &witnesses, &req, q::Cancellation::default()),
            Err(Error::Unsupported(_))
        ));
        let evidence =
            QueryWitnesses::record_witnesses(s, shared_id, &witnesses, q::Cancellation::default())?
                .unwrap();
        assert!(!evidence.is_empty());
        let checks = AtomicUsize::new(0);
        let cancelled = || checks.fetch_add(1, Ordering::Relaxed) >= 2;
        assert!(matches!(
            QueryWitnesses::record_witnesses(
                s,
                shared_id,
                &witnesses,
                q::Cancellation(Some(&cancelled))
            ),
            Err(Error::Cancelled)
        ));
        assert!(checks.load(Ordering::Relaxed) > 2);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn canonical_metadata_pairs_eco_and_stored_name_parts() {
    use chessdb::{annotation as ann, query as q};
    use q::{Expr, MetadataAtom as M, RecordAtom as R};
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("portable-metadata.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let (mut a, mut b) = db
        .read(&c, |s| Ok((s.record(GameId(1))?, s.record(GameId(2))?)))
        .unwrap();
    a.game.header.white_elo = Fact::Value(2399);
    a.game.header.black_elo = Fact::Value(2401);
    a.game.header.eco = Some("B20".into());
    a.attributes.eco = chessdb::metadata::Fact::Value(chessdb::metadata::EcoCode {
        code: 120,
        extension: Some(q::EcoExtension {
            scheme: q::EcoScheme::ChessBase,
            subdivision: 3,
        }),
    });
    a.attributes
        .additional
        .get_or_insert_with(Default::default)
        .counts[1] = Fact::Value(chessdb::metadata::ReportedCount {
        value: 2,
        unit: q::CountUnit::FullMoves,
        precision: chessdb::metadata::CountPrecision::Exact,
    });
    a.attributes.names[0].last = Some("González".into());
    a.attributes.names[0].first = Some("Ana".into());
    b.game.header.white_elo = Fact::Missing;
    // A supported-but-absent reported count is distinct from an unsupported
    // source fact. The latter must return an error, not select by negation.
    b.attributes
        .additional
        .get_or_insert_with(Default::default)
        .counts[1] = Fact::Missing;
    b.game.header.black_elo = Fact::Value(4800);
    b.game.header.eco = Some("B20".into());
    b.attributes.eco = chessdb::metadata::Fact::Missing;
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::ReplaceRecord(a), Mutation::ReplaceRecord(b)],
        &c,
    )
    .unwrap();
    let meta = |m| Expr::atom(R::Metadata(m));
    let mean = meta(M::RatingPair {
        relation: q::RatingRelation::Mean,
        range: q::Range::new(2400, 2400),
    });
    let gap = meta(M::RatingPair {
        relation: q::RatingRelation::WhiteMinusBlack,
        range: q::Range::new(-2, -2),
    });
    let absolute = meta(M::RatingPair {
        relation: q::RatingRelation::AbsoluteDifference,
        range: q::Range::new(2, 2),
    });
    let eco = |lo: Option<u8>, hi: Option<u8>| {
        meta(M::EcoRange(q::EcoRange {
            from: q::EcoCode {
                code: 120,
                extension: lo.map(|subdivision| q::EcoExtension {
                    scheme: q::EcoScheme::ChessBase,
                    subdivision,
                }),
            },
            to: q::EcoCode {
                code: 120,
                extension: hi.map(|subdivision| q::EcoExtension {
                    scheme: q::EcoScheme::ChessBase,
                    subdivision,
                }),
            },
        }))
    };
    let last = meta(M::Text {
        field: q::TextField::WhiteLastName,
        mode: chessdb::text::TextMatch::Exact,
        value: "GONZALEZ".into(),
    });
    let first = meta(M::Text {
        field: q::TextField::WhiteFirstName,
        mode: chessdb::text::TextMatch::Exact,
        value: "ANA".into(),
    });
    let reported = meta(M::ReportedCount {
        unit: q::CountUnit::FullMoves,
        min: Some(2),
        max: Some(2),
    });
    let plies = meta(M::Number {
        field: q::NumberField::MainlinePlies,
        min: Some(4),
        max: Some(4),
    });
    let note = Expr::atom(R::Annotation(ann::Predicate::new(
        ann::Scope::Any,
        ann::Criterion::Any,
    )));
    db.read(&c, |s| {
        let eval = |e| {
            Ok::<_, Error>(
                s.shared_query_page(&q::Query::new(e), &q::PageRequest::new(10).unwrap())?
                    .ids,
            )
        };
        for expr in [
            mean.clone(),
            gap,
            absolute,
            last.and(first),
            reported.and(plies),
            eco(Some(3), Some(3)),
            eco(Some(3), Some(3)).and(note),
        ] {
            assert_eq!(eval(expr)?, vec![GameId(1)]);
        }
        assert_eq!(eval(eco(None, None))?, vec![GameId(1), GameId(2)]);
        assert!(eval(eco(Some(3), Some(3)).negate())?.is_empty());
        assert!(eval(mean.negate())?.is_empty());
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_native_metadata_pages_and_borrowed_access() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-metadata.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    // Set a genuine missing Site rather than relying on PGN defaults.
    let sid = db.snapshot_id().unwrap();
    let mut record = db.read(&c, |s| s.record(GameId(2))).unwrap();
    record.game.header.site.name = None;
    record.game.header.event.name = Some("Site".into());
    db.commit(sid, vec![Mutation::ReplaceRecord(record)], &c)
        .unwrap();
    let text = |field, value: &str| {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field,
            mode: chessdb::text::TextMatch::Exact,
            value: value.into(),
        }))
    };
    let event = text(q::TextField::Event, "Site");
    let site = text(q::TextField::Site, "Site");
    let missing = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Missing(
        q::Field::Text(q::TextField::Site),
    )));
    let first = db
        .read(&c, |s| {
            let request = q::PageRequest::new(1).unwrap().with_total();
            let query = q::Query::new(event.clone().or(site.clone()));
            let first = s.shared_query_page(&query, &request)?;
            assert_eq!(first.ids, vec![chessdb::GameId(1)]);
            assert_eq!(first.exact_total, Some(2));
            let next = first.next.clone().unwrap();
            let second = s.shared_query_page(
                &query,
                &q::PageRequest::new(1)
                    .unwrap()
                    .after(next.clone())
                    .with_total(),
            )?;
            assert_eq!(second.ids, vec![chessdb::GameId(2)]);
            assert_eq!(second.exact_total, Some(2));
            assert!(second.next.is_none());
            assert!(matches!(
                s.shared_query_page(
                    &q::Query::new(q::Expr::True),
                    &q::PageRequest::new(1).unwrap().after(next.clone())
                ),
                Err(Error::CursorQueryMismatch)
            ));
            // A single selected native dictionary field must have identical
            // membership, count, and cursor order to the generic expression.
            for atom in [event.clone(), site.clone()] {
                let direct = q::Query::new(atom.clone());
                let generic = q::Query::new(q::Expr::All(vec![atom, q::Expr::True]));
                let p = s.shared_query_page(&direct, &request)?;
                let other = s.shared_query_page(&generic, &request)?;
                assert_eq!(p.ids, other.ids);
                assert_eq!(p.exact_total, other.exact_total);
                assert_eq!(p.next.is_some(), other.next.is_some());
                assert_eq!(
                    s.shared_query_page(&direct, &q::PageRequest::count_only())?
                        .exact_total,
                    p.exact_total
                );
            }
            let find = q::Query::new(event.clone().and(missing));
            assert_eq!(
                s.shared_query_page(&find, &request)?.ids,
                vec![chessdb::GameId(2)]
            );
            let no = q::Query::new(site.clone().negate());
            assert!(s.shared_query_page(&no, &request)?.ids.is_empty());
            let header = BorrowedHeader::borrowed_header(s, chessdb::GameId(1))?;
            assert_eq!(
                q::MetadataView::text(&header, q::TextField::Event),
                q::Fact::Value("Test")
            );
            assert_eq!(
                q::MetadataView::text(&header, q::TextField::Site),
                q::Fact::Value("Site")
            );
            let mut scratch = ();
            {
                let record =
                    BorrowedMainline::borrowed_mainline(s, chessdb::GameId(1), &mut scratch)?;
                assert_eq!(
                    record.moves().collect::<Vec<_>>(),
                    s.mainline(GameId(1))?.moves().collect::<Vec<_>>()
                );
            }
            let mut variants = 0;
            BorrowedVariations::visit_variations(
                s,
                chessdb::GameId(1),
                &mut scratch,
                |path, line| {
                    assert_eq!(path, &[0, 0]);
                    assert_eq!(line.moves().count(), 2);
                    variants += 1;
                    Ok::<_, std::convert::Infallible>(())
                },
            )
            .unwrap();

            #[derive(Debug, PartialEq, Eq)]
            struct Destination(u32);
            let mut callbacks = 0;
            let failure = BorrowedVariations::visit_variations(
                s,
                chessdb::GameId(1),
                &mut scratch,
                |_, _| {
                    callbacks += 1;
                    Err(Destination(17))
                },
            );
            assert_eq!(callbacks, 1);
            assert!(matches!(
                failure,
                Err(chessdb::read::VisitError::Visitor(Destination(17)))
            ));
            let failure = BorrowedVariations::visit_variations(
                s,
                chessdb::GameId(u64::MAX),
                &mut scratch,
                |_, _| Ok::<_, Destination>(()),
            );
            assert!(matches!(
                failure,
                Err(chessdb::read::VisitError::Driver(Error::NotFound))
            ));
            assert_eq!(variants, 1);
            Ok(next)
        })
        .unwrap();
    let sid = db.snapshot_id().unwrap();
    db.commit(sid, vec![Mutation::Delete(GameId(2))], &c)
        .unwrap();
    db.read(&c, |s| {
        let query = q::Query::new(event.or(site));
        assert_eq!(
            s.shared_query_page(&query, &q::PageRequest::new(1).unwrap().after(first)),
            Err(Error::StaleCursor)
        );
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_query_native_mainline_independent_and_simultaneous() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-replay.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Independent"]
[Result "*"]

1. e4 d5 2. exd5 Qxd5 *

[Event "Independent longer"]
[Result "*"]

1. e4 d5 2. exd5 Qxd5 3. c4 Qd8 *

[Event "No capture"]
[Result "*"]

1. e4 e5 *
"#;
    db.import_pgn(Input::new(pgn), 3, &c).unwrap();
    let w = q::Window::new(
        1,
        40,
        1,
        MoveNumbering::Relative,
        q::VariationScope::Mainline,
    )
    .unwrap();
    let e4 = q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
        chessdb::parse::parse_fragment("Pe4").unwrap(),
    )));
    let seven = q::Expr::atom(q::BoardAtom::RoleCount {
        color: gigachess::Color::White,
        role: gigachess::Role::Pawn,
        min: 7,
        max: 7,
    })
    .and(q::Expr::atom(q::BoardAtom::RoleCount {
        color: gigachess::Color::Black,
        role: gigachess::Role::Pawn,
        min: 7,
        max: 7,
    }));
    let exists = |expr| {
        q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(expr, w).unwrap(),
        ))
    };
    let independent = q::Query::new(exists(e4.clone()).and(exists(seven.clone())));
    let simultaneous = q::Query::new(exists(e4.and(seven.clone())));
    let absence = q::Query::new(exists(seven.clone()).negate());
    db.read(&c, |s| {
        let req = q::PageRequest::new(10).unwrap().with_total();
        let ids = |query: &q::Query| {
            s.shared_query_page(query, &req)
                .map(|p| p.ids.iter().map(|id| id.0).collect::<Vec<_>>())
        };
        assert_eq!(ids(&independent)?, vec![1, 2]);
        assert!(ids(&simultaneous)?.is_empty());
        assert_eq!(ids(&absence)?, vec![3]);
        let projected = independent
            .clone()
            .with_projection(q::Projection::FirstWitnessPerClause);
        let hits = s.shared_record_witnesses(GameId(1), &projected)?.unwrap();
        assert_eq!(
            hits.iter().map(|h| (h.clause, h.ply)).collect::<Vec<_>>(),
            vec![(0, 1), (1, 4)]
        );
        assert!(hits.iter().all(|h| h.borrowed().well_formed()));
        assert!(s
            .shared_record_witnesses(GameId(1), &simultaneous)?
            .is_none());
        assert_eq!(
            s.shared_record_witnesses(GameId(3), &absence)?,
            Some(vec![])
        );
        let variant = q::Window::new(
            1,
            40,
            1,
            MoveNumbering::Relative,
            q::VariationScope::AllVariations,
        )
        .unwrap();
        let unsupported = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(seven, variant).unwrap(),
        )));
        assert_eq!(ids(&unsupported)?, vec![1, 2]);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_query_native_variations_preserve_paths_and_persistence() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-variation.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let query = |piece, scope, length| {
        let w = q::Window::new(1, 40, length, MoveNumbering::Relative, scope).unwrap();
        q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
                    chessdb::parse::parse_fragment(piece).unwrap(),
                ))),
                w,
            )
            .unwrap(),
        )))
    };
    db.read(&c, |s| {
        let main = query("Pd4", q::VariationScope::Mainline, 2);
        let all = query("Pd4", q::VariationScope::AllVariations, 2);
        let req = q::PageRequest::new(10).unwrap().with_total();
        assert_eq!(
            s.shared_query_page(&main, &req)?.ids,
            vec![chessdb::GameId(2)]
        );
        assert_eq!(
            s.shared_query_page(&all, &req)?.ids,
            vec![chessdb::GameId(1), chessdb::GameId(2)]
        );
        let all = all.with_projection(q::Projection::AllWitnesses);
        let hits = s.shared_record_witnesses(GameId(1), &all)?.unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (
                &hits[0].variation,
                hits[0].ply,
                hits[0].start_ply,
                hits[0].next
            ),
            (&vec![0, 0], 2, 1, None)
        );
        let root_query = query("Pe2", q::VariationScope::AllVariations, 1)
            .with_projection(q::Projection::AllWitnesses);
        let hits = s.shared_record_witnesses(GameId(1), &root_query)?.unwrap();
        assert_eq!(
            hits.iter()
                .map(|h| (h.variation.clone(), h.ply))
                .collect::<Vec<_>>(),
            vec![
                (vec![], 0),
                (vec![0, 0], 0),
                (vec![0, 0], 1),
                (vec![0, 0], 2)
            ]
        );
        let first = root_query.with_projection(q::Projection::FirstWitnessPerClause);
        let hits = s.shared_record_witnesses(GameId(1), &first)?.unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].variation.is_empty());
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_exact_and_terminal_native_replay() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-exact-terminal.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Mate"]
[Result "0-1"]

1. f3 e5 2. g4 Qh4# 0-1

[Event "Quiet"]
[Result "*"]

1. e4 e5 *
"#;
    db.import_pgn(Input::new(pgn), 2, &c).unwrap();
    let initial = q::ExactPosition::from_board(&gigachess::Board::startpos());
    let w = q::Window::new(
        1,
        1,
        1,
        MoveNumbering::Relative,
        q::VariationScope::Mainline,
    )
    .unwrap();
    let exact = q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(q::Expr::atom(q::BoardAtom::Exact(initial)), w).unwrap(),
    ));
    let mate = q::Expr::atom(q::RecordAtom::Terminal(chessdb::metadata::Ending::Mate));
    db.read(&c, |s| {
        let req = q::PageRequest::new(10).unwrap().with_total();
        let ids = |expr| {
            s.shared_query_page(&q::Query::new(expr), &req)
                .map(|p| p.ids.iter().map(|i| i.0).collect::<Vec<_>>())
        };
        assert_eq!(ids(exact.clone())?, vec![1, 2]);
        assert_eq!(ids(exact.clone().and(mate.clone()))?, vec![1]);
        assert_eq!(ids(exact.and(mate.negate()))?, vec![2]);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_measured_resume_and_header_decision() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-measured.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    db.read(&c, |s| {
        let all = q::Query::new(q::Expr::True);
        let first = s.shared_query_page_measured(&all, &q::PageRequest::new(1).unwrap())?;
        assert_eq!(first.diagnostics.eligible_headers, 2);
        let req = q::PageRequest::new(1)
            .unwrap()
            .after(first.page.next.unwrap());
        let second = s.shared_query_page_measured(&all, &req)?;
        assert_eq!(second.page.ids, vec![chessdb::GameId(2)]);
        assert!(second.diagnostics.resumed_id_scan);
        assert_eq!(second.diagnostics.eligible_headers, 1);
        let counted = s.shared_query_page_measured(&all, &req.with_total())?;
        assert!(!counted.diagnostics.resumed_id_scan);
        assert_eq!(counted.page.exact_total, Some(2));
        let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field: q::TextField::Event,
            mode: chessdb::text::TextMatch::Exact,
            value: "never matches".into(),
        }));
        let mate = q::Expr::atom(q::RecordAtom::Terminal(chessdb::metadata::Ending::Mate));
        let measured = s.shared_query_page_measured(
            &q::Query::new(event.and(mate)),
            &q::PageRequest::new(10).unwrap().with_total(),
        )?;
        assert_eq!(measured.page.exact_total, Some(0));
        assert_eq!(measured.diagnostics.header_rejected, 2);
        assert_eq!(measured.diagnostics.replayed_records, 0);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_opening_explorer_first_mainline_terminal_and_ranked_snapshot() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-explorer.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Repeated"]
[Date "2024.01.??"]
[WhiteElo "2100"]
[BlackElo "2000"]
[Result "1-0"]

1. Nf3 (1. e4 e5) Nf6 2. Ng1 Ng8 3. e4 1-0

[Event "Quiet"]
[Date "2024.02.??"]
[WhiteElo "2200"]
[Result "1/2-1/2"]

1. e4 e5 1/2-1/2

[Event "Terminal"]
[Date "2024.03.??"]
[BlackElo "2300"]
[Result "*"]

*
"#;
    db.import_pgn(Input::new(pgn), 3, &c).unwrap();
    let board = gigachess::Board::startpos();
    let target = q::ExactPosition::from_board(&board);
    let query = q::Query::new(q::Expr::True).with_sort(q::Sort::WhiteEloDescending);
    let req = q::PageRequest::new(1).unwrap().with_total();
    let cursor = db
        .read(&c, |s| {
            let page = s.shared_opening_page(&query, &target, &req)?;
            assert_eq!(page.total, 3);
            assert_eq!(page.page.ids, vec![chessdb::GameId(2)]);
            assert_eq!(page.rows.len(), 1);
            assert_eq!(page.rows[0].id, chessdb::GameId(2));
            assert_eq!(page.rows[0].ply, 0);

            assert_eq!(page.page.exact_total, Some(3));
            let statistics = s.shared_opening_statistics(&query, &target)?;
            assert_eq!(statistics.total, page.total);
            assert_eq!(s.shared_opening_count(&query, &target)?, page.total);
            assert_eq!(s.shared_query_count(&query)?, 3);
            let counted = s.shared_query_page(&query, &q::PageRequest::count_only())?;
            assert!(counted.ids.is_empty());
            assert!(counted.next.is_none());
            assert_eq!(counted.exact_total, Some(3));

            assert_eq!(statistics.continuations, page.continuations);
            assert!(statistics.matches(
                page.snapshot,
                &query.clone().with_sort(q::Sort::DateDescending),
                &target
            ));
            let rows = s.shared_opening_rows(&query, &target, &req)?;
            assert_eq!(rows.rows, page.rows);
            assert_eq!(rows.page, page.page);
            let id_query = query.clone().with_sort(q::Sort::Id);
            let mut all = Vec::new();
            let mut request = q::PageRequest::new(1).unwrap();
            loop {
                let rows = s.shared_opening_rows(&id_query, &target, &request)?;
                assert!(rows.page.exact_total.is_none());
                all.extend(rows.rows.into_iter().map(|r| r.id));
                if let Some(cursor) = rows.page.next {
                    request = q::PageRequest::new(1).unwrap().after(cursor);
                } else {
                    break;
                }
            }
            assert_eq!(
                all,
                vec![chessdb::GameId(1), chessdb::GameId(2), chessdb::GameId(3)]
            );

            let nf3 = s.header(GameId(1))?;
            assert_eq!(nf3.white_elo, Fact::Value(2100));
            let g1 = s.game(GameId(1))?;
            let g2 = s.game(GameId(2))?;
            let one = &page.continuations[&Some(g1.line.moves[0].word)];
            let two = &page.continuations[&Some(g2.line.moves[0].word)];
            assert_eq!(
                (one.count, one.white_wins, one.rating_sum, one.rating_count),
                (1, 1, [2100, 2000], [1, 1])
            );
            assert_eq!(
                (two.count, two.draws, two.rating_sum, two.rating_count),
                (1, 1, [2200, 0], [1, 0])
            );
            let term = &page.continuations[&None];
            assert_eq!(
                (
                    term.count,
                    term.unscored,
                    term.rating_sum,
                    term.rating_count
                ),
                (1, 1, [0, 2300], [0, 1])
            );
            let cursor = page.page.next.clone().unwrap();
            let next = s.shared_opening_page(
                &query,
                &target,
                &q::PageRequest::new(1).unwrap().after(cursor.clone()),
            )?;
            assert_eq!(next.page.ids, vec![chessdb::GameId(1)]);
            assert_eq!(next.continuations, page.continuations);
            let mut after_e4 = board;
            after_e4
                .play_checkered(gigachess::Move::from_word(g2.line.moves[0].word))
                .unwrap();
            let other = q::ExactPosition::from_board(&after_e4);
            assert!(s
                .shared_opening_page(
                    &query,
                    &other,
                    &q::PageRequest::new(1).unwrap().after(cursor.clone())
                )
                .is_err());
            let e4 = s.shared_opening_page(&query, &other, &req)?;
            assert_eq!(e4.total, 2);
            assert_eq!(e4.rows[0].ply, 1);
            assert_eq!(e4.rows[0].next, Some(g2.line.moves[1].word));

            assert_eq!(e4.continuations[&None].white_wins, 1);
            assert_eq!(e4.continuations[&Some(g2.line.moves[1].word)].draws, 1);
            let rating = |side| {
                q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
                    side,
                    kind: q::RatingKind::ELO,
                    min: Some(2150),
                    max: None,
                }))
            };
            let either =
                q::Query::new(rating(q::PlayerSide::White).or(rating(q::PlayerSide::Black)));
            assert_eq!(s.shared_opening_page(&either, &target, &req)?.total, 2);
            let both =
                q::Query::new(rating(q::PlayerSide::White).and(rating(q::PlayerSide::Black)));
            assert_eq!(s.shared_opening_page(&both, &target, &req)?.total, 0);
            Ok(cursor)
        })
        .unwrap();
    let sid = db.snapshot_id().unwrap();
    db.commit(sid, vec![Mutation::Delete(GameId(3))], &c)
        .unwrap();
    assert!(matches!(
        db.read(&c, |s| s.shared_opening_page(
            &query,
            &target,
            &q::PageRequest::new(1).unwrap().after(cursor)
        )),
        Err(Error::StaleCursor)
    ));
    db.close();
}

#[test]
fn shared_material_independent_and_simultaneous_native() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-material.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new("[Event \"Captures\"]\n[Result \"*\"]\n\n1. e4 d5 2. exd5 Qxd5 *\n\n[Event \"Quiet\"]\n[Result \"*\"]\n\n1. e4 e5 *\n"),2,&c).unwrap();
    let side = |n| q::SideMaterial {
        pawns: Some(q::Count::exactly(n)),
        ..Default::default()
    };
    let material = q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
        white: side(7),
        black: side(7),
        ..Default::default()
    }));
    let position = q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
        chessdb::parse::parse_fragment("Pe4").unwrap(),
    )));
    let exists = |expr| {
        q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                expr,
                q::Window::new(
                    1,
                    40,
                    1,
                    MoveNumbering::Relative,
                    q::VariationScope::Mainline,
                )
                .unwrap(),
            )
            .unwrap(),
        ))
    };
    let independent = exists(material.clone()).and(exists(position.clone()));
    let simultaneous = exists(material.and(position));
    db.read(&c, |s| {
        let req = q::PageRequest::new(10).unwrap().with_total();
        assert_eq!(
            s.shared_query_page(&q::Query::new(independent.clone()), &req)?
                .ids,
            vec![chessdb::GameId(1)]
        );
        assert!(s
            .shared_query_page(&q::Query::new(simultaneous), &req)?
            .ids
            .is_empty());
        let hits = s
            .shared_record_witnesses(
                GameId(1),
                &q::Query::new(independent).with_projection(q::Projection::FirstWitnessPerClause),
            )?
            .unwrap();
        assert_eq!(
            hits.iter().map(|w| (w.clause, w.ply)).collect::<Vec<_>>(),
            vec![(1, 1), (0, 4)]
        );
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_annotation_scope_absence_and_combined_queries() {
    use plybyte::query::{
        self as q,
        annotation::{Criterion, Kind, Predicate, Scope},
    };
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-annotations.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Annotated"]
[Result "*"]

{root note} 1. e4 $1 {main note} (1. d4 $2 {branch note} d5) e5 *

[Event "Quiet"]
[Result "*"]

1. d4 d5 *

[Event "Other"]
[Result "*"]

1. e4 {another main note} e5 *
"#;
    assert_eq!(db.import_pgn(Input::new(pgn), 3, &c).unwrap().committed, 3);
    let atom = |scope, criterion| {
        q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)))
    };
    let text = |value: &str| Criterion::Text {
        value: value.into(),
        mode: chessdb::text::TextMatch::Contains,
    };
    db.read(&c, |s| {
        let ids = |e| -> plybyte::Result<Vec<u64>> {
            Ok(s.shared_query_page(
                &q::Query::new(e),
                &q::PageRequest::new(20).unwrap().with_total(),
            )?
            .ids
            .into_iter()
            .map(|id| id.0)
            .collect())
        };
        assert_eq!(ids(atom(Scope::Any, Criterion::Any))?, vec![1, 3]);
        assert_eq!(ids(atom(Scope::Any, Criterion::Any).negate())?, vec![2]);
        assert_eq!(
            ids(atom(Scope::Any, Criterion::Kind(Kind::Text)))?,
            vec![1, 3]
        );
        assert_eq!(
            ids(atom(Scope::MainlineMove, Criterion::Symbol(1)))?,
            vec![1]
        );
        assert_eq!(
            ids(atom(Scope::VariationMove, Criterion::Symbol(2)))?,
            vec![1]
        );
        assert_eq!(
            ids(atom(Scope::Any, Criterion::Symbol(999)).negate())?,
            vec![1, 2, 3]
        );
        assert_eq!(ids(atom(Scope::Initial, text("root note")))?, vec![1]);
        assert_eq!(
            ids(atom(Scope::VariationMove, text("branch note")))?,
            vec![1]
        );
        assert!(ids(atom(Scope::MainlineMove, text("branch note")))?.is_empty());
        assert_eq!(ids(atom(Scope::Any, Criterion::WholeWord("note".into())))?, vec![1, 3]);
        assert!(ids(atom(Scope::Any, Criterion::WholeWord("not".into())))?.is_empty());
        let mut branch = false;
        let mut text_count = 0;
        assert!(s.visit_shared_annotations(GameId(1), q::annotation::Demand::ALL, |a| {
            use q::annotation::{Attachment, Value};
            if let Value::Text(t) = a.value {
                text_count += 1;
                if t == "branch note" {
                    assert!(matches!(a.attachment, Attachment::Move { path, ply: 1, .. } if path == [0, 0]));
                    branch = true;
                }
            }
            Ok(())
        })?);
        assert!(branch);
        assert_eq!(text_count, 3);
        let mut kinds = 0;
        assert!(s.visit_shared_annotations(GameId(1), q::annotation::Demand::default(), |a| {
            assert!(matches!(a.value, q::annotation::Value::Kind(_)));
            kinds += 1;
            Ok(())
        })?);
        assert_eq!(kinds, 5);
        assert!(s.visit_shared_annotations(GameId(2), q::annotation::Demand::ALL, |_| panic!("empty record has no notes"))?);
        let combined = atom(Scope::Any, text("main note")).and(q::Expr::atom(
            q::RecordAtom::Metadata(q::MetadataAtom::Text {
                field: q::TextField::Event,
                mode: chessdb::text::TextMatch::Exact,
                value: "Annotated".into(),
            }),
        ));
        let measured = s.shared_query_page_measured(
            &q::Query::new(combined),
            &q::PageRequest::new(20).unwrap().with_total(),
        )?;
        assert_eq!(measured.page.ids, vec![chessdb::GameId(1)]);
        assert_eq!(measured.diagnostics.replayed_records, 0);
        assert!(!measured.diagnostics.header_only);
        let query = q::Query::new(atom(Scope::Any, text("main note")));
        let first = s.shared_query_page(&query, &q::PageRequest::new(1).unwrap().with_total())?;
        assert_eq!(first.exact_total, Some(2));
        let wire = first.next.unwrap().encode().unwrap();
        let snapshot = q::Snapshot {
            source: s.id().source,
            generation: s.id().generation,
        };
        let cursor = q::Cursor::decode(&wire, snapshot, &query, None).unwrap();
        assert_eq!(
            s.shared_query_page(&query, &q::PageRequest::new(1).unwrap().after(cursor))?
                .ids,
            vec![chessdb::GameId(3)]
        );
        assert!(matches!(
            s.shared_query_page(
                &q::Query::new(atom(Scope::Record, Criterion::Any)),
                &q::PageRequest::new(1).unwrap()
            ),
            Err(plybyte::Error::Unsupported(_))
        ));
        assert!(matches!(
            s.shared_query_page(
                &q::Query::new(atom(Scope::Any, Criterion::Kind(Kind::Training))),
                &q::PageRequest::new(1).unwrap()
            ),
            Err(plybyte::Error::Unsupported(_))
        ));
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn universal_durable_writer_keeps_native_atomicity_and_idempotency() {
    use chessdb::{
        read::Database,
        write::{DurableBatchWriter, IdempotentBatchWriter},
    };
    fn insert<D>(
        db: &D,
        records: Vec<chessdb::write::Mutation>,
        cancel: &Cancel,
    ) -> Result<chessdb::write::CommitReceipt>
    where
        D: DurableBatchWriter + Database<Error = Error>,
    {
        let expected = db.read(cancel, |s| Ok(chessdb::read::Session::snapshot(s)))?;
        db.commit_batch(expected, records, cancel)
    }
    let root = scratch();
    let path = root.0.join("universal-writer.pbyte");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, ProfileOptions::BALANCED, opts()).unwrap();
    let mut games = Vec::new();
    pgn::read_pgn(Input::new(PGN), &c, |game| {
        games.push(game);
        Ok(())
    })
    .unwrap();
    let record = records::PlayableRecord {
        attributes: records::RecordAttributes::authored(&games[1]).unwrap(),
        game: games[1].clone(),
    };
    assert_eq!(db.max_batch_size().unwrap().get(), 2048);
    let receipt = insert(
        &db,
        vec![
            Mutation::Insert(games[0].clone()),
            Mutation::InsertRecord(record.clone()),
        ],
        &c,
    )
    .unwrap();
    assert_eq!(receipt.inserted, vec![GameId(1), GameId(2)]);
    let snapshot = receipt.snapshot;
    let mut replacement = record.clone();
    replacement.attributes.annotator = Some("Updated".into());
    assert!(db
        .commit_batch(
            snapshot,
            vec![
                Mutation::ReplaceRecord(replacement.clone()),
                Mutation::Delete(GameId(u64::MAX)),
            ],
            &c
        )
        .is_err());
    assert_eq!(db.snapshot_id().unwrap(), snapshot);
    db.read(&c, |s| {
        assert_eq!(s.record(GameId(2))?, record);
        Ok(())
    })
    .unwrap();
    let key = MutationKey([41; 16]);
    let first = IdempotentBatchWriter::commit_idempotent(
        &db,
        snapshot,
        key,
        vec![Mutation::ReplaceRecord(replacement.clone())],
        &c,
    )
    .unwrap();
    assert!(first.inserted.is_empty());
    let later = db
        .commit_batch(first.snapshot, vec![Mutation::Delete(GameId(1))], &c)
        .unwrap();
    assert_eq!(
        IdempotentBatchWriter::commit_idempotent(
            &db,
            snapshot,
            key,
            vec![Mutation::ReplaceRecord(replacement.clone())],
            &c
        )
        .unwrap(),
        first
    );
    assert!(matches!(
        db.commit_batch(snapshot, vec![Mutation::Delete(GameId(2))], &c),
        Err(Error::Conflict)
    ));
    let stopped = Cancel::default();
    stopped.cancel();
    assert!(matches!(
        db.commit_batch(later.snapshot, vec![Mutation::Delete(GameId(2))], &stopped),
        Err(Error::Cancelled)
    ));
    db.close();
    let readonly = NativeDatabase::open_read_only(&path, opts()).unwrap();
    assert_eq!(readonly.max_batch_size(), None);
    assert!(matches!(
        readonly.commit_batch(later.snapshot, vec![Mutation::Delete(GameId(2))], &c),
        Err(Error::ReadOnly)
    ));
    readonly
        .read(&c, |s| {
            assert_eq!(s.id(), later.snapshot);
            assert_eq!(s.record(GameId(2))?, replacement);
            Ok(())
        })
        .unwrap();
    readonly.close();
}

#[test]
fn extended_portable_metadata_survives_transactions_and_compaction() {
    use chessdb::{metadata::*, query as q};
    let root = scratch();
    let path = root.0.join("extended-metadata.pbyte");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, ProfileOptions::BALANCED, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    assert_eq!(
        db.capabilities(&c).unwrap().format_revision,
        FORMAT_REVISION
    );
    let mut record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    record.game.header.result = Fact::Value(Score::WhiteWin);
    record.attributes.eco = Fact::Value("B20z4".parse().unwrap());
    let rating = RatingKind {
        system: RatingSystem::Uscf,
        category: RatingCategory::Unspecified,
    };
    let origin = q::Snapshot {
        source: [7; 16],
        generation: 9,
    };
    let mut extra = AdditionalMetadata {
        award_method: Fact::Value(AwardMethod::Forfeit),
        event_date: Fact::Value("2024.01".parse().unwrap()),
        counts: [
            Fact::Value(ReportedCount {
                value: 4,
                unit: CountUnit::Plies,
                precision: CountPrecision::Modulo(std::num::NonZeroU32::new(1024).unwrap()),
            }),
            Fact::Unsupported,
        ],
        ..Default::default()
    };
    extra.details_mut().ratings[0]
        .set(rating, Fact::Value(2400))
        .unwrap();
    extra.details_mut().undecodable_text.push(TextField::White);
    extra.details_mut().provenance.push(
        SourceProvenance::new(
            "org.example.scid",
            "native-index",
            1,
            Some(GameId(0)),
            &[42; 47],
        )
        .unwrap()
        .with_origin(origin),
    );
    record.attributes.additional = Some(Box::new(extra));
    record.attributes.provenance = Some(
        SourceProvenance::new(
            "org.example.scid",
            "metadata",
            1,
            Some(GameId(0)),
            &[3; 192],
        )
        .unwrap()
        .with_origin(origin),
    );
    let expected = db.snapshot_id().unwrap();
    let key = MutationKey([87; 16]);
    let first = db
        .commit_idempotent(
            expected,
            key,
            vec![Mutation::ReplaceRecord(record.clone())],
            &c,
        )
        .unwrap();
    assert_eq!(
        db.capabilities(&c).unwrap().format_revision,
        FORMAT_REVISION
    );
    assert_eq!(
        db.commit_idempotent(
            expected,
            key,
            vec![Mutation::ReplaceRecord(record.clone())],
            &c
        )
        .unwrap(),
        first
    );
    let mut changed = record.clone();
    changed.attributes.additional.as_mut().unwrap().event_date =
        Fact::Value("2024.02".parse().unwrap());
    assert!(matches!(
        db.commit_idempotent(
            expected,
            key,
            vec![Mutation::ReplaceRecord(changed.clone())],
            &c
        ),
        Err(Error::Conflict)
    ));
    assert!(db
        .commit(
            first.snapshot,
            vec![
                Mutation::ReplaceRecord(changed),
                Mutation::Delete(GameId(u64::MAX))
            ],
            &c
        )
        .is_err());
    assert_eq!(db.snapshot_id().unwrap(), first.snapshot);
    db.read(&c, |s| {
        let read = s.record(GameId(1))?;
        assert_eq!(read, record);
        assert_eq!(read.award_method(), Fact::Value(AwardMethod::Forfeit));
        assert_eq!(read.rating(PlayerSide::White, rating), Fact::Value(2400));
        assert_eq!(read.text(TextField::White), Fact::Undecodable);
        let borrowed = chessdb::BorrowedHeader::borrowed_header(s, GameId(1))?;
        for f in [
            TextField::White,
            TextField::Black,
            TextField::Event,
            TextField::Site,
            TextField::Eco,
            TextField::Round,
            TextField::Annotator,
            TextField::Source,
            TextField::WhiteLastName,
            TextField::WhiteFirstName,
            TextField::BlackLastName,
            TextField::BlackFirstName,
        ] {
            assert_eq!(borrowed.text(f), read.text(f), "{f:?}");
        }
        for side in [PlayerSide::White, PlayerSide::Black] {
            for kind in RatingKind::all() {
                assert_eq!(borrowed.rating(side, kind), read.rating(side, kind));
            }
        }
        for unit in [CountUnit::Plies, CountUnit::FullMoves] {
            assert_eq!(borrowed.reported_count(unit), read.reported_count(unit));
        }
        for field in [NumberField::Year, NumberField::MainlinePlies] {
            assert_eq!(borrowed.number(field), read.number(field));
        }
        assert_eq!(borrowed.date(), read.date());
        assert_eq!(borrowed.event_date(), read.event_date());
        assert_eq!(borrowed.award_method(), read.award_method());
        assert_eq!(borrowed.score(), read.score());
        assert_eq!(borrowed.eco_code(), read.eco_code());
        assert_eq!(borrowed.time_controls(), read.time_controls());

        assert_eq!(s.verify()?, 2);
        let page = |m| {
            s.shared_query_page(
                &q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(m))),
                &q::PageRequest::new(10).unwrap(),
            )
        };
        assert_eq!(
            page(q::MetadataAtom::EcoRange("B20z4".parse().unwrap()))?.ids,
            vec![GameId(1)]
        );
        assert_eq!(
            page(q::MetadataAtom::Score(Score::WhiteWin))?.ids,
            vec![GameId(1)]
        );
        assert!(matches!(
            page(q::MetadataAtom::Text {
                field: TextField::White,
                mode: chessdb::text::TextMatch::Exact,
                value: "Alpha".into()
            }),
            Err(Error::Corrupt(_))
        ));
        Ok(())
    })
    .unwrap();
    // Maintenance and compaction must not downgrade the format marker.
    let next = db
        .set_profile(first.snapshot, ProfileOptions::BALANCED, &c)
        .unwrap();
    assert_eq!(
        db.capabilities(&c).unwrap().format_revision,
        FORMAT_REVISION
    );
    let compact = root.0.join("compact-extended.pbyte");
    db.compact_copy(&compact).unwrap();
    db.close();
    let reopened = NativeDatabase::open_read_only(&compact, opts()).unwrap();
    assert_eq!(
        reopened.capabilities(&c).unwrap().format_revision,
        FORMAT_REVISION
    );
    reopened
        .read(&c, |s| {
            assert_eq!(s.id(), next);
            assert_eq!(s.record(GameId(1))?, record);
            assert_eq!(s.verify()?, 2);
            Ok(())
        })
        .unwrap();
    reopened.close();
}

#[test]
fn supplemental_header_query_projection_preserves_fact_states() {
    use chessdb::{metadata::*, query as q};
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("supplemental-query.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let kind = RatingKind {
        system: RatingSystem::Uscf,
        category: RatingCategory::Unspecified,
    };
    let (mut a, mut b) = db
        .read(&c, |s| Ok((s.record(GameId(1))?, s.record(GameId(2))?)))
        .unwrap();
    a.game.header.result = Fact::Value(Score::WhiteWin);
    let mut m = AdditionalMetadata {
        event_date: Fact::Value("2024.01".parse().unwrap()),
        award_method: Fact::Value(AwardMethod::Forfeit),
        ..Default::default()
    };
    m.details_mut().ratings[0]
        .set(kind, Fact::Value(2400))
        .unwrap();
    a.attributes.additional = Some(Box::new(m));
    let mut m = AdditionalMetadata {
        event_date: Fact::Missing,
        award_method: Fact::Missing,
        ..Default::default()
    };
    m.details_mut().ratings[0].set(kind, Fact::Missing).unwrap();
    b.attributes.additional = Some(Box::new(m));
    let sid = db.snapshot_id().unwrap();
    db.commit(
        sid,
        vec![
            Mutation::ReplaceRecord(a.clone()),
            Mutation::ReplaceRecord(b.clone()),
        ],
        &c,
    )
    .unwrap();
    let atoms = [
        q::MetadataAtom::Rating {
            side: PlayerSide::White,
            kind,
            min: Some(2300),
            max: None,
        },
        q::MetadataAtom::AwardMethod(AwardMethod::Forfeit),
        q::MetadataAtom::Present(Field::EventDate),
    ];
    let check = || {
        db.read(&c, |s| {
            for atom in atoms.iter().cloned() {
                let q = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(atom)));
                assert_eq!(
                    s.shared_query_page(&q, &q::PageRequest::new(10).unwrap())?
                        .ids,
                    [GameId(1)]
                );
            }
            Ok(())
        })
    };
    check().unwrap();
    b.attributes
        .additional
        .as_mut()
        .unwrap()
        .details_mut()
        .ratings[0]
        .set(kind, Fact::Undecodable)
        .unwrap();
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::ReplaceRecord(b)],
        &c,
    )
    .unwrap();
    db.read(&c, |s| {
        let q = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(atoms[0].clone())));
        assert!(matches!(
            s.shared_query_page(&q, &q::PageRequest::new(10).unwrap()),
            Err(Error::Corrupt(_))
        ));
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn empty_native_text_is_missing_in_every_canonical_projection() {
    use chessdb::{metadata::*, query as q, BorrowedHeader};
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("empty-native-text.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let mut record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    record.game.header.white.name = Some(String::new());
    record.game.header.round = Some(String::new());
    record.attributes.annotator = Some(String::new());
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::ReplaceRecord(record)],
        &c,
    )
    .unwrap();
    db.read(&c, |s| {
        let owned = s.record(GameId(1))?;
        let borrowed = BorrowedHeader::borrowed_header(s, GameId(1))?;
        for field in [TextField::White, TextField::Round, TextField::Annotator] {
            assert_eq!(owned.text(field), Fact::Missing);
            assert_eq!(borrowed.text(field), Fact::Missing);
            let atom = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Missing(
                Field::Text(field),
            )));
            let query = q::Query::new(atom);
            let page = s.shared_query_page(&query, &q::PageRequest::new(10).unwrap())?;
            assert!(page.ids.contains(&GameId(1)));
        }
        let atom = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field: TextField::White,
            mode: chessdb::text::TextMatch::Contains,
            value: "Alpha".into(),
        }));
        // Missing text stays unknown under negation, not true.
        let q = q::Query::new(atom.negate());
        assert_eq!(
            s.shared_query_page(&q, &q::PageRequest::new(10).unwrap())?
                .ids,
            [GameId(2)]
        );
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn exact_dictionary_count_is_transaction_local_and_matches_generic_control() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("dictionary-count.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let mut games = String::new();
    for i in 0..128 {
        let event = if i % 3 == 0 { "Café" } else { "Other" };
        games.push_str(&format!("[Event \"{event}\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[Result \"*\"]\n\n1. e4 *\n\n"));
    }
    db.import_pgn(Input::new(games), 32, &c).unwrap();
    let atom = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Exact,
        value: "CAFE".into(),
    }));
    let direct = q::Query::new(atom.clone());
    let generic = q::Query::new(q::Expr::All(vec![atom, q::Expr::True]));
    let check = |expected| {
        db.read(&c, |s| {
            let req = q::PageRequest::count_only();
            let got = s.shared_query_page(&direct, &req)?;
            let control = s.shared_query_page(&generic, &req)?;
            assert_eq!(got.exact_total, Some(expected));
            assert_eq!(got.exact_total, control.exact_total);
            let req = q::PageRequest::new(5).unwrap().with_total();
            let got = s.shared_query_page(&direct, &req)?;
            let control = s.shared_query_page(&generic, &req)?;
            assert_eq!(got.ids, control.ids);
            assert_eq!(got.exact_total, Some(expected));
            let req = q::PageRequest::new(5)
                .unwrap()
                .with_total()
                .after(got.next.unwrap());
            let next = s.shared_query_page(&direct, &req)?;
            assert_eq!(next.exact_total, Some(expected));
            assert!(next.ids.iter().all(|id| !got.ids.contains(id)));
            let first_only = q::PageRequest::new(5).unwrap();
            assert_eq!(s.shared_query_page(&direct, &first_only)?.ids, got.ids);
            Ok(())
        })
    };
    check(43).unwrap();
    let sid = db.snapshot_id().unwrap();
    let mut rec = db.read(&c, |s| s.record(GameId(1))).unwrap();
    rec.game.header.event.name = Some("Other".into());
    db.commit(sid, vec![Mutation::ReplaceRecord(rec)], &c)
        .unwrap();
    check(42).unwrap();
}

#[test]
fn canonical_wide_rating_native_storage_and_index_parity() {
    use chessdb::metadata::{PlayerSide, RatingKind};
    use chessdb::query as q;
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("wide-ratings.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let (mut a, mut b) = db
        .read(&c, |s| Ok((s.record(GameId(1))?, s.record(GameId(2))?)))
        .unwrap();
    a.game.header.white_elo = Fact::Value(u32::MAX);
    a.game.header.black_elo = Fact::Value(65_536);
    b.game.header.white_elo = Fact::Value(65_535);
    b.game.header.black_elo = Fact::Missing;
    db.commit(
        db.snapshot_id().unwrap(),
        vec![
            Mutation::ReplaceRecord(a.clone()),
            Mutation::ReplaceRecord(b.clone()),
        ],
        &c,
    )
    .unwrap();
    db.read(&c, |s| {
        assert_eq!(s.record(GameId(1))?, a);
        assert_eq!(s.record(GameId(2))?, b);
        let rating = |min, max| {
            q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
                q::MetadataAtom::Rating {
                    side: PlayerSide::White,
                    kind: RatingKind::ELO,
                    min,
                    max,
                },
            )))
        };
        let req = q::PageRequest::new(10).unwrap();
        assert_eq!(
            s.shared_query_page(&rating(Some(65_536), None), &req)?.ids,
            vec![GameId(1)]
        );
        assert_eq!(
            s.shared_query_page(&rating(Some(65_535), Some(65_535)), &req)?
                .ids,
            vec![GameId(2)]
        );
        let all = q::Query::new(q::Expr::True).with_sort(q::Sort::WhiteEloDescending);
        assert_eq!(
            s.shared_query_page(&all, &req)?.ids,
            vec![GameId(1), GameId(2)]
        );
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn native_indexed_pages_match_canonical_fallback_across_mutation_and_rebuild() {
    use chessdb::{query as q, MoveNumbering};
    use q::QueryPages;
    let root = scratch();
    let path = root.0.join("native-indexed.pbyte");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, ProfileOptions::EXTENDED, opts()).unwrap();
    let long = format!("{}é", "a".repeat(127));
    let mut pgn = String::new();
    for i in 0..64 {
        let event = match i % 4 {
            0 => "Café",
            1 => "CAFE",
            2 => &long,
            _ => "Other",
        };
        let moves = if i % 2 == 0 {
            "1. e4 e5"
        } else {
            "1. d4 (1. e4 e5) d5"
        };
        pgn.push_str(&format!("[Event \"{event}\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"{}\"]\n[Result \"*\"]\n\n{moves} *\n\n", 2200+i));
    }
    db.import_pgn(Input::new(pgn), 16, &c).unwrap();
    let board = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();
    let target = q::ExactPosition::from_board(&board);
    let exact = q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(target.clone())),
            q::Window::new(
                1,
                u16::MAX,
                1,
                MoveNumbering::Fen,
                q::VariationScope::Mainline,
            )
            .unwrap(),
        )
        .unwrap(),
    ));
    let text = |v: &str| {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field: q::TextField::Event,
            mode: chessdb::text::TextMatch::Exact,
            value: v.into(),
        }))
    };
    let rating = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
        side: chessdb::metadata::PlayerSide::White,
        kind: chessdb::metadata::RatingKind::ELO,
        min: Some(2232),
        max: None,
    }));
    let check = |db: &NativeDatabase, expected: u64| -> chessdb::record::Result<()> {
        db.read(&c, |s| {
            let exprs = [
                (q::Expr::True, 64),
                (exact.clone(), expected),
                (text("cafe"), 32),
                (text(&"a".repeat(127)), 0),
                (text(&long), 16),
                (rating.clone(), 32),
            ];
            for (expr, n) in exprs {
                let query = q::Query::new(expr.clone());
                let control = q::Query::new(q::Expr::All(vec![expr, q::Expr::True]));
                let req = q::PageRequest::new(5).unwrap().with_total();
                let mut current = QueryPages::page(s, &query, &req, q::Cancellation::default())?;
                let slow = QueryPages::page(s, &control, &req, q::Cancellation::default())?;
                assert_eq!(current.ids, slow.ids);
                assert_eq!(current.exact_total, Some(n));
                assert_eq!(slow.exact_total, Some(n));
                let count = s.shared_query_count(&query)?;
                assert_eq!(count, n);
                let mut ids = current.ids.clone();
                while let Some(cursor) = current.next {
                    current = QueryPages::page(
                        s,
                        &query,
                        &req.clone().after(cursor),
                        q::Cancellation::default(),
                    )?;
                    assert_eq!(current.exact_total, Some(n));
                    ids.extend(current.ids.iter().copied());
                }
                assert_eq!(ids.len() as u64, n);
                assert!(ids.windows(2).all(|w| w[0] < w[1]));
                let stop = || true;
                assert!(matches!(
                    QueryPages::page(s, &query, &req, q::Cancellation(Some(&stop))),
                    Err(Error::Cancelled)
                ));
            }
            let query = q::Query::new(q::Expr::True);
            let req = q::PageRequest::new(5).unwrap().with_total();
            let native = s.shared_opening_rows(&query, &target, &req)?;
            let shared = s.shared_opening_page(&query, &target, &req)?;
            assert_eq!(native.rows, shared.rows);
            assert_eq!(native.page, shared.page);
            assert_eq!(native.page.exact_total, Some(expected));
            assert_eq!(s.shared_opening_count(&query, &target)?, expected);
            // Native aggregate and prepared stream must equal the independent
            // full explorer, including continuation and per-side ratings.
            use chessdb::read::PreparedOpeningExplorer;
            let root_target = q::ExactPosition::from_board(&gigachess::Board::startpos());
            let full = s.shared_opening_page(&query, &root_target, &req)?;
            let statistics = s.shared_opening_statistics(&query, &root_target)?;
            assert_eq!(statistics.continuations, full.continuations);
            assert_eq!(statistics.total, full.total);
            let prepared = s.prepare_opening(&query, &root_target, Default::default())?;
            assert_eq!(s.prepared_opening_statistics(&prepared)?, statistics);
            assert_eq!(s.prepared_opening_count(&prepared)?, 64);
            assert_eq!(s.verify()?, 64);
            Ok(())
        })
    };
    check(&db, 32).unwrap();
    // Replace a mainline with a game that only reaches e4 in a variation.
    let mut a = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let b = db.read(&c, |s| s.record(GameId(2))).unwrap();
    a.game.line = b.game.line;
    a.game.header.mainline_plies = b.game.header.mainline_plies;
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::ReplaceRecord(a)],
        &c,
    )
    .unwrap();
    check(&db, 31).unwrap();
    let sid = db.snapshot_id().unwrap();
    db.set_profile(sid, ProfileOptions::COMPACT, &c).unwrap();
    check(&db, 31).unwrap();
    db.set_profile(db.snapshot_id().unwrap(), ProfileOptions::EXTENDED, &c)
        .unwrap();
    check(&db, 31).unwrap();
    db.close();
    let db = NativeDatabase::open(&path, opts()).unwrap();
    check(&db, 31).unwrap();
}

#[test]
fn dense_native_counted_pages_preserve_deleted_ids_and_snapshot_boundaries() {
    use chessdb::query as q;
    use q::QueryPages;
    let root = scratch();
    let path = root.0.join("dense-id.pbyte");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, ProfileOptions::EXTENDED, opts()).unwrap();
    db.import_pgn(Input::new(PGN.repeat(16)), 16, &c).unwrap();
    let query = q::Query::new(q::Expr::True);
    let control = q::Query::new(q::Expr::All(vec![q::Expr::True, q::Expr::True]));
    let req = q::PageRequest::new(3).unwrap().with_total();
    let check = |expected: &[GameId]| -> chessdb::record::Result<q::Cursor> {
        db.read(&c, |s| {
            let p = QueryPages::page(s, &query, &req, q::Cancellation::default())?;
            let p2 = QueryPages::page(s, &control, &req, q::Cancellation::default())?;
            assert_eq!(p.ids, p2.ids);
            assert_eq!(p.exact_total, Some(expected.len() as u64));
            assert_eq!(s.count()?, expected.len() as u64);
            assert_eq!(s.count()?, expected.len() as u64);
            let cursor = p.next.clone().unwrap();
            let mut ids = p.ids.clone();
            let mut next = p.next;
            while let Some(cursor) = next {
                let page = QueryPages::page(
                    s,
                    &query,
                    &req.clone().after(cursor),
                    q::Cancellation::default(),
                )?;
                ids.extend(page.ids);
                next = page.next;
            }
            assert_eq!(ids, expected);
            Ok(cursor)
        })
    };
    let before: Vec<_> = (1..=32).map(GameId).collect();
    let stale = check(&before).unwrap();
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::Delete(GameId(1)), Mutation::Delete(GameId(12))],
        &c,
    )
    .unwrap();
    let after: Vec<_> = before
        .into_iter()
        .filter(|id| id.0 != 1 && id.0 != 12)
        .collect();
    check(&after).unwrap();
    db.read(&c, |s| {
        assert!(matches!(
            QueryPages::page(
                s,
                &query,
                &req.clone().after(stale),
                q::Cancellation::default()
            ),
            Err(Error::StaleCursor)
        ));
        assert_eq!(s.verify()?, 30);
        Ok(())
    })
    .unwrap();
    db.close();
}
#[test]
fn shared_golden_annotation_query_pages_native() {
    use chessdb::{
        annotation::{Criterion, Inventory, Predicate, Scope},
        query as q,
        read::ErrorKind,
    };
    use chessdb_conformance::{
        check_annotation_query, GoldenAnnotationOutcome as O, GoldenAnnotationQuery as G,
    };
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("golden-annotation.pbyte"),
        ProfileOptions::BALANCED,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    // Independent authored truth: records 1 and 3 have folded cafe,
    // record 2 is empty, only 1 has mainline NAG 3 and branch NAG 2;
    // record 3 contains a longer word, not a standalone cafe.
    let pgn = r#"[Event "Target"]
[Result "*"]

1. e4!! {Café} (1. d4? {branch note} d5) e5 *

[Event "Quiet"]
[Result "*"]

1. d4 d5 *

[Event "Other"]
[Result "*"]

1. d4 {cafeteria} d5 *
"#;
    assert_eq!(db.import_pgn(Input::new(pgn), 3, &c).unwrap().committed, 3);
    let a = |scope, criterion| {
        q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)))
    };
    let word = a(Scope::Any, Criterion::WholeWord("cafe".into()));
    let text = a(
        Scope::Any,
        Criterion::Text {
            value: "cafe".into(),
            mode: chessdb::text::TextMatch::Contains,
        },
    );
    let any = a(Scope::Any, Criterion::Any);
    let branch = a(Scope::VariationMove, Criterion::Symbol(2));
    let e4 = q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
                chessdb::parse::parse_fragment("Pe4").unwrap(),
            ))),
            q::Window::new(
                1,
                40,
                1,
                chessdb::MoveNumbering::Relative,
                q::VariationScope::Mainline,
            )
            .unwrap(),
        )
        .unwrap(),
    ));
    let target = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Exact,
        value: "Target".into(),
    }));
    let cases = [
        (text.clone(), vec![1, 3]),
        (word.clone(), vec![1]),
        (any.clone().negate(), vec![2]),
        (branch.clone(), vec![1]),
        (a(Scope::MainlineMove, Criterion::Symbol(3)), vec![1]),
        (text.clone().and(e4.clone()), vec![1]),
        (text.clone().and(e4.negate()), vec![3]),
        (word.and(target), vec![1]),
        (branch.or(any.clone().negate()), vec![1, 2]),
        (a(Scope::Any, Criterion::Symbol(999)), vec![]),
    ];
    for (expr, ids) in cases {
        let query = q::Query::new(expr).with_annotation_inventory(Inventory::StoredLogical);
        let ids: Vec<_> = ids.into_iter().map(chessdb::GameId).collect();
        check_annotation_query(
            &db,
            &G {
                query: &query,
                outcome: O::Ids(&ids),
            },
        )
        .unwrap();
    }
    let query = q::Query::new(any).with_annotation_inventory(Inventory::NativeSource);
    check_annotation_query(
        &db,
        &G {
            query: &query,
            outcome: O::Error(ErrorKind::Unsupported),
        },
    )
    .unwrap();
    db.close();
}
