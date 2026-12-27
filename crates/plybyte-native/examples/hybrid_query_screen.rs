//! Paired actual ChessDB query qualification of the research hybrid.
use chessdb::{query as q, MoveNumbering};
use gigachess::{Board, Move};
use plybyte_core::{Cancel, GameId, Start};
use plybyte_native::{NativeDatabase, NativeOptions};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
fn pos(
    b: &Board,
    scope: q::VariationScope,
    first: u16,
    last: u16,
    persist: u16,
) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(b))),
            q::Window::new(first, last, persist, MoveNumbering::Fen, scope).unwrap(),
        )
        .unwrap(),
    ))
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert!(args.len() >= 3 && args.len() <= 10);
    let routed = args.iter().skip(3).any(|x| x == "--routed");
    let full_order_only = args.iter().skip(3).any(|x| x == "--full-order-only");
    let full_gate_only = args.iter().skip(3).any(|x| x == "--full-gate-only");
    let material_only = args.iter().skip(3).any(|x| x == "--material-only");
    let summary = args.iter().skip(3).any(|x| x == "--summary");
    let metadata = args.iter().skip(3).any(|x| x == "--metadata");
    let auto_hot = args.iter().skip(3).any(|x| x == "--auto-hot");
    let scale = args.iter().skip(3).any(|x| x == "--scale");
    assert!(args.iter().skip(3).all(|x| x == "--metadata"
        || x == "--auto-hot"
        || x == "--scale"
        || x == "--summary"
        || x == "--material-only"
        || x == "--full-gate-only"
        || x == "--full-order-only"
        || x == "--routed"
        || x.to_str().is_some_and(|s| s.starts_with("--reference="))));
    assert!(!material_only || summary);
    let repeats = if full_gate_only || full_order_only {
        31
    } else if scale {
        4
    } else {
        8
    };
    let reference_path = args
        .iter()
        .skip(3)
        .find_map(|x| x.to_str()?.strip_prefix("--reference="));
    let opts = NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    };
    let reference =
        reference_path.map(|p| NativeDatabase::open_read_only(Path::new(p), opts).unwrap());
    let src = NativeDatabase::open_read_only(Path::new(&args[1]), opts).unwrap();
    let dst = PathBuf::from(&args[2]);
    let control_bytes = src.compact_copy(&dst).unwrap();
    src.close();
    let db = NativeDatabase::open(&dst, opts).unwrap();
    let c = Cancel::default();
    let root = Board::startpos();
    // Select a real nonempty standard-start game deterministically.
    // Spread samples over the whole corpus, and reject duplicate boards.
    let (
        sample_id,
        sample_plies,
        early,
        late,
        terminal,
        event_name,
        event_prefix,
        year_lo,
        year_hi,
        elo_lo,
        elo_hi,
    ) = db
        .read(&c, |s| {
            let count = s.count()?;
            let step = count.max(1).div_ceil(8192);
            let root_key = q::ExactPosition::from_board(&root);
            for id in (1..=count)
                .step_by(step as usize)
                .chain(1..=count.min(4096))
            {
                let id = GameId(id);
                let v = match s.mainline(id) {
                    Ok(v) => v,
                    Err(plybyte_core::Error::NotFound) => continue,
                    Err(e) => return Err(e),
                };
                if v.len() < 24 || v.start() != &Start::Standard {
                    continue;
                }
                let h = s.header(id)?;
                let Some(event) = h
                    .event
                    .name
                    .as_deref()
                    .filter(|v| !v.trim().is_empty() && *v == v.trim())
                else {
                    continue;
                };
                let mut folded = String::new();
                chessdb::text::fold_into(event, &mut folded);
                if folded.is_empty() || folded.len() >= 128 {
                    continue;
                }
                let Some(year) = h.date.year_opt() else {
                    continue;
                };
                let plybyte_core::Fact::Value(elo) = h.white_elo else {
                    continue;
                };
                if elo == 0 || elo > 65535 {
                    continue;
                }
                let mut b = v.start().board()?;
                let mut early = b;
                let mut late = b;
                for (i, w) in v.moves().enumerate() {
                    b.play(Move::from_word(w)).unwrap();
                    if i == 0 {
                        early = b;
                    }
                    if i == v.len() / 2 {
                        late = b;
                    }
                }
                let keys = [
                    q::ExactPosition::from_board(&early),
                    q::ExactPosition::from_board(&late),
                    q::ExactPosition::from_board(&b),
                ];
                if keys.contains(&root_key)
                    || keys[0] == keys[1]
                    || keys[0] == keys[2]
                    || keys[1] == keys[2]
                {
                    continue;
                }
                let prefix: String = if event.is_ascii() {
                    event.chars().take(4).collect()
                } else {
                    event.to_owned()
                };
                return Ok((
                    id.0,
                    v.len(),
                    early,
                    late,
                    b,
                    event.to_owned(),
                    prefix,
                    u32::from(year),
                    u32::from(year) + 1,
                    elo.saturating_sub(25),
                    elo.saturating_add(25),
                ));
            }
            Err(plybyte_core::Error::Invalid(
                "no distinct nonempty rated standard-start workload sample".into(),
            ))
        })
        .unwrap();
    let fixtures = json!({"game_id":sample_id,"mainline_plies":sample_plies,"event":event_name,"event_prefix":event_prefix,"year_bounds":[year_lo,year_hi],"rating_bounds":[elo_lo,elo_hi],"distinct_nonroot_targets":true});
    let absent = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    };
    let absent_board = absent.board().unwrap();
    let e4 = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    };
    let e4_board = e4.board().unwrap();
    let start = Instant::now();
    let mut sid = db
        .configure_research_hybrid_layout(
            db.snapshot_id().unwrap(),
            &[Start::Standard, e4],
            if auto_hot { 512 } else { 0 },
            routed,
            &c,
        )
        .unwrap();
    let build_ns = start.elapsed().as_nanos() as u64;
    let hot_keys = db.read(&c, |s| s.research_hybrid_hot_count()).unwrap();
    assert!((2..=512).contains(&hot_keys));

    let positions_bytes = db
        .compact_copy(&dst.with_extension("positions.pbyte"))
        .unwrap();
    let metadata_build_ns = if metadata {
        let t = Instant::now();
        sid = db.configure_research_metadata(sid, &c).unwrap();
        Some(t.elapsed().as_nanos() as u64)
    } else {
        None
    };

    let before_summary_bytes = if summary {
        Some(
            db.compact_copy(&dst.with_extension("before-summary.pbyte"))
                .unwrap(),
        )
    } else {
        None
    };
    let summary_build_ns = if summary {
        let t = Instant::now();
        sid = db.configure_research_summary(sid, &c).unwrap();
        Some(t.elapsed().as_nanos() as u64)
    } else {
        None
    };
    db.read(&c, |s| {
        assert_eq!(s.id(), sid);
        assert_eq!(s.verify()?, s.verify_research_hybrid()?);
        if summary {
            assert_eq!(s.verify()?, s.verify_research_summary()?);
        }
        if metadata {
            assert_eq!(s.verify()?, s.verify_research_metadata()?);
        }
        Ok(())
    })
    .unwrap();
    let opening_targets = [
        ("root", root),
        ("e4", e4_board),
        ("early", early),
        ("middle", late),
        ("terminal", terminal),
        ("absent", absent_board),
    ];
    let m = q::VariationScope::Mainline;
    let a = q::VariationScope::AllVariations;
    let early = pos(&early, m, 1, 65535, 1);
    let middle = pos(&late, m, 1, 65535, 1);
    let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Exact,
        value: event_name.clone(),
    }));
    let prefix = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Prefix,
        value: event_prefix.clone(),
    }));
    let year = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
        field: q::NumberField::Year,
        min: Some(year_lo),
        max: Some(year_hi),
    }));
    let elo = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
        side: chessdb::metadata::PlayerSide::White,
        kind: q::RatingKind::ELO,
        min: Some(elo_lo),
        max: Some(elo_hi),
    }));
    let mut cases = vec![
        ("root", pos(&root, m, 1, 65535, 1)),
        ("early", early.clone()),
        ("middle", middle.clone()),
        ("terminal", pos(&terminal, m, 1, 65535, 1)),
        ("absent", pos(&absent_board, m, 1, 65535, 1)),
        ("all-branches", pos(&late, a, 1, 65535, 1)),
        ("window", pos(&late, a, 1, 5, 1)),
        ("persistence", pos(&late, a, 1, 65535, 2)),
        ("combined", middle.clone().and(event.clone())),
        ("event-exact", event.clone()),
        ("event-prefix", prefix.clone()),
        ("year-range", year.clone()),
        ("rating-range", elo.clone()),
        ("metadata-conjunction", year.and(elo).and(prefix)),
        ("negative", middle.clone().negate()),
        ("or-fallback", middle.clone().or(event)),
        ("nested-and", early.clone().and(middle.clone())),
        ("nested-and-reversed", middle.and(early)),
    ];
    if summary {
        use chessdb::material::{Count, MaterialCondition};
        let material = |condition, scope, persistence| {
            q::Expr::atom(q::RecordAtom::Exists(
                q::PositionSearch::new(
                    q::Expr::atom(q::BoardAtom::Material(condition)),
                    q::Window::new(1, 65535, persistence, MoveNumbering::Relative, scope).unwrap(),
                )
                .unwrap(),
            ))
        };
        let mut rare = MaterialCondition::default();
        rare.white.queens = Some(Count::exactly(3));
        let rare = material(rare, a, 1);
        let mut pawns = MaterialCondition::default();
        pawns.white.pawns = Some(Count::exactly(0));
        pawns.black.pawns = Some(Count::exactly(0));
        let pawns = material(pawns, a, 1);
        let bishops = MaterialCondition {
            opposite_bishops: true,
            ..Default::default()
        };
        let bishops = material(bishops, m, 2);
        let terminal_mat = material(MaterialCondition::from_board(&terminal), a, 1);
        cases.extend([
            ("material-three-queens", rare.clone()),
            ("material-pawnless", pawns.clone()),
            ("material-opposite-bishops", bishops.clone()),
            ("material-terminal-shape", terminal_mat.clone()),
            ("material-not", rare.clone().negate()),
            ("material-or", rare.clone().or(pawns)),
            ("material-and", terminal_mat.and(bishops)),
        ]);
    }
    if material_only {
        cases.retain(|(label, _)| label.starts_with("material-"));
    }
    if full_gate_only {
        cases.retain(|(label, _)| {
            matches!(
                *label,
                "persistence" | "combined" | "nested-and" | "negative" | "or-fallback"
            )
        });
    }
    if full_order_only {
        cases.retain(|(label, _)| matches!(*label, "nested-and" | "nested-and-reversed"));
    } else {
        cases.retain(|(label, _)| *label != "nested-and-reversed");
    }
    let mut reports = Vec::new();
    for (label, expr) in cases {
        let query = q::Query::new(expr);
        for total in [false, true] {
            let req = if total {
                q::PageRequest::new(25).unwrap().with_total()
            } else {
                q::PageRequest::new(25).unwrap()
            };
            let row=db.read(&c,|s|{
                let expected=s.shared_query_page_replay_control(&query,&req)?;
                let actual=s.shared_query_page_hybrid_screen(&query,&req)?;
                let production=s.shared_query_page_measured(&query,&req)?;
                if total && matches!(label,"early"|"middle"|"terminal"|"all-branches"|"combined"|"event-exact"|"event-prefix"|"year-range"|"rating-range"|"metadata-conjunction"|"nested-and"){
                    assert!(expected.page.exact_total.is_some_and(|n|n>0),"positive source-derived case unexpectedly empty: {label}");
                }
                assert_eq!(actual.page,expected.page,"{label}");assert_eq!(production.page,expected.page,"{label}");
                if full_order_only{assert_eq!(s.shared_query_page_adaptive_order(&query,&req)?.page,expected.page);if total{let count=q::PageRequest::count_only();assert_eq!(s.shared_query_page_adaptive_order(&query,&count)?.page,s.shared_query_page_replay_control(&query,&count)?.page);}}
                if total{
                    let count=q::PageRequest::count_only();
                    assert_eq!(s.shared_query_page_hybrid_screen(&query,&count)?.page,s.shared_query_page_replay_control(&query,&count)?.page);
                }
                if let Some(reference)=&reference{
                    reference.read(&c,|r|{
                        let p=r.shared_query_page_measured(&query,&req)?.page;
                        assert_eq!(r.shared_query_page_full_next(&query,&req)?.page,p);
                        if total{let count=q::PageRequest::count_only();assert_eq!(r.shared_query_page_full_next(&query,&count)?.page,r.shared_query_page_replay_control(&query,&count)?.page);}
                        if let Some(cursor)=p.next.clone(){let next=req.clone().after(cursor);assert_eq!(r.shared_query_page_full_next(&query,&next)?.page,r.shared_query_page_measured(&query,&next)?.page);}
                        assert_eq!(p.ids,expected.page.ids,"reference {label}");
                        assert_eq!(p.exact_total,expected.page.exact_total);
                        assert_eq!(p.next.is_some(),expected.page.next.is_some());
                        if let (Some(a),Some(b))=(expected.page.next.clone(),p.next){
                            let x=s.shared_query_page_hybrid_screen(&query,&req.clone().after(a))?.page;
                            let y=r.shared_query_page_measured(&query,&req.clone().after(b))?.page;
                            assert_eq!(x.ids,y.ids);assert_eq!(x.exact_total,y.exact_total);
                        }Ok(())
                    })?;
                }

                if let Some(cursor)=expected.page.next.clone(){
                    let next=req.clone().after(cursor);
                    assert_eq!(s.shared_query_page_hybrid_screen(&query,&next)?.page,s.shared_query_page_replay_control(&query,&next)?.page);
                }
                let mut pairs=Vec::new();
                for i in 0..repeats{
                    let mut pair=Vec::new();
                    for mode in if i%2==0{[0,1,2]}else{[2,1,0]}{
                        let start=Instant::now();let out=match mode{
                            0=>s.shared_query_page_replay_control(&query,&req)?,
                            1=>s.shared_query_page_hybrid_screen(&query,&req)?,
                            _=>s.shared_query_page_measured(&query,&req)?,
                        };
                        let ns=start.elapsed().as_nanos()as u64;assert_eq!(out.page,expected.page);
                        pair.push(json!({"mode":mode,"ns":ns,"replayed":out.diagnostics.replayed_records}));
                    }
                    if full_order_only{
                        let start=Instant::now();let out=s.shared_query_page_adaptive_order(&query,&req)?;let ns=start.elapsed().as_nanos()as u64;
                        assert_eq!(out.page,expected.page);
                        pair.push(json!({"mode":5,"ns":ns,"replayed":out.diagnostics.replayed_records}));
                    }
                    if let Some(reference)=&reference{
                        for mode in if i%2==0{[3,4]}else{[4,3]}{
                            let start=Instant::now();let p=reference.read(&c,|r|if mode==3{r.shared_query_page_measured(&query,&req)}else{r.shared_query_page_full_next(&query,&req)})?;let ns=start.elapsed().as_nanos()as u64;
                            assert_eq!(p.page.ids,expected.page.ids);assert_eq!(p.page.exact_total,expected.page.exact_total);
                            pair.push(json!({"mode":mode,"ns":ns,"replayed":p.diagnostics.replayed_records}));
                        }
                    }
                    if i>0{pairs.push(pair);}
                }
                Ok(json!({"case":label,"counted":total,"exact_total":expected.page.exact_total,
                    "control_replayed":expected.diagnostics.replayed_records,"hybrid_replayed":actual.diagnostics.replayed_records,"summary_records":actual.diagnostics.summary_records,"summary_decided":actual.diagnostics.summary_decided,"pairs":pairs}))
            }).unwrap();
            reports.push(row);
        }
    }
    use chessdb_exec::query::ExplorerOutput;
    let mut explorer = Vec::new();
    for (label, board) in opening_targets
        .into_iter()
        .filter(|_| !material_only && !full_gate_only && !full_order_only)
    {
        let target = q::ExactPosition::from_board(&board);
        for filtered in [false, true] {
            let expr = if filtered {
                q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                    field: q::TextField::Event,
                    mode: chessdb::text::TextMatch::Exact,
                    value: event_name.clone(),
                }))
            } else {
                q::Expr::True
            };
            let query = q::Query::new(expr).with_sort(q::Sort::StrongestDescending);
            let req = q::PageRequest::new(25).unwrap().with_total();
            let row=db.read(&c,|s|{
                let expected=s.shared_opening_page_replay_control(&query,&target,&req)?;
                if matches!(label,"early"|"middle"|"terminal"){assert!(expected.total>0,"source-derived explorer empty: {label}");}
                let (actual,indexed,examined)=s.shared_opening_hybrid_screen(&query,&target,&req,ExplorerOutput::Combined)?;
                assert_eq!(actual,expected,"explorer {label}");
                if let Some(reference)=&reference{
                    reference.read(&c,|r|{
                        let p=r.shared_opening_page_measured(&query,&target,&req)?.0;
                        assert_eq!(p.rows,expected.rows);assert_eq!(p.continuations,expected.continuations);assert_eq!(p.total,expected.total);
                        assert_eq!(p.page.ids,expected.page.ids);assert_eq!(p.page.exact_total,expected.page.exact_total);
                        if let (Some(a),Some(b))=(expected.page.next.clone(),p.page.next){
                            let x=s.shared_opening_hybrid_screen(&query,&target,&req.clone().after(a),ExplorerOutput::Combined)?.0;
                            let y=r.shared_opening_page_measured(&query,&target,&req.clone().after(b))?.0;
                            assert_eq!(x.rows,y.rows);assert_eq!(x.continuations,y.continuations);assert_eq!(x.total,y.total);
                        }Ok(())
                    })?;
                }

                let (stats,_,_)=s.shared_opening_hybrid_screen(&query,&target,&req,ExplorerOutput::Statistics)?;
                assert_eq!(stats.into_statistics(&query,&target),s.shared_opening_statistics(&query,&target)?);
                let (rows,_,_)=s.shared_opening_hybrid_screen(&query,&target,&req,ExplorerOutput::Rows)?;
                assert_eq!(rows.into_rows(),s.shared_opening_rows(&query,&target,&req)?);
                if let Some(cursor)=expected.page.next.clone(){
                    let next=req.clone().after(cursor);
                    let (next_page,_,_)=s.shared_opening_hybrid_screen(&query,&target,&next,ExplorerOutput::Combined)?;
                    assert_eq!(next_page,s.shared_opening_page_replay_control(&query,&target,&next)?);
                }
                let mut pairs=Vec::new();
                for i in 0..repeats{
                    let mut pair=Vec::new();
                    for mode in if i%2==0{[0,1,2]}else{[2,1,0]}{
                        let start=Instant::now();
                        let page=match mode{
                            0=>s.shared_opening_page_replay_control(&query,&target,&req)?,
                            1=>s.shared_opening_hybrid_screen(&query,&target,&req,ExplorerOutput::Combined)?.0,
                            _=>s.shared_opening_page_measured(&query,&target,&req)?.0,
                        };
                        let ns=start.elapsed().as_nanos()as u64;
                        assert_eq!(page,expected);
                        pair.push(json!({"mode":mode,"ns":ns}));
                    }
                    if let Some(reference)=&reference{
                        let start=Instant::now();let p=reference.read(&c,|r|r.shared_opening_page_measured(&query,&target,&req))?.0;let ns=start.elapsed().as_nanos()as u64;
                        assert_eq!(p.rows,expected.rows);assert_eq!(p.continuations,expected.continuations);assert_eq!(p.total,expected.total);
                        pair.push(json!({"mode":3,"ns":ns}));
                    }
                    if i>0{pairs.push(pair);}
                }
                Ok(json!({"case":label,"metadata_filtered":filtered,"total":expected.total,"examined":examined,"indexed":indexed,"pairs":pairs}))
            }).unwrap();
            explorer.push(row);
        }
    }
    let compact = dst.with_extension("compact.pbyte");
    let hybrid_bytes = db.compact_copy(&compact).unwrap();
    db.close();
    let reopened = NativeDatabase::open_read_only(&compact, opts).unwrap();
    reopened
        .read(&c, |s| {
            assert_eq!(s.verify()?, s.verify_research_hybrid()?);
            if summary {
                assert_eq!(s.verify()?, s.verify_research_summary()?);
            }
            if metadata {
                assert_eq!(s.verify()?, s.verify_research_metadata()?);
            }
            Ok(())
        })
        .unwrap();
    reopened.close();
    println!(
        "{}",
        json!({"control_bytes":control_bytes,"hybrid_bytes":hybrid_bytes,"position_only_bytes":positions_bytes,"metadata_build_ns":metadata_build_ns,"build_ns":build_ns,"cases":reports,"explorer_cases":explorer,
        "routed":routed,"material_only":material_only,"fixtures":fixtures,"before_summary_bytes":before_summary_bytes,"summary_build_ns":summary_build_ns,"reference_bytes":reference_path.map(|p|std::fs::metadata(p).unwrap().len()),"samples":repeats-1,"hot_keys":hot_keys,"auto_hot":auto_hot,"scale_screen":scale,"scope":"experimental native query and explorer gates; fixed or learned hot selection, same-snapshot semantic screen; not full release qualification"})
    );
}
