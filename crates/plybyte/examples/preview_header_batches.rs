//! Paired public header-batch measurements, same pinned snapshot and order.
use plybyte::*;
use std::hint::black_box;
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("database path")?;
    let db = NativeDatabase::open_read_only(
        Path::new(&path),
        NativeOptions {
            max_read_age: Duration::from_secs(120),
            ..Default::default()
        },
    )?;
    let cancel = Cancel::default();
    let report=db.read(&cancel,|s|{
        let count=s.count()?;
        assert!(count>=10000);
        let mut seed=20261206u64;
        let mut output=vec![];
        for size in [128,256,512,1024,4096,10000]{
            let mut ids=Vec::with_capacity(size);
            for _ in 0..size{
                seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                ids.push(GameId(1+(seed>>16)%count));
            }
            let baseline=ids.iter().map(|&id|s.header(id)).collect::<Result<Vec<_>>>()?;
            assert_eq!(s.headers(&ids)?,baseline);
            let mut scalar=vec![];let mut ordered=vec![];
            for i in 0..12{
                for arm in [i%2,1-i%2]{
                    let t=Instant::now();
                    let got=if arm==0{ids.iter().map(|&id|s.header(id)).collect::<Result<Vec<_>>>()?}else{s.headers(&ids)?};
                    let ns=t.elapsed().as_nanos() as u64;
                    black_box(&got);
                    assert_eq!(got,baseline);
                    if arm==0{scalar.push(ns)}else{ordered.push(ns)}
                }
            }
            output.push(serde_json::json!({"size":size,"scalar_ns":scalar,"ordered_ns":ordered}));
        }
        Ok(serde_json::json!({"records":count,"snapshot":s.id(),"samples":output,"runtime":NativeDatabase::runtime_version(),"verified":true}))
    })?;
    println!("{report}");
    db.close();
    Ok(())
}
