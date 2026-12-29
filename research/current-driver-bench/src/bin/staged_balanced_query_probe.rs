use chessdb::{
    query as q,
    read::{
        OpeningCount, OpeningRows, OpeningStatistics, PreparedOpening, PreparedOpeningExplorer,
    },
    MoveNumbering,
};
use plybyte::*;
use serde_json::{json, Value};
use std::{path::Path, time::Instant};
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn values(s: &q::ExplorerStats) -> Value {
    json!([
        s.count,
        s.white_wins,
        s.black_wins,
        s.draws,
        s.both_lost,
        s.unfinished,
        s.unscored,
        s.rating_sum,
        s.rating_count
    ])
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let c = Cancel::default();
    let d = NativeDatabase::open_read_only(Path::new(&a[1]), NativeOptions::default())?;
    let s = NativeDatabase::open_read_only(Path::new(&a[2]), NativeOptions::default())?;
    let g = s.read(&c, |s| {
        for id in 1..=256 {
            let g = s.game(GameId(id))?;
            if g.start == Start::Standard && g.line.moves.len() >= 32 {
                return Ok(g);
            }
        }
        Err(Error::NotFound)
    })?;
    let mut b = g.start.board()?;
    let mut targets = vec![("root".to_owned(), b)];
    for (i, m) in g.line.moves.iter().take(32).enumerate() {
        b.play(gigachess::Move::from_word(m.word)).unwrap();
        if [1, 3, 7, 15, 23, 31].contains(&i) {
            targets.push((format!("ply{}", i + 1), b));
        }
    }
    let e4 = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    }
    .board()?;
    targets.push(("e4".into(), e4));
    let all = q::Query::new(q::Expr::True);
    let req = q::PageRequest::new(20).unwrap().with_total();
    for (label, b) in targets {
        let target = q::ExactPosition::from_board(&b);
        let pos = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Exact(target.clone())),
                q::Window::new(
                    1,
                    u16::MAX,
                    1,
                    MoveNumbering::Relative,
                    q::VariationScope::Mainline,
                )
                .unwrap(),
            )
            .unwrap(),
        )));
        for op in ["positions", "opening", "prepared"] {
            let mut result = None;
            let mut r = [Vec::new(), Vec::new()];
            let mut diags = [None, None];
            for i in 0..8 {
                for arm in [i % 2, 1 - i % 2] {
                    let db = [&d, &s][arm];
                    let t = Instant::now();
                    let (out,diag)=match op{"positions"=>db.read(&c,|s|{let p=s.shared_query_page_measured(&pos,&req)?;Ok((json!([p.page.ids,p.page.exact_total]),json!({"matches":p.diagnostics.matches,"eligible_headers":p.diagnostics.eligible_headers,"replayed_records":p.diagnostics.replayed_records})))})?,"opening"=>db.read(&c,|s|{let n=s.opening_count(&all,&target)?;let st=s.opening_statistics(&all,&target)?;let p=s.opening_rows(&all,&target,&req)?;Ok((json!([n,st.continuations.iter().map(|(m,v)|(m,values(v))).collect::<Vec<_>>(),p.page.ids,p.page.exact_total]),json!(null)))})?,_=>db.read(&c,|s|{let p=s.prepare_opening(&all,&target,Default::default())?;let n=s.prepared_opening_count(&p)?;let st=s.prepared_opening_statistics(&p)?;let page=s.prepared_opening_rows(&p,&all,&target,&req)?;Ok((json!([n,st.continuations.iter().map(|(m,v)|(m,values(v))).collect::<Vec<_>>(),page.page.ids,page.page.exact_total]),json!({"retained_bytes":p.retained_bytes()})))})?};
                    r[arm].push(ns(t));
                    diags[arm] = Some(diag);
                    if let Some(ref old) = result {
                        assert_eq!(&out, old)
                    } else {
                        result = Some(out)
                    }
                }
            }
            println!(
                "{}",
                json!({"position":label,"fen":b.to_fen(),"op":op,"count":result.as_ref().unwrap().get(if op=="positions"{1}else{0}),"direct_ns":r[0],"staged_ns":r[1],"diag":diags})
            );
        }
    }
    d.close();
    s.close();
    Ok(())
}
