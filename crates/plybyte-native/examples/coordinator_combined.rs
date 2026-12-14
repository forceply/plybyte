//! Same-fixture integration screen, research only. Never changes normal APIs.
use chessdb::{query as q, MoveNumbering};
use chessdb_exec::query::ExplorerOutput;
use gigachess::{Board, Move};
use plybyte_core::{Cancel, Fact, Start};
use plybyte_native::{IndexOptions, NativeDatabase, NativeOptions};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn options() -> NativeOptions {
    NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    }
}
fn e4() -> Start {
    Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    }
}
fn setup(source: &Path, dir: &Path) {
    let c = Cancel::default();
    let opts = options();
    let src = NativeDatabase::open_read_only(source, opts).unwrap();
    let count = src.read(&c, |s| s.verify()).unwrap();
    let compact = dir.join("compact.pb");
    let compact_bytes = src.compact_copy(&compact).unwrap();
    let mut profiles = serde_json::Map::new();
    for (name, routed) in [("hybrid", false), ("routed", true)] {
        let raw = dir.join(format!("{name}-build.pb"));
        src.compact_copy(&raw).unwrap();
        let h = NativeDatabase::open(&raw, opts).unwrap();
        let t = Instant::now();
        let sid = h
            .configure_research_hybrid_layout(
                h.snapshot_id().unwrap(),
                &[Start::Standard, e4()],
                512,
                routed,
                &c,
            )
            .unwrap();
        let position_build_ns = t.elapsed().as_nanos() as u64;
        let t = Instant::now();
        h.configure_research_metadata(sid, &c).unwrap();
        let metadata_build_ns = t.elapsed().as_nanos() as u64;
        let hot_keys = h
            .read(&c, |s| {
                assert_eq!(s.verify()?, count);
                assert_eq!(s.verify_research_hybrid()?, count);
                assert_eq!(s.verify_research_metadata()?, count);
                s.research_hybrid_hot_count()
            })
            .unwrap();
        let bytes = h.compact_copy(&dir.join(format!("{name}.pb"))).unwrap();
        h.close();
        profiles.insert(
            name.into(),
            json!({"bytes":bytes,"position_build_ns":position_build_ns,
            "metadata_build_ns":metadata_build_ns,"hot_keys":hot_keys}),
        );
    }
    let reference_raw = dir.join("reference-build.pb");
    let t = Instant::now();
    src.prepare_indexed_copy(
        src.snapshot_id().unwrap(),
        &reference_raw,
        IndexOptions::REFERENCE,
        opts,
        &c,
    )
    .unwrap();
    let reference_build_ns = t.elapsed().as_nanos() as u64;
    src.close();
    let r = NativeDatabase::open_read_only(&reference_raw, opts).unwrap();
    let reference_bytes = r.compact_copy(&dir.join("reference.pb")).unwrap();
    r.close();
    for name in ["compact.pb", "hybrid.pb", "routed.pb", "reference.pb"] {
        let db = NativeDatabase::open_read_only(&dir.join(name), opts).unwrap();
        db.read(&c, |s| {
            assert_eq!(s.verify()?, count);
            if name == "hybrid.pb" || name == "routed.pb" {
                assert_eq!(s.verify_research_hybrid()?, count);
                assert_eq!(s.verify_research_metadata()?, count);
            }
            Ok(())
        })
        .unwrap();
        db.close();
    }
    println!(
        "{}",
        json!({"records":count,"compact_bytes":compact_bytes,"profiles":profiles,
        "reference_bytes":reference_bytes,"reference_build_including_copy_verify_ns":reference_build_ns})
    );
}
fn exact(b: &Board, scope: q::VariationScope, last: u16, persist: u16) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(b))),
            q::Window::new(1, last, persist, MoveNumbering::Fen, scope).unwrap(),
        )
        .unwrap(),
    ))
}
fn page_signature(p: &q::Page) -> Value {
    json!([
        p.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
        p.exact_total,
        p.next.is_some()
    ])
}
fn explorer_signature(p: &chessdb_exec::query::ExplorerPage) -> Value {
    json!([
        p.total,
        format!("{:?}", p.continuations),
        p.rows
            .iter()
            .map(|r| (r.id.0, r.ply, r.next))
            .collect::<Vec<_>>(),
        page_signature(&p.page)
    ])
}
fn measure(path: &Path, mode: &str, audit: bool, prepared_only: bool, replay_only: bool) {
    let hybrid = mode != "normal";
    let native_observer = mode == "hybrid-native";
    let prepared_metadata = mode == "hybrid-prepared-meta";
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::open_read_only(path, options()).unwrap();
    let open_ns = t.elapsed().as_nanos() as u64;
    // Select an actual eligible, rated, nonempty standard-start game,
    // without inspecting any arm's performance. Game 1 may be an empty
    // record: selecting it silently duplicates the root workload.
    let root = Board::startpos();
    let (sample_id, sample_plies, event_name, rating, early, middle, terminal) = db
        .read(&c, |s| {
            let query = q::Query::new(q::Expr::True);
            let req = q::PageRequest::new(1000).unwrap();
            let mut page = s.shared_query_page_measured(&query, &req)?.page;
            for _ in 0..10 {
                for id in page.ids {
                    let view = s.mainline(id)?;
                    if view.start() != &Start::Standard || view.len() < 40 {
                        continue;
                    }
                    let h = s.header(id)?;
                    let Some(event) = h
                        .event
                        .name
                        .filter(|n| n.bytes().any(|b| b.is_ascii_alphanumeric()))
                    else {
                        continue;
                    };
                    let Fact::Value(rating) = h.white_elo else {
                        continue;
                    };
                    if rating == 0 || rating > 4000 {
                        continue;
                    }
                    let mut b = view.start().board()?;
                    let mut early = b;
                    let mut middle = b;
                    for (i, w) in view.moves().enumerate() {
                        b.play(Move::from_word(w)).unwrap();
                        if i == 0 {
                            early = b;
                        }
                        if i + 1 == view.len() / 2 {
                            middle = b;
                        }
                    }
                    let keys = [root, early, middle, b].map(|b| q::ExactPosition::from_board(&b));
                    if (0..4).any(|i| (0..i).any(|j| keys[i] == keys[j])) {
                        continue;
                    }
                    return Ok((id.0, view.len(), event, rating, early, middle, b));
                }
                let Some(cursor) = page.next else {
                    break;
                };
                page = s
                    .shared_query_page_measured(&query, &req.clone().after(cursor))?
                    .page;
            }
            panic!("no suitable nonempty rated sample in first 10000 eligible records")
        })
        .unwrap();
    let e4_board = e4().board().unwrap();
    let selection = json!({"sample_id":sample_id,"sample_plies":sample_plies,
        "event":event_name,"rating":rating,"early":early.to_fen(),
        "middle":middle.to_fen(),"terminal":terminal.to_fen(),"dense_e4":e4_board.to_fen()});
    let absent = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();
    let m = q::VariationScope::Mainline;
    let v = q::VariationScope::AllVariations;
    let early_q = exact(&early, m, 65535, 1);
    let middle_q = exact(&middle, m, 65535, 1);
    let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Exact,
        value: event_name.clone(),
    }));
    let elo = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
        side: chessdb::metadata::PlayerSide::White,
        kind: q::RatingKind::ELO,
        min: Some(rating.saturating_sub(25)),
        max: Some(rating + 25),
    }));
    let cases = [
        ("all", q::Expr::True),
        ("root", exact(&root, m, 65535, 1)),
        ("e4", exact(&e4_board, m, 65535, 1)),
        ("early", early_q.clone()),
        ("middle", middle_q.clone()),
        ("terminal", exact(&terminal, m, 65535, 1)),
        ("absent", exact(&absent, m, 65535, 1)),
        ("all-branches", exact(&middle, v, 65535, 1)),
        ("window", exact(&middle, v, 5, 1)),
        ("persistence", exact(&middle, v, 65535, 2)),
        ("combined", middle_q.clone().and(event.clone())),
        ("event", event.clone()),
        ("rating", elo.clone()),
        ("metadata-and", elo.and(event.clone())),
        ("negative", middle_q.clone().negate()),
        ("or", middle_q.clone().or(event.clone())),
        ("nested-and", early_q.and(middle_q)),
    ];
    if prepared_only {
        use chessdb::read::{OpeningPreparationLimits, PreparedOpening, PreparedOpeningExplorer};
        let mut results = Vec::new();
        for (label, b) in [
            ("root", root),
            ("e4", e4_board),
            ("middle", middle),
            ("absent", absent),
        ] {
            for filtered in [false, true] {
                let query = q::Query::new(if filtered {
                    event.clone()
                } else {
                    q::Expr::True
                })
                .with_sort(q::Sort::StrongestDescending);
                let target = q::ExactPosition::from_board(&b);
                let req = q::PageRequest::new(25).unwrap().with_total();
                let name = format!(
                    "prepared-{label}-{}",
                    if filtered { "event" } else { "all" }
                );
                let row = db
                    .read(&c, |s| {
                        let t = Instant::now();
                        let p = if prepared_metadata {
                            s.prepare_opening_hybrid_metadata_screen(
                                &query,
                                &target,
                                Default::default(),
                            )?
                        } else if hybrid {
                            s.prepare_opening_hybrid_screen(&query, &target, Default::default())?
                        } else {
                            s.prepare_opening(&query, &target, Default::default())?
                        };
                        let prepare_ns = t.elapsed().as_nanos() as u64;
                        let n = s.prepared_opening_count(&p)?;
                        let stats = s.prepared_opening_statistics(&p)?;
                        let rows = s.prepared_opening_rows(&p, &query, &target, &req)?;
                        let elapsed_ns = t.elapsed().as_nanos() as u64;
                        let signature = json!([
                            n,
                            format!("{:?}", stats.continuations),
                            rows.rows
                                .iter()
                                .map(|r| (r.id.0, r.ply, r.next))
                                .collect::<Vec<_>>(),
                            page_signature(&rows.page)
                        ]);
                        let mut next = Value::Null;
                        if audit {
                            let control =
                                s.shared_opening_page_replay_control(&query, &target, &req)?;
                            assert_eq!(
                                signature,
                                explorer_signature(&control),
                                "prepared parity {name}"
                            );
                            let normal = s.prepare_opening(&query, &target, Default::default())?;
                            assert_eq!(s.prepared_opening_count(&normal)?, n);
                            assert_eq!(s.prepared_opening_statistics(&normal)?, stats);
                            let normal_rows =
                                s.prepared_opening_rows(&normal, &query, &target, &req)?;
                            assert_eq!(normal_rows, rows);
                            if n > 0 {
                                let limits = OpeningPreparationLimits::new(
                                    64 * 1024 * 1024,
                                    128 * 1024 * 1024,
                                    0,
                                );
                                let error = if prepared_metadata {
                                    s.prepare_opening_hybrid_metadata_screen(
                                        &query, &target, limits,
                                    )
                                } else if hybrid {
                                    s.prepare_opening_hybrid_screen(&query, &target, limits)
                                } else {
                                    s.prepare_opening(&query, &target, limits)
                                };
                                let control = s.prepare_opening(&query, &target, limits);
                                assert!(
                                    error.is_err() && control.is_err(),
                                    "resource limit {name}"
                                );
                                assert_eq!(
                                    format!("{:?}", error.unwrap_err()),
                                    format!("{:?}", control.unwrap_err())
                                );
                            }
                            if let Some(cursor) = rows.page.next.clone() {
                                let req2 = req.clone().after(cursor);
                                let r = s.prepared_opening_rows(&p, &query, &target, &req2)?;
                                let independent =
                                    s.shared_opening_page_replay_control(&query, &target, &req2)?;
                                assert_eq!(r.page, independent.page);
                                assert_eq!(r.rows, independent.rows);
                                next = json!([
                                    n,
                                    format!("{:?}", stats.continuations),
                                    r.rows
                                        .iter()
                                        .map(|r| (r.id.0, r.ply, r.next))
                                        .collect::<Vec<_>>(),
                                    page_signature(&r.page)
                                ]);
                            }
                        }
                        Ok(
                            json!({"case":name,"elapsed_ns":elapsed_ns,"prepare_ns":prepare_ns,
                        "retained_bytes":p.retained_bytes(),"signature":signature,"next":next}),
                        )
                    })
                    .unwrap();
                results.push(row);
            }
        }
        db.close();
        println!(
            "{}",
            json!({"open_ns":open_ns,"selection":selection,"rows":results})
        );
        return;
    }
    let mut results = Vec::new();
    for (name, expr) in cases {
        if replay_only
            && !matches!(
                name,
                "middle"
                    | "all-branches"
                    | "window"
                    | "persistence"
                    | "negative"
                    | "or"
                    | "nested-and"
                    | "combined"
            )
        {
            continue;
        }
        let query = q::Query::new(expr);
        for counted in [true, false] {
            if !counted && !matches!(name, "e4" | "middle" | "event" | "rating") {
                continue;
            }
            let req = if counted {
                q::PageRequest::new(25).unwrap().with_total()
            } else {
                q::PageRequest::new(25).unwrap()
            };
            let name = if counted {
                name.to_string()
            } else {
                format!("{name}-no-count")
            };
            let row = db
            .read(&c, |s| {
                let t = Instant::now();
                let p = if native_observer {s.shared_query_page_hybrid_native_replay_screen(&query,&req)?}else if hybrid {
                    s.shared_query_page_hybrid_screen(&query, &req)?
                } else {
                    s.shared_query_page_measured(&query, &req)?
                };
                let elapsed_ns = t.elapsed().as_nanos() as u64;
                let mut next = Value::Null;
                if audit {
                    let control=s.shared_query_page_replay_control(&query,&req)?;
                    assert_eq!(p.page,control.page,"canonical replay control {name}");
                    if let Some(cursor) = p.page.next.clone() {
                        let req2 = req.clone().after(cursor);
                        let page = if native_observer {s.shared_query_page_hybrid_native_replay_screen(&query,&req2)?}else if hybrid {
                            s.shared_query_page_hybrid_screen(&query, &req2)?
                        } else {
                            s.shared_query_page_measured(&query, &req2)?
                        };
                        next = page_signature(&page.page);
                    }
                }
                Ok(
                    json!({"case":name,"elapsed_ns":elapsed_ns,"signature":page_signature(&p.page),
                "next":next,"replayed":p.diagnostics.replayed_records}),
                )
            })
            .unwrap();
            results.push(row);
        }
    }
    if replay_only {
        db.close();
        println!(
            "{}",
            json!({"open_ns":open_ns,"selection":selection,"rows":results})
        );
        return;
    }
    for (label, b) in [
        ("root", root),
        ("e4", e4_board),
        ("early", early),
        ("middle", middle),
        ("absent", absent),
    ] {
        for filtered in [false, true] {
            let query = q::Query::new(if filtered {
                event.clone()
            } else {
                q::Expr::True
            })
            .with_sort(q::Sort::StrongestDescending);
            let target = q::ExactPosition::from_board(&b);
            let req = q::PageRequest::new(25).unwrap().with_total();
            let name = format!(
                "explorer-{label}-{}",
                if filtered { "event" } else { "all" }
            );
            let row=db.read(&c,|s|{
                let t=Instant::now();
                let p=if hybrid{s.shared_opening_hybrid_screen(&query,&target,&req,ExplorerOutput::Combined)?.0}else{s.shared_opening_page(&query,&target,&req)?};
                let elapsed_ns=t.elapsed().as_nanos() as u64;
                let mut next=Value::Null;
                if audit {
                    assert_eq!(p,s.shared_opening_page_replay_control(&query,&target,&req)?,"canonical explorer {name}");
                    if let Some(cursor)=p.page.next.clone(){
                        let req2=req.clone().after(cursor);
                        let page=if hybrid{s.shared_opening_hybrid_screen(&query,&target,&req2,ExplorerOutput::Combined)?.0}else{s.shared_opening_page(&query,&target,&req2)?};
                        next=explorer_signature(&page);
                    }
                }
                Ok(json!({"case":name,"elapsed_ns":elapsed_ns,"signature":explorer_signature(&p),"next":next}))
            }).unwrap();
            results.push(row);
        }
    }
    db.close();
    println!(
        "{}",
        json!({"open_ns":open_ns,"selection":selection,"rows":results})
    );
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a[1] == "setup" {
        assert_eq!(a.len(), 4);
        setup(Path::new(&a[2]), Path::new(&a[3]));
    } else {
        assert_eq!(a[1], "measure");
        assert!((4..=6).contains(&a.len()));
        measure(
            Path::new(&a[2]),
            &a[3],
            a.iter().skip(4).any(|x| x == "audit"),
            a.iter().skip(4).any(|x| x == "prepared"),
            a.iter().skip(4).any(|x| x == "replay"),
        );
    }
}
