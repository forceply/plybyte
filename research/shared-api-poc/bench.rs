//! Calls actual CBVault native search, including native plan construction.
use cbvault::{bridge::Database,query::{self,GameDataQuery,PositionQuery,SearchOptions,Found}};
use std::{time::Instant,hint::black_box};
fn main()->Result<(),Box<dyn std::error::Error>>{
    let args:Vec<_>=std::env::args().collect();let db=Database::open(&args[1])?;
    let reps=args.get(2).map_or(9,|s|s.parse().unwrap());
    let workers=args.get(3).map_or(1,|s|s.parse().unwrap());
    let look=args.get(4).map_or("Pe4",String::as_str);
    let last=args.get(5).map_or(40,|s|s.parse().unwrap());
    let q=GameDataQuery{position:Some(PositionQuery{look_for:query::parse_fragment(look)?,last,..Default::default()}),..Default::default()};
    let opts=SearchOptions{threads:workers,..Default::default()};
    let direct=||query::search_with(&db,&q,opts);
    let expected=direct()?;assert!(expected.complete&&expected.failed==0);
    // Full ID vector emitted once; comparison checks exact identity, not counts.
    println!("ids={:?}",expected.ids);
    println!("work={},{},{}",expected.records,expected.replayed,expected.failed);
    #[cfg(feature="shared-poc")]
    fn generic<D:chessdb_core_poc::ReadSearch<GameDataQuery,Id=u32,Error=query::QueryError>>(db:&D,q:&GameDataQuery,opts:SearchOptions<'_>)->query::QueryResult<Found>{
        db.search(q,opts)
    }
    for i in 0..reps{
        let start=Instant::now();let found=black_box(direct()?);let ns=start.elapsed().as_nanos();
        assert_eq!(found,expected);println!("direct={ns}");
        #[cfg(feature="shared-poc")]
        {
            let start=Instant::now();let found=black_box(generic(&db,&q,opts)?);let ns=start.elapsed().as_nanos();
            assert_eq!(found,expected);println!("static={ns}");
        }
        let _=i;
    }
    Ok(())
}
