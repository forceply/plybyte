use brett::scid::ScidLibrary;
use std::{time::Instant,env};
fn main()->anyhow::Result<()>{
 let a:Vec<_>=env::args().collect();let t=Instant::now();let db=ScidLibrary::open(&a[1])?;
 let open=t.elapsed().as_nanos();let acc=db.accelerator().expect("Brett accelerator");
 let mut samples=Vec::new();let mut expected=String::new();
 for r in -1..15{
  let t=Instant::now();
  let id=db.event_id_for_title("Event07").expect("event");
  let posting=acc.event_games(id);let ids:Vec<_>=posting.iter().take(25).map(|i|i+1).collect();
  let n=posting.len();let elapsed=t.elapsed().as_nanos();
  let v=format!("[{n},{ids:?}]");
  if r<0{expected=v;}else{assert_eq!(expected,v);samples.push(elapsed);}
 }
 println!("{{\"engine\":\"brett\",\"open_including_possible_accelerator_build_ns\":{open},\"results\":{{\"event\":{{\"output\":{expected},\"samples_ns\":{samples:?}}}}}}}");
 Ok(())
}
