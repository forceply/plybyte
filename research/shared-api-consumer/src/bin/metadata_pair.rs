//! Native shared-query consumer: complete memberships, sorted pages and
//! exact totals over the same public source, with verified source ID mapping.
use cbvault::bridge::Database;
use cbvault::query::native_expression::{contracts as cq, MetadataSession};
use plybyte::{native_query as q, Cancel, IndexOptions, NativeDatabase, NativeOptions};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};
fn text(
    field: q::TextField,
    value: &str,
    mode: plybyte::metadata::TextMatch,
) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field,
        mode,
        value: value.into(),
    }))
}
fn number(field: q::NumberField, min: Option<u32>, max: Option<u32>) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
        field,
        min,
        max,
    }))
}
fn missing(field: q::Field) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Missing(field)))
}
/// Reference adapter for the *independent* reviewed legacy implementation.
/// The common production backends consume the same nominal MaterialCondition;
/// this conversion exists only in the comparison harness.
fn legacy_material(
    m: &q::MaterialCondition,
    last: u16,
    length: u16,
) -> cbvault_material_reference::query::MaterialQuery {
    use cbvault_material_reference::query as r;
    let count = |c: q::Count| r::Count {
        min: c.min,
        max: c.max,
    };
    let side = |s: q::SideMaterial| r::SideMaterial {
        queens: s.queens.map(count),
        rooks: s.rooks.map(count),
        bishops: s.bishops.map(count),
        knights: s.knights.map(count),
        pawns: s.pawns.map(count),
        minors: s.minors.map(count),
        total: s.total.map(count),
        pawn_flags: r::PawnFlags {
            doubled: s.pawn_flags.doubled,
            passed: s.pawn_flags.passed,
            connected: s.pawn_flags.connected,
            isolated: s.pawn_flags.isolated,
            backward: s.pawn_flags.backward,
        },
    };
    r::MaterialQuery {
        white: side(m.white),
        black: side(m.black),
        ignore_colours: m.ignore_colours,
        difference: m.difference,
        total: m.total,
        tablebases: m.tablebases,
        opposite_bishops: m.opposite_bishops,
        even_bishops: m.even_bishops,
        good_bishop: m.good_bishop,
        bad_bishop: m.bad_bishop,
        blocked: m.blocked,
        not_blocked: m.not_blocked,
        symmetric: m.symmetric,
        not_symmetric: m.not_symmetric,
        both_wings: m.both_wings,
        one_wing: m.one_wing,
        length,
        last,
        numbering: r::MoveNumbering::Relative,
    }
}
fn main() {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    assert!(
        a.len() == 2 || a.len() == 3,
        "source.2cbh native.pb [smoke|rich]"
    );
    let scale = a.get(2).is_some_and(|v| v == "standard");
    let explorer_only = a.get(2).is_some_and(|v| v == "explorer");
    let temporal = a
        .get(2)
        .is_some_and(|v| v == "smoke" || v == "rich" || v == "standard");
    let source = Path::new(&a[0]);
    let cb = Database::open(source).unwrap();
    let session = MetadataSession::new(&cb).unwrap();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        Path::new(&a[1]),
        if explorer_only {
            IndexOptions::REFERENCE
        } else {
            IndexOptions::PERSONAL
        },
        NativeOptions {
            map_bytes: 8usize * 1024 * 1024 * 1024,
            max_read_age: Duration::from_secs(1800),
        },
    )
    .unwrap();
    let import = plybyte::native_import::import_chessbase(
        &db,
        source,
        plybyte::records::RecordScope::Games,
        128,
        &c,
    )
    .unwrap();
    assert_eq!(import.committed, cb.game_count().unwrap());
    let map = db
        .read(&c, |s| {
            let mut map = BTreeMap::new();
            s.visit(|r| {
                assert_eq!(r.attributes.kind, plybyte::records::RecordKind::Game);
                let id = r.game.header.id;
                let src = r
                    .attributes
                    .source_record
                    .expect("verified source identity");
                assert!(map.insert(id.0, src.0).is_none());
                Ok(())
            })?;
            Ok(map)
        })
        .unwrap();
    assert_eq!(map.len() as u64, import.committed);
    assert!(map
        .values()
        .copied()
        .collect::<Vec<_>>()
        .windows(2)
        .all(|p| p[0] < p[1]));
    let t = plybyte::metadata::TextMatch::Contains;
    let event = text(q::TextField::Event, "rated", t);
    let site = text(q::TextField::Site, "lichess", t);
    let missing_rating = missing(q::Field::Number(q::NumberField::WhiteElo));
    let year = number(q::NumberField::Year, Some(2015), Some(2026));
    let rating = number(q::NumberField::WhiteElo, Some(1800), Some(2300));
    let eco = text(q::TextField::Eco, "B", plybyte::metadata::TextMatch::Prefix);
    let mut cases = vec![
        ("all", q::Expr::True, q::Sort::Id),
        (
            "strongest-rank",
            event.clone().and(year.clone()),
            q::Sort::StrongestDescending,
        ),
        (
            "black-rank",
            event.clone().and(year.clone()),
            q::Sort::BlackEloDescending,
        ),
        (
            "date-ascending",
            event.clone().and(year.clone()),
            q::Sort::DateAscending,
        ),
        (
            "date-descending",
            event.clone().and(year.clone()),
            q::Sort::DateDescending,
        ),
        ("event", event.clone(), q::Sort::Id),
        ("site", site.clone(), q::Sort::Id),
        ("event-site-or", event.clone().or(site.clone()), q::Sort::Id),
        (
            "nested",
            year.clone()
                .and(rating.clone().or(missing_rating.clone()))
                .and(eco.clone().negate()),
            q::Sort::Id,
        ),
        ("missing-rating", missing_rating, q::Sort::Id),
        (
            "missing-site",
            missing(q::Field::Text(q::TextField::Site)),
            q::Sort::Id,
        ),
        (
            "player",
            text(
                q::TextField::White,
                "a",
                plybyte::metadata::TextMatch::Prefix,
            ),
            q::Sort::Id,
        ),
        ("year-sort", year, q::Sort::YearDescending),
        ("rating-sort", rating, q::Sort::WhiteEloDescending),
        ("eco", eco, q::Sort::Id),
        (
            "date-range",
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Date(
                q::DateRange {
                    from: Some(q::PartialDate {
                        year: 2015,
                        month: Some(2),
                        day: None,
                    }),
                    to: Some(q::PartialDate {
                        year: 2025,
                        month: Some(10),
                        day: None,
                    }),
                },
            ))),
            q::Sort::Id,
        ),
        (
            "result-draw",
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Score(
                q::Score::Draw,
            ))),
            q::Sort::Id,
        ),
        (
            "annotator-present",
            missing(q::Field::Text(q::TextField::Annotator)).negate(),
            q::Sort::Id,
        ),
        (
            "source-present",
            missing(q::Field::Text(q::TextField::Source)).negate(),
            q::Sort::Id,
        ),
        (
            "time-control-rapid",
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::TimeControl(
                q::TimeControl::Rapid,
            ))),
            q::Sort::Id,
        ),
    ];
    let temporal_names = [
        "independent-early",
        "simultaneous-early",
        "negated-existence",
        "persistent-early",
        "variation-persistent",
        "variation-independent",
        "exact-start",
        "terminal-mate",
        "header-selective-position",
        "header-unknown-position",
    ];
    if temporal {
        let w = q::Window::new(
            1,
            2,
            1,
            plybyte::fragment::MoveNumbering::Relative,
            q::VariationScope::Mainline,
        )
        .unwrap();
        let persistent = q::Window::new(
            1,
            3,
            3,
            plybyte::fragment::MoveNumbering::Relative,
            q::VariationScope::Mainline,
        )
        .unwrap();
        let board = |p| {
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
                plybyte::metadata::parse_fragment(p).unwrap(),
            )))
        };
        let exists = |expr, window| {
            q::Expr::atom(q::RecordAtom::Exists(
                q::PositionSearch::new(expr, window).unwrap(),
            ))
        };
        let e4 = board("Pe4");
        let e2 = board("Pe2");
        let variation = q::Window::new(
            1,
            4,
            2,
            plybyte::fragment::MoveNumbering::Relative,
            q::VariationScope::AllVariations,
        )
        .unwrap();
        cases.extend([
            (
                temporal_names[0],
                exists(e4.clone(), w).and(exists(e2.clone(), w)),
                q::Sort::Id,
            ),
            (
                temporal_names[1],
                exists(e4.clone().and(e2), w),
                q::Sort::Id,
            ),
            (
                temporal_names[2],
                exists(e4.clone(), w).negate(),
                q::Sort::Id,
            ),
            (
                temporal_names[3],
                exists(e4.clone(), persistent),
                q::Sort::Id,
            ),
            (
                temporal_names[4],
                exists(e4.clone(), variation),
                q::Sort::Id,
            ),
            (
                temporal_names[5],
                exists(e4, variation).and(exists(board("Pd4"), variation)),
                q::Sort::Id,
            ),
            (
                temporal_names[6],
                exists(
                    q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(
                        &gigachess::Board::startpos(),
                    ))),
                    w,
                ),
                q::Sort::Id,
            ),
            (
                temporal_names[7],
                q::Expr::atom(q::RecordAtom::Terminal(cbvault::query::Ending::Mate)),
                q::Sort::Id,
            ),
            (
                temporal_names[8],
                q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Present(
                    q::Field::Text(q::TextField::White),
                )))
                .and(text(
                    q::TextField::White,
                    "unlikely_name_never_matches",
                    plybyte::metadata::TextMatch::Exact,
                ))
                .and(exists(board("Pe4"), w)),
                q::Sort::Id,
            ),
            (
                temporal_names[9],
                text(
                    q::TextField::White,
                    "unlikely_name_never_matches",
                    plybyte::metadata::TextMatch::Exact,
                )
                .and(exists(board("Pe4"), w)),
                q::Sort::Id,
            ),
        ]);
    }
    let material_ref = cbvault_material_reference::bridge::Database::open(source).unwrap();
    let mut material_cases = BTreeMap::new();
    if temporal {
        let side = q::SideMaterial {
            queens: Some(q::Count::exactly(0)),
            rooks: Some(q::Count::exactly(1)),
            minors: Some(q::Count::exactly(0)),
            ..Default::default()
        };
        let rook = q::MaterialCondition {
            white: side,
            black: side,
            ..Default::default()
        };
        let passed = q::MaterialCondition {
            white: q::SideMaterial {
                pawn_flags: q::PawnFlags {
                    passed: Some(true),
                    doubled: Some(false),
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let backward = q::MaterialCondition {
            white: q::SideMaterial {
                pawn_flags: q::PawnFlags {
                    backward: Some(true),
                    ..Default::default()
                },
                ..Default::default()
            },
            ignore_colours: true,
            ..Default::default()
        };
        let difference = q::MaterialCondition {
            black: q::SideMaterial {
                pawns: Some(q::Count::exactly(-1)),
                ..Default::default()
            },
            difference: true,
            ignore_colours: true,
            ..Default::default()
        };
        let total = q::MaterialCondition {
            white: q::SideMaterial {
                minors: Some(q::Count { min: 0, max: 1 }),
                ..Default::default()
            },
            total: true,
            ..Default::default()
        };
        let opposite = q::MaterialCondition {
            opposite_bishops: true,
            ..Default::default()
        };
        for (name, condition, last, length) in [
            ("material-rook-ending", rook, 999, 1),
            ("material-passed-length3", passed.clone(), 40, 3),
            ("material-backward-swapped", backward, 999, 1),
            ("material-difference", difference, 40, 1),
            ("material-total-minors", total, 999, 1),
            ("material-opposite-bishops", opposite, 999, 1),
        ] {
            if scale && !matches!(name, "material-rook-ending" | "material-passed-length3") {
                continue;
            }
            material_cases.insert(name, legacy_material(&condition, last, length));
            let w = q::Window::new(
                1,
                last,
                length,
                plybyte::fragment::MoveNumbering::Relative,
                q::VariationScope::Mainline,
            )
            .unwrap();
            cases.push((
                name,
                q::Expr::atom(q::RecordAtom::Exists(
                    q::PositionSearch::new(q::Expr::atom(q::BoardAtom::Material(condition)), w)
                        .unwrap(),
                )),
                q::Sort::Id,
            ));
        }
        if !scale {
            let w = q::Window::new(
                1,
                4,
                1,
                plybyte::fragment::MoveNumbering::Relative,
                q::VariationScope::Mainline,
            )
            .unwrap();
            let early = |n| {
                q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
                    white: q::SideMaterial {
                        queens: Some(q::Count::exactly(n)),
                        ..Default::default()
                    },
                    ..Default::default()
                }))
            };
            let exists = |expr| {
                q::Expr::atom(q::RecordAtom::Exists(
                    q::PositionSearch::new(expr, w).unwrap(),
                ))
            };
            cases.extend([
                (
                    "material-negated-early",
                    exists(early(3)).negate(),
                    q::Sort::Id,
                ),
                (
                    "material-board-or",
                    exists(early(3).or(early(1))),
                    q::Sort::Id,
                ),
                (
                    "material-independent-and",
                    exists(early(3)).and(exists(early(1))),
                    q::Sort::Id,
                ),
                (
                    "material-record-or",
                    exists(early(3)).or(exists(early(1))),
                    q::Sort::Id,
                ),
                ("material-board-not", exists(early(3).negate()), q::Sort::Id),
            ]);
            let w = q::Window::new(
                1,
                40,
                3,
                plybyte::fragment::MoveNumbering::Relative,
                q::VariationScope::AllVariations,
            )
            .unwrap();
            cases.push((
                "material-variation-passed",
                q::Expr::atom(q::RecordAtom::Exists(
                    q::PositionSearch::new(q::Expr::atom(q::BoardAtom::Material(passed)), w)
                        .unwrap(),
                )),
                q::Sort::Id,
            ));
        }
    }
    if scale {
        cases.retain(|(name, _, _)| {
            matches!(
                *name,
                "all"
                    | "missing-rating"
                    | "header-selective-position"
                    | "header-unknown-position"
                    | "variation-independent"
                    | "terminal-mate"
                    | "material-rook-ending"
                    | "material-passed-length3"
            )
        });
    }
    if explorer_only {
        cases.clear();
    }
    // Independent common borrowed-line consumer: neither backend's
    // occurrence matcher is involved in this comparison.
    let mut checked_records = 0u64;
    let mut branch_records = 0u64;
    let mut branch_count = 0u64;
    let mut branch_hash = Sha256::new();
    let mut cb_scratch = cbvault::bridge::GameBuf::new();
    db.read(&c, |s| {
        for (&local, &source) in &map {
            if explorer_only || scale && local % 100 != 0 {
                continue;
            }
            checked_records += 1;
            let mut cb_lines = BTreeMap::new();
            let mut pb_lines = BTreeMap::new();
            plybyte::BorrowedVariations::visit_variations(
                &cb,
                cbvault::query::GameId(source),
                &mut cb_scratch,
                |path, line| {
                    assert!(cb_lines
                        .insert(path.to_vec(), line.moves().collect::<Vec<_>>())
                        .is_none());
                    Ok(())
                },
            )
            .unwrap();
            plybyte::BorrowedVariations::visit_variations(
                s,
                cbvault::query::GameId(local),
                &mut (),
                |path, line| {
                    assert!(pb_lines
                        .insert(path.to_vec(), line.moves().collect::<Vec<_>>())
                        .is_none());
                    Ok(())
                },
            )?;
            assert_eq!(
                cb_lines, pb_lines,
                "borrowed variation lines, record {source}"
            );
            if !pb_lines.is_empty() {
                branch_records += 1;
            }
            for (path, words) in pb_lines {
                branch_count += 1;
                branch_hash.update(source.to_be_bytes());
                branch_hash.update((path.len() as u32).to_be_bytes());
                for v in path {
                    branch_hash.update(v.to_be_bytes());
                }
                branch_hash.update((words.len() as u32).to_be_bytes());
                for w in words {
                    branch_hash.update(w.to_be_bytes());
                }
            }
        }
        Ok(())
    })
    .unwrap();
    let reverse: BTreeMap<_, _> = map
        .iter()
        .map(|(&local, &source)| (source, local))
        .collect();
    let mut reports = serde_json::Map::new();
    for (name, expr, sort) in cases {
        let query = q::Query::new(expr).with_sort(sort);
        // Compile-time nominal identity, no translation or serialization.
        let common: &cq::Query = &query;
        let first = q::PageRequest::new(50).unwrap().with_total();
        let mut times_cb = Vec::new();
        let mut times_pb = Vec::new();
        let diagnostics;
        let mut control_times = Vec::new();
        for round in 0..3 {
            let mut cb_first = None;
            let mut pb_first = None;
            for cb_arm in if round % 2 == 0 {
                [true, false]
            } else {
                [false, true]
            } {
                let start = Instant::now();
                if cb_arm {
                    let p = session
                        .page(common, &first, q::Cancellation::default())
                        .unwrap();
                    times_cb.push(start.elapsed().as_secs_f64() * 1000.);
                    cb_first = Some(p);
                } else {
                    let p = db
                        .read(&c, |s| s.shared_query_page(&query, &first))
                        .unwrap();
                    times_pb.push(start.elapsed().as_secs_f64() * 1000.);
                    pb_first = Some(p);
                }
            }
            let (a, b) = (cb_first.unwrap(), pb_first.unwrap());
            assert_eq!(a.exact_total, b.exact_total, "{name} first-page total");
            assert_eq!(
                a.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
                b.ids.iter().map(|id| map[&id.0]).collect::<Vec<_>>(),
                "{name} first-page order"
            );
        }
        if name.starts_with("material-") {
            db.read(&c, |s| {
                for round in 0..3 {
                    let mut auto = None;
                    let mut control = None;
                    for run_auto in if round % 2 == 0 {
                        [false, true]
                    } else {
                        [true, false]
                    } {
                        let t = Instant::now();
                        let measured = if run_auto {
                            s.shared_query_page_measured(&query, &first)?
                        } else {
                            s.shared_query_page_replay_control(&query, &first)?
                        };
                        let ms = t.elapsed().as_secs_f64() * 1000.;
                        if run_auto {
                            auto = Some(measured)
                        } else {
                            control_times.push(ms);
                            control = Some(measured);
                        }
                    }
                    let (a, b) = (auto.unwrap(), control.unwrap());
                    assert_eq!(a.page, b.page, "{name} same snapshot control");
                    assert_eq!(a.diagnostics.matches, b.diagnostics.matches);
                    assert!(a.diagnostics.replayed_records <= b.diagnostics.replayed_records);
                }
                Ok(())
            })
            .unwrap();
        }
        {
            let a = session
                .page_measured(common, &first, q::Cancellation::default())
                .unwrap();
            let b = db
                .read(&c, |s| s.shared_query_page_measured(&query, &first))
                .unwrap();
            let counts = |d: q::ExecutionDiagnostics| {
                serde_json::json!({
                    "header_only":d.header_only,"resumed_id_scan":d.resumed_id_scan,
                    "eligible_headers":d.eligible_headers,"header_accepted":d.header_accepted,
                    "header_rejected":d.header_rejected,"replayed_records":d.replayed_records,"matches":d.matches,"summary_records":d.summary_records,"summary_decided":d.summary_decided,"summary_sampled":d.summary_sampled,"summary_sample_possible":d.summary_sample_possible
                })
            };
            assert_eq!(
                a.diagnostics.eligible_headers, b.diagnostics.eligible_headers,
                "{name} eligibility"
            );
            assert_eq!(
                a.diagnostics.matches, b.diagnostics.matches,
                "{name} matches"
            );
            assert!(
                b.diagnostics.replayed_records <= a.diagnostics.replayed_records,
                "{name} replay count"
            );
            diagnostics = serde_json::json!({"cbvault":counts(a.diagnostics),"plybyte":counts(b.diagnostics)});
            if name == "header-selective-position" {
                assert_eq!(a.diagnostics.replayed_records, 0);
                assert_eq!(a.page.exact_total, Some(0));
            }
            if name == "header-unknown-position" {
                // Missing white names are Unknown, not False. Replaying them
                // conservatively is permitted, but none can be a match.
                assert_eq!(a.page.exact_total, Some(0));
            }
        }
        let mut expected = Vec::new();
        let mut request = q::PageRequest::new(1000).unwrap().with_total();
        let mut count = None;
        loop {
            let p = session
                .page(common, &request, q::Cancellation::default())
                .unwrap();
            if count.is_none() {
                count = p.exact_total;
            }
            expected.extend(p.ids.into_iter().map(|id| id.0));
            let Some(cursor) = p.next else {
                break;
            };
            let wire = cursor.encode().unwrap();
            let cursor = q::Cursor::decode(&wire, session.snapshot(), common, None).unwrap();
            request = q::PageRequest::new(1000).unwrap().after(cursor);
        }
        assert_eq!(count, Some(expected.len() as u64));
        let actual = db
            .read(&c, |s| {
                let mut request = q::PageRequest::new(1000).unwrap().with_total();
                let mut ids = Vec::new();
                let mut total = None;
                loop {
                    let p = s.shared_query_page(&query, &request)?;
                    if total.is_none() {
                        total = p.exact_total;
                    }
                    ids.extend(p.ids.into_iter().map(|id| map[&id.0]));
                    let Some(cursor) = p.next else {
                        break;
                    };
                    let sid = s.id();
                    let cursor = q::Cursor::decode(
                        &cursor.encode().unwrap(),
                        q::Snapshot {
                            source: sid.source,
                            generation: sid.generation,
                        },
                        &query,
                        None,
                    )
                    .unwrap();
                    request = q::PageRequest::new(1000).unwrap().after(cursor);
                }
                assert_eq!(total, Some(ids.len() as u64));
                Ok(ids)
            })
            .unwrap();
        assert_eq!(actual, expected, "{name} complete ordered membership");
        if !scale {
            assert_eq!(
                session.count(common, q::Cancellation::default()).unwrap(),
                actual.len() as u64,
                "{name} exact count-only CBVault"
            );
            assert_eq!(
                db.read(&c, |s| s.shared_query_count(&query)).unwrap(),
                actual.len() as u64,
                "{name} exact count-only PlyByte"
            );
        }

        let legacy=material_cases.get(name).map(|m|{
            use cbvault_material_reference::query as r;
            let query=r::GameDataQuery{material:Some(m.clone()),..Default::default()};
            let start=Instant::now();
            let found=r::search(&material_ref,&query,1).unwrap();
            let elapsed=start.elapsed().as_secs_f64()*1000.;
            assert!(found.complete&&found.failed==0,"{name} legacy reference complete");
            assert_eq!(found.ids.iter().map(|&id|u64::from(id)).collect::<Vec<_>>(),actual,"{name} independent PR16 reference membership");
            serde_json::json!({"count":found.ids.len(),"elapsed_ms":elapsed,"replayed":found.replayed,"records":found.records,"revision":"252ea14d50392a7daf08a700238a60d17b584730","workers":1})
        });

        let mut hash = Sha256::new();
        for id in &actual {
            hash.update(id.to_be_bytes());
        }
        let mut witness_count = 0u64;
        let mut witness_hash = Sha256::new();
        if temporal_names.contains(&name) || name.starts_with("material-") {
            let projected = query.clone().with_projection(q::Projection::AllWitnesses);
            db.read(&c, |s| {
                for &source in &actual {
                    let mut cb_hits = session
                        .record_witnesses(
                            cbvault::query::GameId(source),
                            &projected,
                            q::Cancellation::default(),
                        )
                        .unwrap()
                        .expect("selected CBVault record");
                    let mut pb_hits = s
                        .shared_record_witnesses(plybyte::GameId(reverse[&source]), &projected)?
                        .expect("selected PlyByte record");
                    if name.starts_with("material-") && !scale {
                        assert_eq!(
                            Some(pb_hits.clone()),
                            s.shared_record_witnesses_replay_control(
                                plybyte::GameId(reverse[&source]),
                                &projected
                            )?,
                            "{name} cached/uncached complete witnesses {source}"
                        );
                    }
                    // Source-local identity mapping is explicit. Sort by exact
                    // canonical occurrence identity, not backend traversal order.
                    for h in &mut pb_hits {
                        h.game = cbvault::query::GameId(source);
                    }
                    let key = |h: &q::Witness| {
                        (h.clause, h.variation.clone(), h.ply, h.next, h.start_ply)
                    };
                    cb_hits.sort_by_key(key);
                    pb_hits.sort_by_key(key);
                    assert_eq!(cb_hits, pb_hits, "{name} source record {source}");
                    for h in &pb_hits {
                        witness_count += 1;
                        witness_hash.update(source.to_be_bytes());
                        witness_hash.update(h.clause.to_be_bytes());
                        witness_hash.update(h.ply.to_be_bytes());
                        witness_hash.update(h.start_ply.to_be_bytes());
                        witness_hash.update([u8::from(h.next.is_some())]);
                        witness_hash.update(h.next.unwrap_or_default().to_be_bytes());
                        witness_hash.update((h.variation.len() as u32).to_be_bytes());
                        for v in &h.variation {
                            witness_hash.update(v.to_be_bytes());
                        }
                    }
                }
                Ok(())
            })
            .unwrap();
        }
        reports.insert(name.into(),serde_json::json!({"count":actual.len(),"membership_sha256":format!("{:x}",hash.finalize()),"cbvault_first_page_ms":times_cb,"plybyte_first_page_ms":times_pb,"diagnostics":diagnostics,"legacy_material_reference":legacy,"plybyte_replay_control_ms":control_times,"witness_count":witness_count,"witness_sha256":format!("{:x}",witness_hash.finalize())}));
    }
    let mut explorer_reports = serde_json::Map::new();
    if !scale {
        let start = gigachess::Board::startpos();
        let mut e4 = start;
        let e4_move = start
            .legal_moves()
            .iter()
            .find(|m| m.from().0 == 12 && m.to().0 == 28)
            .copied()
            .unwrap();
        e4.play_checkered(e4_move).unwrap();
        let mut nf6 = e4;
        let mv = e4
            .legal_moves()
            .iter()
            .find(|m| m.from().0 == 62 && m.to().0 == 45)
            .copied()
            .unwrap();
        nf6.play_checkered(mv).unwrap();
        let rating = |f| number(f, Some(1800), Some(2300));
        let either = rating(q::NumberField::WhiteElo).or(rating(q::NumberField::BlackElo));
        let both = rating(q::NumberField::WhiteElo).and(rating(q::NumberField::BlackElo));
        for (name, board, expr, sort) in [
            ("start", start, q::Expr::True, q::Sort::Id),
            (
                "start-strongest",
                start,
                q::Expr::True,
                q::Sort::StrongestDescending,
            ),
            ("e4-date", e4, q::Expr::True, q::Sort::DateDescending),
            (
                "e4-nf6-selective",
                nf6,
                q::Expr::True,
                q::Sort::StrongestDescending,
            ),
            ("e4-either", e4, either, q::Sort::WhiteEloDescending),
            (
                "e4-both-year",
                e4,
                both.and(number(q::NumberField::Year, Some(2015), Some(2026))),
                q::Sort::YearDescending,
            ),
        ] {
            let target = q::ExactPosition::from_board(&board);
            let query = q::Query::new(expr).with_sort(sort);
            let req = q::PageRequest::new(50).unwrap().with_total();
            let t = Instant::now();
            let a = session
                .opening_page(&query, &target, &req, q::Cancellation::default())
                .unwrap();
            let cb_ms = t.elapsed().as_secs_f64() * 1000.;
            let t = Instant::now();
            let (b, used_postings, examined) = db
                .read(&c, |s| {
                    s.shared_opening_page_measured(&query, &target, &req)
                })
                .unwrap();
            let pb_ms = t.elapsed().as_secs_f64() * 1000.;
            let mut split_stats_ms = Vec::new();
            let mut split_rows_ms = Vec::new();
            let mut split_next_ms = Vec::new();
            let mut split_count_ms = Vec::new();
            if explorer_only {
                let cb_stats = session
                    .opening_statistics(&query, &target, q::Cancellation::default())
                    .unwrap();
                let cb_rows = session
                    .opening_rows(&query, &target, &req, q::Cancellation::default())
                    .unwrap();
                assert_eq!(cb_stats.continuations, a.continuations);
                assert_eq!(cb_stats.total, a.total);
                assert_eq!(
                    session
                        .opening_count(&query, &target, q::Cancellation::default())
                        .unwrap(),
                    a.total
                );

                assert_eq!(cb_rows.rows, a.rows);
                assert_eq!(cb_rows.page, a.page);
                db.read(&c, |s| {
                    for _ in 0..3 {
                        let t = Instant::now();
                        let stats = s.shared_opening_statistics(&query, &target)?;
                        split_stats_ms.push(t.elapsed().as_secs_f64() * 1000.);
                        assert_eq!(stats.continuations, b.continuations);
                        assert_eq!(stats.total, b.total);
                        let t = Instant::now();
                        assert_eq!(s.shared_opening_count(&query, &target)?, b.total);
                        split_count_ms.push(t.elapsed().as_secs_f64() * 1000.);

                        assert!(stats.matches(
                            b.snapshot,
                            &query.clone().with_sort(q::Sort::DateDescending),
                            &target
                        ));
                        let t = Instant::now();
                        let rows = s.shared_opening_rows(&query, &target, &req)?;
                        split_rows_ms.push(t.elapsed().as_secs_f64() * 1000.);
                        assert_eq!(rows.rows, b.rows);
                        assert_eq!(rows.page, b.page);
                        if let Some(cursor) = rows.page.next {
                            let next = q::PageRequest::new(50).unwrap().after(cursor);
                            let t = Instant::now();
                            let split = s.shared_opening_rows(&query, &target, &next)?;
                            split_next_ms.push(t.elapsed().as_secs_f64() * 1000.);
                            let combined = s.shared_opening_page(&query, &target, &next)?;
                            assert_eq!(split.rows, combined.rows);
                            assert_eq!(split.page, combined.page);
                            assert!(split.page.exact_total.is_none());
                        }
                    }
                    Ok(())
                })
                .unwrap();
            }
            let mut root_profile = Vec::new();
            let mut next_page_ms = Vec::new();
            if explorer_only && name.starts_with("start") {
                db.read(&c, |s| {
                    for _ in 0..3 {
                        let (profile, ns) = s.shared_opening_root_profile(&query, &req)?;
                        assert_eq!(profile, b, "profiled unoptimized root result");
                        root_profile.push(ns);
                        if let Some(cursor) = b.page.next.clone() {
                            let request = q::PageRequest::new(50).unwrap().after(cursor);
                            let t = Instant::now();
                            let next = s.shared_opening_page(&query, &target, &request)?;
                            next_page_ms.push(t.elapsed().as_secs_f64() * 1000.);
                            assert_eq!(next.continuations, b.continuations);
                        }
                    }
                    Ok(())
                })
                .unwrap();
            }
            let mut replay_ms = Vec::new();
            let mut auto_ms = Vec::new();
            if explorer_only {
                db.read(&c, |s| {
                    for round in 0..3 {
                        for auto in if round % 2 == 0 {
                            [true, false]
                        } else {
                            [false, true]
                        } {
                            let t = Instant::now();
                            let p = if auto {
                                s.shared_opening_page(&query, &target, &req)?
                            } else {
                                s.shared_opening_page_replay_control(&query, &target, &req)?
                            };
                            let ms = t.elapsed().as_secs_f64() * 1000.;
                            assert_eq!(p, b);
                            if auto {
                                auto_ms.push(ms);
                            } else {
                                replay_ms.push(ms);
                            }
                        }
                    }
                    Ok(())
                })
                .unwrap();
                if name == "e4-nf6-selective" || name == "e4-date" {
                    assert!(used_postings, "selective posting path");
                    assert!(examined < import.committed);
                }
                if name == "e4-both-year" && b.total == 0 {
                    assert!(
                        !used_postings,
                        "broad position with selective metadata must use header scan"
                    );
                }
                if name.starts_with("start") {
                    assert!(!used_postings, "broad root must retain native scan");
                }
            }
            assert_eq!(a.total, b.total, "{name} explorer total");
            assert_eq!(
                a.continuations, b.continuations,
                "{name} complete continuation stats"
            );
            assert_eq!(a.page.exact_total, b.page.exact_total);
            assert_eq!(
                a.page.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
                b.page.ids.iter().map(|id| map[&id.0]).collect::<Vec<_>>()
            );
            let rows = |r: &q::ExplorerPage, native: bool| {
                r.rows
                    .iter()
                    .map(|row| {
                        (
                            if native { map[&row.id.0] } else { row.id.0 },
                            row.ply,
                            row.next,
                        )
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                rows(&a, false),
                rows(&b, true),
                "{name} first ranked occurrence rows"
            );
            assert_eq!(a.page.next.is_some(), b.page.next.is_some());
            if let (Some(ac), Some(bc)) = (a.page.next, b.page.next) {
                let ac = q::Cursor::decode(
                    &ac.encode().unwrap(),
                    session.snapshot(),
                    &query,
                    Some(&target),
                )
                .unwrap();
                let bc =
                    q::Cursor::decode(&bc.encode().unwrap(), b.snapshot, &query, Some(&target))
                        .unwrap();

                let an = session
                    .opening_page(
                        &query,
                        &target,
                        &q::PageRequest::new(50).unwrap().after(ac),
                        q::Cancellation::default(),
                    )
                    .unwrap();
                let bn = db
                    .read(&c, |s| {
                        s.shared_opening_page(
                            &query,
                            &target,
                            &q::PageRequest::new(50).unwrap().after(bc),
                        )
                    })
                    .unwrap();
                assert_eq!(
                    rows(&an, false),
                    rows(&bn, true),
                    "{name} next ranked occurrence rows"
                );
                assert_eq!(an.continuations, a.continuations);
                assert_eq!(bn.continuations, b.continuations);
                assert_eq!(
                    an.page.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
                    bn.page.ids.iter().map(|id| map[&id.0]).collect::<Vec<_>>()
                );
            }
            let mut digest = Sha256::new();
            for (next, v) in &b.continuations {
                digest.update([u8::from(next.is_some())]);
                digest.update(next.unwrap_or_default().to_be_bytes());
                for n in [
                    v.count,
                    v.white_wins,
                    v.black_wins,
                    v.draws,
                    v.both_lost,
                    v.unfinished,
                    v.unscored,
                    v.rating_sum[0],
                    v.rating_sum[1],
                    v.rating_count[0],
                    v.rating_count[1],
                ] {
                    digest.update(n.to_be_bytes());
                }
            }
            explorer_reports.insert(name.into(),serde_json::json!({"total":b.total,"buckets":b.continuations.len(),"sha256":format!("{:x}",digest.finalize()),"cbvault_ms":cb_ms,"plybyte_ms":pb_ms,"used_postings":used_postings,"examined_headers":examined,"same_snapshot_auto_ms":auto_ms,"same_snapshot_replay_ms":replay_ms,"root_profile_ns":root_profile,"root_profile_stage_names":["record_facts","header_filter","move_body","start_board","continuation","aggregation","ranking","wall"],"next_combined_page_ms":next_page_ms,"split_statistics_ms":split_stats_ms,"split_rows_counted_ms":split_rows_ms,"split_next_count_free_ms":split_next_ms,"split_count_only_ms":split_count_ms}));
        }
    }
    assert_eq!(
        db.read(&c, |s| s.verify()).unwrap() as u64,
        import.committed
    );
    db.close();
    println!(
        "{}",
        serde_json::json!({"complete":true,"records":import.committed,"queries":reports,"explorer":explorer_reports,"borrowed_variations":{"checked_records":checked_records,"records":branch_records,"lines":branch_count,"sha256":format!("{:x}",branch_hash.finalize())}})
    );
}
