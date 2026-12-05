// Copied only into a disposable CI workspace as a plybyte-native example.
// All arms use the same public semantic implementation and official LMDB.
use plybyte_core::*;
use plybyte_index_lab::advanced::{records::CompiledMetadata, CompiledFragment};
use plybyte_native::{advanced, unified_api::UnifiedLab, Mutation, NativeDatabase, NativeOptions};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    hint::black_box,
    io::Write,
    path::Path,
    sync::{mpsc, Barrier},
    time::{Duration, Instant},
};

struct HashWriter(Sha256);
impl Write for HashWriter {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl HashWriter {
    fn new() -> Self {
        Self(Sha256::new())
    }
    fn finish(self) -> String {
        format!("{:x}", self.0.finalize())
    }
}
fn digest(v: &Value) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_vec(v).unwrap()))
}
fn sample<T>(name: &str, round: usize, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let result = f();
    println!(
        "{}",
        json!({"kind":"timing","operation":name,"round":round,"ns":t.elapsed().as_nanos()})
    );
    result
}
fn query(start: Start) -> Query {
    Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(start),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    }
}
fn record_hash(db: &NativeDatabase, c: &Cancel) -> String {
    db.read(c, |s| {
        let mut h = HashWriter::new();
        s.visit(|r| {
            serde_json::to_writer(&mut h, &r).map_err(|e| Error::Io(e.to_string()))?;
            h.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))?;
            Ok(())
        })?;
        Ok(h.finish())
    })
    .unwrap()
}
fn mutate(db: &NativeDatabase, c: &Cancel) {
    let mut r = db.read(c, |s| s.record(GameId(1))).unwrap();
    r.game.header.white_elo = Some(if r.game.header.white_elo == Some(2500) {
        2501
    } else {
        2500
    });
    let sid = db.snapshot_id().unwrap();
    db.commit(sid, vec![Mutation::ReplaceRecord(r)], c).unwrap();
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let path = Path::new(&a[1]);
    let compact = Path::new(&a[2]);
    let n: u64 = a[3].parse().unwrap();
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let opts = NativeOptions {
        map_bytes: 16usize * 1024 * 1024 * 1024,
        max_read_age: Duration::from_secs(1800),
    };
    let c = Cancel::default();
    let db = NativeDatabase::open(path, opts).unwrap();
    assert_eq!(db.read(&c, |s| s.count()).unwrap(), n);
    let mut seed = 0x7c2629f_u64;
    let keys: Vec<_> = (0..1024)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            GameId(seed % n + 1)
        })
        .collect();
    let req = PageRequest {
        limit: 100,
        after: None,
        exact_total: true,
    };
    let eq = query(Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    });
    let opening = query(Start::Standard);
    let fq = advanced::FragmentQuery {
        look_for: advanced::parse_fragment("Bb5").unwrap(),
        first: 1,
        last: 40,
        ..Default::default()
    };
    let criteria = advanced::Criteria::default();
    let mut signature = None;
    // A warmup and five paired samples. Timing includes public read transaction
    // admission, decoding and semantic evaluation; hashing is outside timings
    // except the explicit streaming digest operation.
    for round in 0..6 {
        let games = sample("random-game-1024", round, || {
            db.read(&c, |s| {
                keys.iter()
                    .map(|id| s.record(*id))
                    .collect::<plybyte_core::Result<Vec<_>>>()
            })
            .unwrap()
        });
        let scanned = sample("sequential-record-scan", round, || {
            db.read(&c, |s| {
                let mut count = 0u64;
                s.visit(|r| {
                    black_box(r);
                    count += 1;
                    Ok(())
                })?;
                Ok(count)
            })
            .unwrap()
        });
        assert_eq!(scanned, n);
        let page = sample("exact-position", round, || {
            db.read(&c, |s| s.page(&eq, &req)).unwrap()
        });
        let agg = sample("opening-aggregate", round, || {
            db.read(&c, |s| s.aggregate(&opening)).unwrap()
        });
        let frag = sample("advanced-fragment", round, || {
            db.read(&c, |s| {
                s.fragment_page(&fq, &Filter::All, &criteria, Occurrences::All, &req)
            })
            .unwrap()
        });
        let sig = json!({"random":digest(&json!(games)),"scanned":scanned,"exact":digest(&json!([page.exact_total,page.rows])),"exact_total":page.exact_total,"opening":digest(&json!(agg.into_iter().collect::<Vec<_>>())),"fragment":digest(&json!([frag.exact_total,frag.rows])),"fragment_total":frag.exact_total});
        if let Some(ref expected) = signature {
            assert_eq!(&sig, expected);
        } else {
            signature = Some(sig);
        }
    }
    let before = sample("complete-record-digest", 0, || record_hash(&db, &c));
    // Each mutation is its own normal synchronous durable transaction.
    for round in 0..32 {
        sample("durable-header-mutation", round, || mutate(&db, &c));
    }
    // Hold four independent reader snapshots across a real writer commit.
    // Readiness timeout and channel release avoid a blocked barrier on error.
    sample("four-readers-one-writer", 0, || {
        let (ready_tx, ready_rx) = mpsc::channel();
        let start = Barrier::new(5);
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            let mut releases = Vec::new();
            for worker in 0..4 {
                let (release_tx, release_rx) = mpsc::channel();
                releases.push(release_tx);
                let ready = ready_tx.clone();
                let db = &db;
                let c = &c;
                let start = &start;
                let keys = &keys;
                handles.push(scope.spawn(move || {
                    start.wait();
                    db.read(c, |s| {
                        let old = s.record(GameId(1))?;
                        ready.send(worker).map_err(|e| Error::Io(e.to_string()))?;
                        release_rx
                            .recv_timeout(Duration::from_secs(90))
                            .map_err(|e| Error::Io(e.to_string()))?;
                        assert_eq!(s.record(GameId(1))?, old);
                        for id in keys.iter().skip(worker).step_by(4) {
                            black_box(s.record(*id)?);
                        }
                        Ok(())
                    })
                    .unwrap();
                }));
            }
            drop(ready_tx);
            start.wait();
            for _ in 0..4 {
                ready_rx.recv_timeout(Duration::from_secs(90)).unwrap();
            }
            mutate(&db, &c);
            for release in releases {
                release.send(()).unwrap();
            }
            for handle in handles {
                handle.join().unwrap();
            }
        });
    });
    let after = record_hash(&db, &c);
    let final_record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let verified = sample("verify", 0, || db.read(&c, |s| s.verify()).unwrap());
    assert_eq!(verified, n as usize);
    let bytes = sample("compact", 0, || db.compact_copy(compact).unwrap());
    db.close();
    let copied = NativeDatabase::open_read_only(compact, opts).unwrap();
    assert_eq!(record_hash(&copied, &c), after);
    assert_eq!(copied.read(&c, |s| s.count()).unwrap(), n);
    copied.close();
    let lab =
        UnifiedLab::open_configured(path, None, true, opts.map_bytes, opts.max_read_age).unwrap();
    let f = CompiledFragment::new(fq).unwrap();
    let m = CompiledMetadata::new(criteria).unwrap();
    let diag = lab
        .read_with_cancel(&c, |s, c| {
            s.fragment_visit_auto(
                &f,
                &Filter::All,
                &m,
                Occurrences::All,
                None,
                c,
                true,
                |id, hits| {
                    black_box((id, hits));
                    Ok(())
                },
            )
        })
        .unwrap();
    println!(
        "{}",
        json!({"kind":"profile","operation":"advanced-fragment","candidates":diag.candidates,"headers":diag.headers,"header_projections":diag.header_projections,"summaries":diag.summaries,"bodies":diag.bodies,"matches":diag.matches,"planning_ns":diag.planning_ns,"header_ns":diag.header_ns,"summary_get_ns":diag.summary_get_ns,"summary_filter_ns":diag.summary_filter_ns,"body_ns":diag.body_ns,"replay_ns":diag.replay_ns,"result_ns":diag.result_ns,"prefix_ns":diag.prefix_ns,"moves_replayed":diag.work.moves_replayed,"positions_tested":diag.work.positions_tested})
    );
    lab.close();
    println!(
        "{}",
        json!({"kind":"verification","signature":signature.unwrap(),"before":before,"after":after,"final_record":digest(&json!(final_record)),"verified":verified,"compacted_bytes":bytes,"reader_snapshot_preserved":true})
    );
}
