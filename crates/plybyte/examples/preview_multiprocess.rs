//! Public API multi-process acceptance helper. Each invocation owns its
//! native environment; no private engine APIs, no unbounded test workers.
use plybyte::research::*;
use plybyte::*;
use std::{
    path::Path,
    time::{Duration, Instant},
};
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
fn q() -> Query {
    Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    }
}
fn page() -> PageRequest {
    PageRequest {
        limit: 25,
        after: None,
        exact_total: true,
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    if a.len() != 3 {
        return Err("mode database coordination-directory".into());
    }
    let mode = a[0].to_str().ok_or("mode")?;
    let path = Path::new(&a[1]);
    let dir = Path::new(&a[2]);
    let opts = NativeOptions {
        max_read_age: Duration::from_secs(120),
        ..Default::default()
    };
    let c = Cancel::default();
    let db = if matches!(mode, "hold" | "reader") {
        NativeDatabase::open_read_only(path, opts)?
    } else {
        NativeDatabase::open(path, opts)?
    };
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let start = Instant::now();
    let output=match mode{
        "hold"=>{
            db.read(&c,|s|{
                let sid=s.id();let n=s.count()?;let stats=s.aggregate(&q())?;
                let first=s.record(GameId(1))?;
                std::fs::write(dir.join("held.json"),serde_json::to_vec(&sid).map_err(io)?).map_err(io)?;
                while !dir.join("release").exists(){
                    c.check()?;if start.elapsed()>Duration::from_secs(90){return Err(Error::Cancelled);}
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert_eq!(s.id(),sid);assert_eq!(s.count()?,n);assert_eq!(s.record(GameId(1))?,first);
                assert_eq!(s.aggregate(&q())?,stats);
                Ok(serde_json::json!({"held_generation":sid,"records":n,"seconds":start.elapsed().as_secs_f64(),"old_reader_unchanged":true}))
            })?
        }
        "reader"=>{
            let mut timings=vec![];let mut observed=std::collections::BTreeSet::new();
            let f=advanced::FragmentQuery{look_for:advanced::parse_fragment("Pd4")?,..Default::default()};
            while !dir.join("stop").exists(){
                if start.elapsed()>Duration::from_secs(110){return Err("reader deadline".into());}
                let t=Instant::now();
                db.read(&c,|s|{
                    let n=s.count()?;let sid=s.id();
                    let p=s.page(&Query{filter:Filter::All,position:None,sort:Sort::Id},&page())?;
                    assert_eq!(p.exact_total,Some(n));
                    let _opening=s.aggregate(&q())?;
                    let hits=s.fragment_page(&f,&Filter::All,&advanced::Criteria::default(),Occurrences::FirstPerGame,&page())?;
                    assert!(hits.exact_total.unwrap()<=n);
                    assert_eq!(s.count()?,n);assert_eq!(s.id(),sid);
                    observed.insert(sid.generation);
                    Ok(())
                })?;
                timings.push(t.elapsed().as_micros());
                if timings.len()==1{std::fs::write(dir.join(format!("reader-{}.ready",std::process::id())),b"ready")?;}
            }
            serde_json::json!({"read_us":timings,"generations":observed})
        }
        "writer"=>{
            eprintln!("writer opened");
            let before=db.allocated_bytes();
            let mut sid=db.snapshot_id()?;
            let template=db.read(&c,|s|s.record(GameId(1)))?;
            let first_new=db.read(&c,|s|s.page(&Query{filter:Filter::All,position:None,sort:Sort::Id},&PageRequest{limit:1,after:None,exact_total:true}))?.exact_total.unwrap()+1;
            let mut timings=vec![];let mut inserted=vec![];
            for i in 0..96 {
                let mut r=template.clone();
                r.game.header.white_elo=Fact::Value(1800+i as u32);
                r.game.line.initial_comments.push(format!("multiprocess {i}"));
                let changes=if i<32{(0..4).map(|_|Mutation::InsertRecord(r.clone())).collect()}
                    else if i<64{vec![Mutation::ReplaceRecord(r)]}
                    else{vec![Mutation::Delete(inserted[(i-64) as usize])]};
                eprintln!("write batch {i} begin");
                let t=Instant::now();let (next,ids)=db.commit(sid,changes,&c)?;
                sid=next;inserted.extend(ids);
                timings.push(t.elapsed().as_micros());
                if i==0{std::fs::write(dir.join("first-commit"),b"ready")?;}
                std::thread::sleep(Duration::from_millis(30));
                if start.elapsed()>Duration::from_secs(75){return Err("writer deadline".into());}
            }
            assert_eq!(inserted.first(),Some(&GameId(first_new)));
            serde_json::json!({"write_us":timings,"snapshot":sid,"allocated_before":before,"allocated_after":db.allocated_bytes(),"inserted":inserted.len(),"deleted":32})
        }
        "stale"=>{
            let expected:Snapshot=serde_json::from_slice(&std::fs::read(dir.join("held.json"))?)?;
            assert!(matches!(db.commit(expected,vec![Mutation::Delete(GameId(1))],&c),Err(Error::Conflict)));
            serde_json::json!({"stale_writer_rejected":true})
        }
        "cancel"=>{
            let token=Cancel::default();
            let mut visited=0;
            let f=advanced::FragmentQuery{look_for:advanced::parse_fragment("Pe2")?,first:1,last:1,..Default::default()};
            let result=db.read(&token,|s|{
                s.fragment(&f,&Filter::All,&advanced::Criteria::default(),Occurrences::FirstPerGame,|_,_|{
                    visited+=1;token.cancel();token.check()
                })
            });
            assert_eq!(result,Err(Error::Cancelled));
            assert!(visited>0);
            serde_json::json!({"cancelled":true})
        }
        _=>return Err("unknown mode".into())
    };
    db.close();
    println!("{output}");
    Ok(())
}
