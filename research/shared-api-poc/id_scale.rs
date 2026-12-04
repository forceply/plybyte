//! Native million-result memory and streaming probe; one result mode per process.
use cbvault::{bridge::{Database,SearchContext},query::{GameDataQuery,PositionQuery,QueryPlan,SearchOptions,GameId,parse_fragment}};
use std::{time::Instant,hint::black_box};
fn main()->Result<(),Box<dyn std::error::Error>>{
    let args:Vec<_>=std::env::args().collect();
    let db=Database::open(&args[1])?;
    let workers:usize=args[2].parse()?;let mode=&args[3];let expected:u64=args[4].parse()?;
    let ctx=SearchContext::new(workers)?;
    let q=GameDataQuery{position:Some(PositionQuery{look_for:parse_fragment("Pe2")?,last:1,..Default::default()}),..Default::default()};
    let opts=SearchOptions{threads:workers,..Default::default()};
    let plan=QueryPlan::new(&db,&q)?;
    let t=Instant::now();
    match mode.as_str(){
        "narrow"=>{
            let mut ids:Vec<u32>=vec![];
            let stats=plan.visit(&ctx,opts,|id|ids.push(id))?;
            let ns=t.elapsed().as_nanos();
            assert!(stats.complete&&stats.failed==0);
            assert_eq!(ids.len()as u64,expected);
            for (i,&id) in ids.iter().enumerate(){assert_eq!(u64::from(id),i as u64+1);}
            let cap=ids.capacity()*4;
            ids.reverse();let s=Instant::now();ids.sort_unstable();let sort_ns=s.elapsed().as_nanos();
            assert!(ids.iter().enumerate().all(|(i,&id)|u64::from(id)==i as u64+1));black_box(&ids);
            println!("mode=narrow matches={expected} ns={ns} capacity_bytes={cap} sort_ns={sort_ns} replayed={}",stats.replayed);
        }
        "wide"=>{
            let mut ids:Vec<GameId>=vec![];
            let stats=plan.visit(&ctx,opts,|id|ids.push(GameId::from(id)))?;
            let ns=t.elapsed().as_nanos();
            assert!(stats.complete&&stats.failed==0);assert_eq!(ids.len()as u64,expected);
            assert!(ids.iter().enumerate().all(|(i,id)|id.0==i as u64+1));
            let cap=ids.capacity()*std::mem::size_of::<GameId>();
            ids.reverse();let s=Instant::now();ids.sort_unstable();let sort_ns=s.elapsed().as_nanos();
            assert!(ids.iter().enumerate().all(|(i,id)|id.0==i as u64+1));black_box(&ids);
            println!("mode=wide matches={expected} ns={ns} capacity_bytes={cap} sort_ns={sort_ns} replayed={}",stats.replayed);
        }
        "stream"=>{
            let mut n=0u64;
            let stats=plan.visit(&ctx,opts,|id|{n+=1;assert_eq!(u64::from(id),n);})?;
            assert!(stats.complete&&stats.failed==0);assert_eq!(n,expected);
            println!("mode=stream matches={n} ns={} capacity_bytes=0 replayed={}",t.elapsed().as_nanos(),stats.replayed);
        }
        "page"=>{
            let pages=plan.prepare_pages(&ctx,opts)?;
            let prepare=t.elapsed().as_nanos();assert_eq!(pages.count(),expected);
            assert!(pages.stats().ids.is_empty());assert!(pages.stats().complete&&pages.stats().failed==0);
            let mut max_cap=0;let mut ns=vec![];
            for offset in [0,expected/2,expected.saturating_sub(25),expected]{
                let s=Instant::now();let ids=pages.page(offset,25)?;ns.push(s.elapsed().as_nanos());
                assert_eq!(ids.len()as u64,25.min(expected-offset));
                for (i,&id) in ids.iter().enumerate(){assert_eq!(u64::from(id),offset+i as u64+1);}
                max_cap=max_cap.max(ids.capacity()*4);
            }
            assert!(matches!(pages.page_with_cancel(0,25,Some(&||true)),Err(cbvault::query::QueryError::Cancelled)));
            println!("mode=page matches={expected} prepare_ns={prepare} page_ns={ns:?} result_capacity_bytes={max_cap} replayed={}",pages.stats().replayed);
        }
        _=>return Err("mode".into()),
    }
    Ok(())
}
