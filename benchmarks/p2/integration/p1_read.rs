// Native read comparison using P1's exact published Store and PBX2 codec.
// Run inside isolated integration checkout, not a writable production database.
use plybyte_conformance::filter;
use plybyte_core::*;
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use plybyte_transactional_experiments as p1;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, hint::black_box, path::Path, time::Instant};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Samples = BTreeMap<String, Vec<u64>>;
fn timed<T>(s: &mut Samples, name: &str, f: impl FnOnce() -> R<T>) -> R<T> {
    let t = Instant::now();
    let x = f()?;
    s.entry(name.into())
        .or_default()
        .push(t.elapsed().as_nanos() as u64);
    Ok(x)
}
fn hash<T: serde::Serialize>(h: &mut Sha256, x: &T) -> R<()> {
    let b = serde_json::to_vec(x)?;
    h.update((b.len() as u64).to_le_bytes());
    h.update(b);
    Ok(())
}
fn size(p: &Path) -> R<u64> {
    if p.is_file() {
        return Ok(p.metadata()?.len());
    }
    let mut n = 0;
    for e in std::fs::read_dir(p)? {
        n += size(&e?.path())?;
    }
    Ok(n)
}
fn selected(h: Header, f: &Filter, top: &mut BTreeMap<(bool, u16, u64), Header>, count: &mut u64) {
    if filter(&h, f) {
        *count += 1;
        let key = (
            h.date.year.is_none(),
            u16::MAX - h.date.year.unwrap_or_default(),
            h.id.0,
        );
        top.insert(key, h);
        if top.len() > 50 {
            top.pop_last();
        }
    }
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    if a.get(1).is_some_and(|s| s == "--open-only") {
        let path = Path::new(&a[3]);
        let t = Instant::now();
        let h = if a[2] == "packed" {
            Sealed::open_with(path, ReadStrategy::Buffered)?.header(GameId(1))?
        } else {
            let (r, _) = p1::open_readonly(&a[2], path)?;
            p1::decode_header(&r.get(GameId(1))?.ok_or("missing first header")?)?
        };
        println!(
            "{}",
            serde_json::json!({"id":h.id,"ns":t.elapsed().as_nanos() as u64})
        );
        return Ok(());
    }
    let root = Path::new(&a[1]);
    let scratch = Path::new(&a[2]);
    let engine = &a[3];
    std::fs::create_dir(scratch)?;
    let path = scratch.join("engine");
    let source = Sealed::open_with(root, ReadStrategy::Buffered)?;
    let c = Cancel::default();
    let mut w = p1::open(engine, &path)?;
    let mut changes = Vec::with_capacity(1000);
    let mut source_digest = Sha256::new();
    let mut failure = None;
    let t = Instant::now();
    source
        .stream(&c, &mut |g| {
            let res = (|| -> R<()> {
                hash(&mut source_digest, &g)?;
                changes.push(p1::put(&g)?);
                if changes.len() == 1000 {
                    w.import_fresh(&changes)?;
                    changes.clear();
                }
                Ok(())
            })();
            if let Err(e) = res {
                failure = Some(e.to_string());
                return Err(Error::Cancelled);
            }
            Ok(())
        })
        .map_err(|e| failure.unwrap_or_else(|| e.to_string()))?;
    if !changes.is_empty() {
        w.import_fresh(&changes)?;
    }
    drop(w);
    let import_ns = t.elapsed().as_nanos() as u64;
    let closed_bytes = size(scratch)?;
    // No source mutating APIs are invoked after this point. P1 2.6 redb
    // has no native OS-read-only open; its result is labeled accordingly.
    let (mut r, native_readonly) = p1::open_readonly(engine, &path)?;
    assert_eq!(r.indexed(), engine.ends_with("+idx"));
    assert!(
        r.apply(&[], true).is_err(),
        "read-only wrapper permitted writes"
    );
    let mut digest = Sha256::new();
    let mut n = 0u64;
    r.scan(&mut |id, b| {
        let g = p1::decode(b)?;
        assert_eq!(id, g.header.id);
        hash(&mut digest, &g)?;
        n += 1;
        Ok(())
    })?;
    assert_eq!(n, source.count());
    assert_eq!(digest.finalize()[..], source_digest.finalize()[..]);
    let mut seed = 0x504c59u64;
    let mut ids = Vec::new();
    for _ in 0..128 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ids.push(source.game_id_at(seed % source.count())?);
    }
    let first = source.header(ids[0])?;
    let player = first
        .white
        .name
        .clone()
        .unwrap_or_else(|| "unlikely player".into());
    let filters = [
        ("metadata-all", Filter::All),
        (
            "metadata-combined",
            Filter::And(vec![
                Filter::Year {
                    min: 1980,
                    max: 2026,
                },
                Filter::EloBoth {
                    min: 1800,
                    max: 3000,
                },
            ]),
        ),
        (
            "metadata-complex",
            Filter::And(vec![
                Filter::Year {
                    min: 2015,
                    max: 2025,
                },
                Filter::EloBoth {
                    min: 2500,
                    max: u16::MAX,
                },
                Filter::Text {
                    field: Field::Eco,
                    mode: TextMatch::Prefix,
                    value: "B".into(),
                },
                Filter::Result(GameResult::BlackWin),
            ]),
        ),
        (
            "metadata-player",
            Filter::Text {
                field: Field::EitherPlayer,
                mode: TextMatch::Exact,
                value: player,
            },
        ),
        (
            "metadata-not-unicode",
            Filter::Not(Box::new(Filter::Text {
                field: Field::EitherPlayer,
                mode: TextMatch::Contains,
                value: "å".into(),
            })),
        ),
    ];
    let mut results = [Samples::new(), Samples::new()];
    let mut hashes = [Sha256::new(), Sha256::new()];
    let p = PageRequest {
        limit: 50,
        after: None,
        exact_total: true,
    };
    // Warm-up both sides; each pair is on the same runner, against identical games.
    for &id in &ids {
        black_box(source.game(id, &c)?);
        black_box(p1::decode(&r.get(id)?.ok_or("missing")?)?);
    }
    for rep in 0..5 {
        for i in if rep % 2 == 0 { [0, 1] } else { [1, 0] } {
            let s = &mut results[i];
            let h = &mut hashes[i];
            for &id in &ids {
                let header = timed(s, "header-random", || {
                    if i == 0 {
                        Ok(source.header(id)?)
                    } else {
                        p1::decode_header(&r.get(id)?.ok_or("missing")?)
                    }
                })?;
                hash(h, &header)?;
                let g = timed(s, "game-random", || {
                    if i == 0 {
                        Ok(source.game(id, &c)?)
                    } else {
                        p1::decode(&r.get(id)?.ok_or("missing")?)
                    }
                })?;
                hash(h, &g)?;
            }
            let batch = timed(s, "batch-100", || {
                ids[..100]
                    .iter()
                    .map(|&id| {
                        if i == 0 {
                            Ok(source.game(id, &c)?)
                        } else {
                            p1::decode(&r.get(id)?.ok_or("missing")?)
                        }
                    })
                    .collect::<R<Vec<_>>>()
            })?;
            hash(h, &batch)?;
            for (name, f) in &filters {
                let value = timed(s, name, || {
                    if i == 0 {
                        let q = Query {
                            filter: f.clone(),
                            position: None,
                            sort: Sort::YearDescending,
                        };
                        let page = source.query(&q, &p, &c)?;
                        Ok((
                            page.exact_total.unwrap(),
                            page.rows.into_iter().map(|r| r.header).collect::<Vec<_>>(),
                        ))
                    } else {
                        let mut top = BTreeMap::new();
                        let mut count = 0;
                        if let Some(ids) = p1::metadata_index::candidates(r.as_ref(), f)? {
                            for id in ids {
                                selected(
                                    p1::decode_header(&r.get(id)?.ok_or("stale metadata key")?)?,
                                    f,
                                    &mut top,
                                    &mut count,
                                );
                            }
                        } else {
                            r.scan(&mut |_, b| {
                                selected(p1::decode_header(b)?, f, &mut top, &mut count);
                                Ok(())
                            })?;
                        }
                        Ok((count, top.into_values().collect()))
                    }
                })?;
                hash(h, &value)?;
            }
            let mut count = 0u64;
            let mut plies = 0u64;
            timed(s, "stream-full", || {
                if i == 0 {
                    source.stream(&c, &mut |g| {
                        count += 1;
                        plies += g.line.moves.len() as u64;
                        black_box(g);
                        Ok(())
                    })?;
                } else {
                    r.scan(&mut |_, b| {
                        let g = p1::decode(b)?;
                        count += 1;
                        plies += g.line.moves.len() as u64;
                        black_box(g);
                        Ok(())
                    })?;
                }
                Ok(())
            })?;
            hash(h, &(count, plies))?;
        }
    }
    // Fresh process, warm filesystem cache. Exclude process spawn/loader
    // overhead from engine-open samples; also retain parent wall-clock time.
    // Native reader is closed before reopen; no cache eviction.
    drop(r);
    let mut cold: [Samples; 2] = std::array::from_fn(|_| Samples::new());
    for rep in 0..30 {
        for i in if rep % 2 == 0 { [0, 1] } else { [1, 0] } {
            let t = Instant::now();
            let mut cmd = std::process::Command::new(std::env::current_exe()?);
            cmd.arg("--open-only");
            if i == 0 {
                cmd.arg("packed").arg(root);
            } else {
                cmd.arg(engine).arg(&path);
            }
            let out = cmd.output()?;
            let wall = t.elapsed().as_nanos() as u64;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
            }
            let sample: serde_json::Value = serde_json::from_slice(&out.stdout)?;
            assert_eq!(sample["id"], serde_json::json!(1));
            cold[i]
                .entry("process-cold-open-first-header".into())
                .or_default()
                .push(sample["ns"].as_u64().ok_or("startup sample")?);
            cold[i].entry("process-wall".into()).or_default().push(wall);
        }
    }
    let [a, b] = hashes.map(|h| format!("{:x}", h.finalize()));
    assert_eq!(a, b);
    println!(
        "{}",
        serde_json::json!({"games":source.count(),"engine":engine,"read_mode":if native_readonly{"P1 native read-only open"}else{"guarded read transactions; native read-only unavailable"},"scope":"paired release; buffered packed control; P1 native defaults and optional transactional metadata indexes; warm queries, process-cold open+first header+handle close separately","indexed":engine.ends_with("+idx"),"startup_packed":cold[0],"startup_p1":cold[1],"result_digest":a,"packed_bytes":size(root)?,"engine_closed_bytes":closed_bytes,"p1_import_ns":import_ns,"packed":results[0],"p1":results[1]})
    );
    Ok(())
}
