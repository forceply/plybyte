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
    assert!(args.len() >= 3 && args.len() <= 6);
    let metadata = args.iter().skip(3).any(|x| x == "--metadata");
    let auto_hot = args.iter().skip(3).any(|x| x == "--auto-hot");
    let scale = args.iter().skip(3).any(|x| x == "--scale");
    assert!(args
        .iter()
        .skip(3)
        .all(|x| x == "--metadata" || x == "--auto-hot" || x == "--scale"));
    let repeats = if scale { 4 } else { 8 };
    let opts = NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    };
    let src = NativeDatabase::open_read_only(Path::new(&args[1]), opts).unwrap();
    let dst = PathBuf::from(&args[2]);
    let control_bytes = src.compact_copy(&dst).unwrap();
    src.close();
    let db = NativeDatabase::open(&dst, opts).unwrap();
    let c = Cancel::default();
    let (early, late, terminal) = db
        .read(&c, |s| {
            let view = s.mainline(GameId(1))?;
            let mut b = view.start().board()?;
            let mut early = b;
            let mut late = b;
            for (i, w) in view.moves().enumerate() {
                b.play(Move::from_word(w)).unwrap();
                if i == 0 {
                    early = b;
                }
                if i == view.len() / 2 {
                    late = b;
                }
            }
            Ok((early, late, b))
        })
        .unwrap();
    let root = Board::startpos();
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
        .configure_research_hybrid_auto(
            db.snapshot_id().unwrap(),
            &[Start::Standard, e4],
            if auto_hot { 512 } else { 0 },
            &c,
        )
        .unwrap();
    let build_ns = start.elapsed().as_nanos() as u64;
    let hot_keys = db.read(&c, |s| s.research_hybrid_hot_count()).unwrap();
    assert!(hot_keys >= 2 && hot_keys <= 512);

    let positions_bytes = db
        .compact_copy(&dst.with_extension("positions.pb"))
        .unwrap();
    let metadata_build_ns = if metadata {
        let t = Instant::now();
        sid = db.configure_research_metadata(sid, &c).unwrap();
        Some(t.elapsed().as_nanos() as u64)
    } else {
        None
    };

    db.read(&c, |s| {
        assert_eq!(s.id(), sid);
        assert_eq!(s.verify()?, s.verify_research_hybrid()?);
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
        value: "Event07".into(),
    }));
    let prefix = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Prefix,
        value: "Event07".into(),
    }));
    let year = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
        field: q::NumberField::Year,
        min: Some(2000),
        max: Some(2001),
    }));
    let elo = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
        side: chessdb::metadata::PlayerSide::White,
        kind: q::RatingKind::ELO,
        min: Some(2400),
        max: Some(2450),
    }));
    let cases = [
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
        ("nested-and", early.and(middle)),
    ];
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
                assert_eq!(actual.page,expected.page,"{label}");assert_eq!(production.page,expected.page,"{label}");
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
                    if i>0{pairs.push(pair);}
                }
                Ok(json!({"case":label,"counted":total,"exact_total":expected.page.exact_total,
                    "control_replayed":expected.diagnostics.replayed_records,"hybrid_replayed":actual.diagnostics.replayed_records,"pairs":pairs}))
            }).unwrap();
            reports.push(row);
        }
    }
    use chessdb_exec::query::ExplorerOutput;
    let mut explorer = Vec::new();
    for (label, board) in opening_targets {
        let target = q::ExactPosition::from_board(&board);
        for filtered in [false, true] {
            let expr = if filtered {
                q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                    field: q::TextField::Event,
                    mode: chessdb::text::TextMatch::Exact,
                    value: "Event07".into(),
                }))
            } else {
                q::Expr::True
            };
            let query = q::Query::new(expr).with_sort(q::Sort::StrongestDescending);
            let req = q::PageRequest::new(25).unwrap().with_total();
            let row=db.read(&c,|s|{
                let expected=s.shared_opening_page_replay_control(&query,&target,&req)?;
                let (actual,indexed,examined)=s.shared_opening_hybrid_screen(&query,&target,&req,ExplorerOutput::Combined)?;
                assert_eq!(actual,expected,"explorer {label}");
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
                    if i>0{pairs.push(pair);}
                }
                Ok(json!({"case":label,"metadata_filtered":filtered,"total":expected.total,"examined":examined,"indexed":indexed,"pairs":pairs}))
            }).unwrap();
            explorer.push(row);
        }
    }
    let compact = dst.with_extension("compact.pb");
    let hybrid_bytes = db.compact_copy(&compact).unwrap();
    db.close();
    let reopened = NativeDatabase::open_read_only(&compact, opts).unwrap();
    reopened
        .read(&c, |s| {
            assert_eq!(s.verify()?, s.verify_research_hybrid()?);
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
        "samples":repeats-1,"hot_keys":hot_keys,"auto_hot":auto_hot,"scale_screen":scale,"scope":"experimental native query and explorer gates; fixed or learned hot selection, same-snapshot semantic screen; not full release qualification"})
    );
}
