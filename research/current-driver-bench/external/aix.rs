// External adapter executed only with the pinned Aix pgn-to-aix crate and
// matching DuckDB library. Uses the real released aixchess extension.
use duckdb::{Config,Connection};
use std::{time::Instant,env};
fn main(){
 let a:Vec<_>=env::args().collect();
 let cfg=Config::default().allow_unsigned_extensions().unwrap();
 let t=Instant::now();let db=Connection::open_with_flags(&a[1],cfg).unwrap();
 let version:String=db.query_row("SELECT version()",[],|r|r.get(0)).unwrap();
 assert_eq!(version,"v2.0.0","extension ABI");
 eprintln!("DuckDB runtime {version}");
 db.execute_batch(&format!("SET threads=4; LOAD '{}';",a[2].replace("'","''"))).unwrap();
 let open=t.elapsed().as_nanos();
 let root="rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
 let e4="rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
 let mut parts=Vec::new();
 for (label,filter) in [("all","true".into()),("event","event = 'Event07'".into()),("root",format!("matches_fen(movedata, '{root}', fen)")),("e4",format!("matches_fen(movedata, '{e4}', fen)"))]{
  let sql=format!("WITH m AS MATERIALIZED (SELECT rowid+1 AS id FROM games WHERE {filter}) SELECT count(*), coalesce((SELECT string_agg(id::VARCHAR, ',' ORDER BY id) FROM (SELECT id FROM m ORDER BY id LIMIT 25)), '') FROM m");
  let mut samples=Vec::new();let mut expected=None;
  for r in -1..15{
   let t=Instant::now();let (count,ids):(i64,String)=db.query_row(&sql,[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();let elapsed=t.elapsed().as_nanos();
   let value=format!("[{count},[{ids}]]");
   if r<0{expected=Some(value);}else{assert_eq!(expected.as_ref().unwrap(),&value);samples.push(elapsed);}
  }
  parts.push(format!("\"{label}\":{{\"output\":{},\"samples_ns\":{:?}}}",expected.unwrap(),samples));
 }
 println!("{{\"engine\":\"en-croissant-aix\",\"open_ns\":{open},\"results\":{{{}}}}}",parts.join(","));
}
