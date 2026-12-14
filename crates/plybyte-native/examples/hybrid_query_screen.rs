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
    assert_eq!(args.len(), 3);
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
    let start = Instant::now();
    let sid = db
        .configure_research_hybrid(db.snapshot_id().unwrap(), &[Start::Standard, e4], &c)
        .unwrap();
    let build_ns = start.elapsed().as_nanos() as u64;
    db.read(&c, |s| {
        assert_eq!(s.id(), sid);
        assert_eq!(s.verify()?, s.verify_research_hybrid()?);
        Ok(())
    })
    .unwrap();
    let m = q::VariationScope::Mainline;
    let a = q::VariationScope::AllVariations;
    let early = pos(&early, m, 1, 65535, 1);
    let middle = pos(&late, m, 1, 65535, 1);
    let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Exact,
        value: "Event07".into(),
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
                for i in 0..8{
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
    let compact = dst.with_extension("compact.pb");
    let hybrid_bytes = db.compact_copy(&compact).unwrap();
    db.close();
    let reopened = NativeDatabase::open_read_only(&compact, opts).unwrap();
    reopened
        .read(&c, |s| {
            assert_eq!(s.verify()?, s.verify_research_hybrid()?);
            Ok(())
        })
        .unwrap();
    reopened.close();
    println!(
        "{}",
        json!({"control_bytes":control_bytes,"hybrid_bytes":hybrid_bytes,"build_ns":build_ns,"cases":reports,
        "samples":7,"scope":"experimental native query gate with two fixed hot keys, validated same-snapshot page semantics; not full release qualification"})
    );
}
