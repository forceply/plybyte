//! Two-reader / one-writer real-corpus workload, round-synchronized so a fast
//! reader cannot finish the entire trace before the first durable commit.
use crate::{self as s, Change, Result, Store};
use plybyte_core::GameId;
use serde_json::{json, Value};
use std::{
    sync::{Barrier, Mutex},
    time::Instant,
};
struct Round {
    ids: [GameId; 3],
    original: [Vec<u8>; 3],
    versions: [[Vec<u8>; 2]; 2],
}
fn get(c: &Change) -> (GameId, &[u8]) {
    match c {
        Change::Put(id, b) => (*id, b),
        _ => unreachable!(),
    }
}
fn summarize(mut ns: Vec<u64>) -> Value {
    ns.sort_unstable();
    let pct = |p: usize| ns[(ns.len() * p).div_ceil(100) - 1];
    json!({"samples":ns.len(),"median_ns":pct(50),"p95_ns":pct(95),"p99_ns":pct(99),"raw_ns":ns})
}
pub fn run(db: &mut dyn Store, games: &[Change]) -> Result<Value> {
    const ROUNDS: usize = 500;
    if games.len() < ROUNDS * 4 {
        return Err("concurrent corpus requires >=2000 games".into());
    }
    let mut rounds = Vec::with_capacity(ROUNDS);
    for r in 0..ROUNDS {
        // Unique pairs distributed through first half; immutable read keys
        // sampled through the second half. Both edited records share a version.
        let a = 2 * (r * (games.len() / 4) / ROUNDS);
        let keys = [
            a,
            a + 1,
            games.len() / 2 + (r * 7919) % (games.len() - games.len() / 2),
        ];
        let ids = keys.map(|i| get(&games[i]).0);
        let original = keys.map(|i| get(&games[i]).1.to_vec());
        let mut versions = [[Vec::new(), Vec::new()], [Vec::new(), Vec::new()]];
        for (v, pair) in versions.iter_mut().enumerate() {
            for (i, bytes) in pair.iter_mut().enumerate() {
                let mut g = s::decode(&original[i])?;
                // Change an indexed header field, not merely an unindexed tag.
                g.header.white.name = Some(format!("P1 concurrent edit {r} {v}"));
                *bytes = s::encode(&g)?;
            }
        }
        rounds.push(Round {
            ids,
            original,
            versions,
        });
    }
    let mut results = Vec::new();
    for (label, reads_per_round) in [("90_10", 9), ("50_50", 1)] {
        let readers = [db.fork_reader()?, db.fork_reader()?];
        let gate = Barrier::new(3);
        // Any ordinary errors are recorded and all threads still traverse
        // barriers; report after joining rather than deadlocking on error.
        let errors = Mutex::new(Vec::<String>::new());
        let start = Instant::now();
        let (reads, writes, observed) = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for reader in readers {
                let gate = &gate;
                let rounds = &rounds;
                let errors = &errors;
                handles.push(scope.spawn(move || {
                    let mut ns = Vec::new();
                    let mut observed = [0u64; 3];
                    for round in rounds {
                        gate.wait();
                        for _ in 0..reads_per_round {
                            let t = Instant::now();
                            let res = reader.read_batch(&round.ids);
                            ns.push(t.elapsed().as_nanos() as u64);
                            match res {
                                Ok(v) if v.len() == 3 => {
                                    let pair = [v[0].as_deref(), v[1].as_deref()];
                                    let expected = [
                                        [
                                            Some(round.original[0].as_slice()),
                                            Some(round.original[1].as_slice()),
                                        ],
                                        [
                                            Some(round.versions[0][0].as_slice()),
                                            Some(round.versions[0][1].as_slice()),
                                        ],
                                        [
                                            Some(round.versions[1][0].as_slice()),
                                            Some(round.versions[1][1].as_slice()),
                                        ],
                                    ];
                                    if let Some(i) = expected.iter().position(|p| *p == pair) {
                                        observed[i] += 1;
                                        if v[2].as_deref() != Some(round.original[2].as_slice()) {
                                            errors
                                                .lock()
                                                .unwrap()
                                                .push("immutable read mismatch".into());
                                        }
                                    } else {
                                        errors
                                            .lock()
                                            .unwrap()
                                            .push("torn or missing generation".into());
                                    }
                                }
                                Ok(_) => errors.lock().unwrap().push("wrong batch length".into()),
                                Err(e) => errors.lock().unwrap().push(e.to_string()),
                            }
                        }
                        gate.wait();
                    }
                    (ns, observed)
                }));
            }
            let mut writes = Vec::new();
            for round in &rounds {
                gate.wait();
                for v in &round.versions {
                    let changes = [
                        Change::Put(round.ids[0], v[0].clone()),
                        Change::Put(round.ids[1], v[1].clone()),
                    ];
                    let t = Instant::now();
                    let result = db.apply(&changes, true);
                    writes.push(t.elapsed().as_nanos() as u64);
                    if let Err(e) = result {
                        errors.lock().unwrap().push(e.to_string());
                    }
                }
                gate.wait();
            }
            let mut reads = Vec::new();
            let mut observed = [0u64; 3];
            for h in handles {
                let (ns, o) = h.join().unwrap();
                reads.extend(ns);
                for i in 0..3 {
                    observed[i] += o[i];
                }
            }
            (reads, writes, observed)
        });
        let elapsed = start.elapsed().as_nanos() as u64;
        if let Some(e) = errors
            .into_inner()
            .map_err(|_| "error lock poisoned")?
            .first()
        {
            return Err(e.clone().into());
        }
        let mut restore = Vec::with_capacity(ROUNDS * 2);
        for r in &rounds {
            let final_pair = db.read_batch(&r.ids[..2])?;
            for i in 0..2 {
                if final_pair[i].as_deref() != Some(r.versions[1][i].as_slice()) {
                    return Err("acknowledged final version missing".into());
                }
                restore.push(Change::Put(r.ids[i], r.original[i].clone()));
            }
        }
        for c in restore.chunks(500) {
            db.apply(c, true)?;
        }
        results.push(json!({"trace":label,"rounds":ROUNDS,"read":summarize(reads),"write":summarize(writes),"elapsed_ns":elapsed,"observed_original_intermediate_final":observed,"scope":"two native readers, one writer; batch reads of three keys, commits of two edited keys; barrier per round; no pacing/think time; excludes decode and setup"}));
    }
    Ok(json!(results))
}
