//! Native parallel read/write trace. Two games are changed atomically; each
//! reader must see a single generation, never a mixed pair.
use plybyte_core::{Game, GameId};
use plybyte_transactional_experiments::{self as s, Result};
use serde_json::json;
use std::{
    sync::{Arc, Barrier},
    time::Instant,
};
fn game(id: u64, generation: u64) -> Game {
    let mut g = plybyte_conformance::sample_game();
    g.header.id = GameId(id);
    g.header.white.name = Some(format!("Player {generation}"));
    g
}
fn changes(generation: u64) -> Result<Vec<s::Change>> {
    Ok(vec![
        s::put(&game(1, generation))?,
        s::put(&game(2, generation))?,
    ])
}
fn stats(mut v: Vec<u64>) -> serde_json::Value {
    v.sort_unstable();
    let pct = |p: usize| v[(v.len() * p).div_ceil(100) - 1];
    json!({"samples":v.len(),"median_ns":pct(50),"p95_ns":pct(95),"p99_ns":pct(99),"raw_ns":v})
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let engine = format!("{}+idx", a[1]);
    let root = std::path::Path::new(&a[2]);
    assert!(!root.exists());
    std::fs::create_dir(root)?;
    for (label, read_per_thread) in [("90_10", 450), ("50_50", 50)] {
        let mut writer = s::open(&engine, &root.join(label))?;
        writer.apply(&changes(0)?, true)?;
        let barrier = Arc::new(Barrier::new(3));
        let t = Instant::now();
        let (reads, writes) = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for _ in 0..2 {
                let r = writer.fork_reader().unwrap();
                let b = barrier.clone();
                handles.push(scope.spawn(move || {
                    let mut samples = Vec::new();
                    b.wait();
                    for _ in 0..read_per_thread {
                        let t = Instant::now();
                        let vals = r.read_batch(&[GameId(1), GameId(2)]).unwrap();
                        samples.push(t.elapsed().as_nanos() as u64);
                        let x = s::decode_header(vals[0].as_ref().unwrap()).unwrap();
                        let y = s::decode_header(vals[1].as_ref().unwrap()).unwrap();
                        assert_eq!(x.white.name, y.white.name);
                    }
                    samples
                }));
            }
            barrier.wait();
            let mut writes = Vec::new();
            for g in 1..=100 {
                let c = changes(g).unwrap();
                let t = Instant::now();
                writer.apply(&c, true).unwrap();
                writes.push(t.elapsed().as_nanos() as u64);
            }
            let reads = handles
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect();
            (reads, writes)
        });
        let elapsed = t.elapsed().as_nanos() as u64;
        let vals = writer.read_batch(&[GameId(1), GameId(2)])?;
        for (i, v) in vals.iter().enumerate() {
            assert_eq!(s::decode(v.as_ref().unwrap())?, game(i as u64 + 1, 100));
        }
        println!(
            "{}",
            json!({"engine":engine,"trace":label,"read":stats(reads),"write":stats(writes),"elapsed_ns":elapsed,"scope":"two independent native readers, one writer; two games per transaction; tiny hot set, not representative of large-corpus concurrent workload"})
        );
    }
    Ok(())
}
