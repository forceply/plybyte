//! A05: same-snapshot query execution, only storage access differs.
use chessdb::{query as q, MoveNumbering};
use gigachess::{Board, Move};
use plybyte_core::{Cancel, GameId, Start};
use plybyte_native::{NativeDatabase, NativeOptions};
use serde_json::json;
use std::{
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};
fn exact(board: &Board) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(board))),
            q::Window::new(1, 65535, 1, MoveNumbering::Fen, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    ))
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let db = NativeDatabase::open_read_only(
        Path::new(&args[1]),
        NativeOptions {
            max_read_age: Duration::from_secs(900),
            ..Default::default()
        },
    )
    .unwrap();
    let c = Cancel::default();
    let cases = db
        .read(&c, |s| {
            let root = Board::startpos();
            let view = s.mainline(GameId(1))?;
            let mut b = view.start().board()?;
            let mut early = b;
            let mut late = b;
            let len = view.len();
            for (i, w) in view.moves().enumerate() {
                b.play(Move::from_word(w)).unwrap();
                if i == 0 {
                    early = b;
                }
                if i == len / 2 {
                    late = b;
                }
            }
            let absent = Start::Fen {
                fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
                chess960: false,
            }
            .board()
            .unwrap();
            let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                field: q::TextField::Event,
                mode: chessdb::text::TextMatch::Exact,
                value: "Event07".into(),
            }));
            Ok(vec![
                ("root", exact(&root)),
                ("early", exact(&early)),
                ("middle", exact(&late)),
                ("terminal", exact(&b)),
                ("kings-only", exact(&absent)),
                ("combined", exact(&early).and(event)),
                (
                    "sparse-combined",
                    exact(&late).and(q::Expr::atom(q::RecordAtom::Metadata(
                        q::MetadataAtom::Text {
                            field: q::TextField::White,
                            mode: chessdb::text::TextMatch::Exact,
                            value: s.header(GameId(1))?.white.name.unwrap_or_default(),
                        },
                    ))),
                ),
                ("negative", exact(&late).negate()),
            ])
        })
        .unwrap();
    let mut reports = Vec::new();
    for (label, expr) in cases {
        let query = q::Query::new(expr);
        for total in [false, true] {
            let req = if total {
                q::PageRequest::new(25).unwrap().with_total()
            } else {
                q::PageRequest::new(25).unwrap()
            };
            let result=db.read(&c,|s|{
                let control=s.shared_query_page_replay_control(&query,&req)?;
                let candidate=s.shared_query_page_ordered_screen(&query,&req)?;
                assert_eq!(s.shared_query_page_compact_next(&query,&req)?.page,control.page);
                assert_eq!(s.shared_query_page_measured(&query,&req)?.page,control.page);
                assert_eq!(candidate.page,control.page,"{label}");
                // Compare resumed page independently, if available.
                if let Some(next)=control.page.next.clone(){
                    let next_req=req.clone().after(next);
                    assert_eq!(s.shared_query_page_ordered_screen(&query,&next_req)?.page,
                        s.shared_query_page_replay_control(&query,&next_req)?.page);
                    assert_eq!(s.shared_query_page_compact_next(&query,&next_req)?.page,s.shared_query_page_replay_control(&query,&next_req)?.page);
                }
                let mut paired=Vec::new();
                for r in 0..31{
                    let mut pair=Vec::new();
                    for n in 0..4{
                        let mode=(n+r)%4;
                        let t=Instant::now();
                        let out=black_box(match mode{
                            0=>s.shared_query_page_replay_control(&query,&req)?,
                            1=>s.shared_query_page_measured(&query,&req)?,
                            2=>s.shared_query_page_ordered_screen(&query,&req)?,
                            _=>s.shared_query_page_compact_next(&query,&req)?,
                        });
                        let ns=t.elapsed().as_nanos() as u64;
                        assert_eq!(out.page,control.page);
                        pair.push(json!({"mode":mode,"ns":ns}));
                    }
                    if r>0{paired.push(pair);}
                }
                Ok(json!({"label":label,"counted":total,"total":control.page.exact_total,"ids":control.page.ids.iter().map(|x|x.0).collect::<Vec<_>>(),"paired_samples":paired}))
            }).unwrap();
            reports.push(result);
        }
    }
    println!(
        "{}",
        json!({"cases":reports,"scope":"four-arm native Compact scan: replay control, current native, prior ordered, bounded sparse fallback and shared facts; no production planner changes"})
    );
}
