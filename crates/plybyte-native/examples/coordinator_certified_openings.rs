//! Actual native read transaction + shared prepared builder consumer.
//! Separate admission cost from checked and certified replay; no cache
//! escapes a snapshot. This is diagnostic, not a production fast path.
use chessdb::{query as q, read::PreparedOpeningExplorer};
use gigachess::{Board, Move};
use plybyte_core::{Cancel, GameId, Start};
use plybyte_native::{NativeDatabase, NativeOptions};
use serde_json::json;
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 2);
    let db = NativeDatabase::open_read_only(
        Path::new(&args[1]),
        NativeOptions {
            max_read_age: Duration::from_secs(1800),
            ..Default::default()
        },
    )
    .unwrap();
    let c = Cancel::default();
    let result=db.read(&c,|s| {
        let t=Instant::now();
        let verified=s.verify()?;
        let verify_ns=t.elapsed().as_nanos() as u64;
        let mut boards=Vec::new();
        let mut selected=None;
        for id in 1..=s.count()?.min(10000) {
            let v=s.mainline(GameId(id))?;
            if *v.start()!=Start::Standard || v.len()<40 {continue;}
            let mut b=Board::startpos();
            let n=v.len();
            for (i,w) in v.moves().enumerate() {
                b.play_checkered(Move::from_word(w)).unwrap();
                if [1,n/2,n].contains(&(i+1)) {boards.push(b);}
            }
            selected=Some(id);
            break;
        }
        assert_eq!(boards.len(),3);

        // Known legal minimal material absent from ordinary corpus is
        // tested explicitly rather than assuming synthetic impossibility.
        let absent=Start::Fen{fen:"8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),chess960:false}.board()?;
        boards.push(absent);
        let targets:Vec<_>=boards.iter().map(q::ExactPosition::from_board).collect();
        let query=q::Query::new(q::Expr::True);
        let req=q::PageRequest::new(25).unwrap().with_total();
        let mut oracle=Vec::new();
        for target in &targets {
            oracle.push(s.shared_opening_page_replay_control(&query,target,&req)?);
        }
        assert!(oracle[0].total>1 && oracle[1].total>0 && oracle[2].total>0);
        assert_eq!(oracle[3].total,0);
        let mut controls=Vec::new();
        for target in &targets {
            controls.push(s.prepare_opening(&query,target,Default::default())?);
        }
        let mut samples=Vec::new();
        for width in [1,4] {
            for block in 0..=30 {
                // Isolate the new checked proof against checked separate,
                // checked fused and the already qualified certified fused.
                let mut order=[0u8,3,4,5];
                order.rotate_left(block%4);
                if block%8>=4 {order.reverse();}
                for mode in order {
                    let subset=if width==1 {&targets[1..2]}else{&targets[..]};
                    let t=Instant::now();
                    let (handles,metrics)=s.research_certified_openings(subset,mode)?;
                    let prepare_ns=t.elapsed().as_nanos() as u64;
                    for (i,(p,target)) in handles.iter().zip(subset).enumerate() {
                        let expected=&oracle[if width==1 {1}else{i}];
                        let stats=s.prepared_opening_statistics(p)?;
                        let page=s.prepared_opening_rows(p,&query,target,&req)?;
                        assert_eq!(s.prepared_opening_count(p)?,expected.total);
                        assert_eq!(stats.continuations,expected.continuations);
                        assert_eq!(page.page,expected.page);
                        assert_eq!(page.rows,expected.rows);
                        if block==0 {
                            let full=q::PageRequest::new(1000).unwrap().with_total();
                            let mut current=Some(full.clone());
                            let mut visited=0u64;
                            while let Some(r)=current {
                                let a=s.prepared_opening_rows(p,&query,target,&r)?;
                                let control=s.prepared_opening_rows(&controls[if width==1 {1}else{i}],&query,target,&r)?;
                                assert_eq!(a.page,control.page);assert_eq!(a.rows,control.rows);
                                visited+=a.rows.len() as u64;
                                current=a.page.next.clone().map(|cursor|full.clone().after(cursor));
                            }
                            assert_eq!(visited,expected.total);
                            if let Some(cursor)=page.page.next.clone() {
                                let next=req.clone().after(cursor);
                                let a=s.prepared_opening_rows(p,&query,target,&next)?;
                                let b=s.shared_opening_page_replay_control(&query,target,&next)?;
                                assert_eq!(a.page,b.page);assert_eq!(a.rows,b.rows);
                            }
                        }
                    }
                    if block>0 {
                        samples.push(json!({"block":block,"targets":width,"mode":mode,
                            "prepare_ns":prepare_ns,"metrics":metrics}));
                    }
                }
            }
        }
        Ok(json!({"verified_records":verified,"preverify_ns":verify_ns,"sample_game":selected,
            "target_counts":oracle.iter().map(|x|x.total).collect::<Vec<_>>(),"samples":samples,
            "scope":"record-local exact mainline prepared consumer; admission-inclusive; no retained certification cache"}))
    }).unwrap();
    println!("{result}");
    db.close();
}
