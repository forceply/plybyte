//! Bounded opening-cache feasibility screen, not a production index codec.
//! Candidate selection uses early mainline occurrence frequency, but cached
//! totals are computed from complete replay (including later occurrences).
use heed::{types::Bytes, CompactionOption, EnvFlags, EnvOpenOptions};
use plybyte_core::{
    Cancel, Fact, Filter, Header, Occurrences, OpeningStats, Position, PositionQuery, Query, Scope,
    Score, Sort, Start,
};
use plybyte_index::Index;
use plybyte_native::{NativeDatabase, NativeOptions};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
    time::{Duration, Instant},
};
type Key = [u8; 40];
type Stats = BTreeMap<Option<u16>, OpeningStats>;
type Four = [Stats; 4];
type R<T> = Result<T, Box<dyn std::error::Error>>;
const LIMITS: [u32; 4] = [10, 20, 30, 40];
fn add(stats: &mut Stats, next: Option<u16>, header: &Header) {
    let s = stats.entry(next).or_default();
    s.count += 1;
    match header.result {
        Fact::Value(Score::WhiteWin) => s.white_wins += 1,
        Fact::Value(Score::BlackWin) => s.black_wins += 1,
        Fact::Value(Score::Draw) => s.draws += 1,
        Fact::Value(Score::Unfinished) => s.unfinished += 1,
        _ => s.unknown += 1,
    }
    for x in [header.white_elo, header.black_elo] {
        let Fact::Value(x) = x else { continue };
        s.rating_sum += u64::from(x);
        s.rating_count += 1;
    }
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    if a.len() != 2 {
        return Err("personal.db scratch-directory".into());
    }
    let scratch = Path::new(&a[1]);
    std::fs::create_dir(scratch)?;
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let db = NativeDatabase::open_read_only(
        Path::new(&a[0]),
        NativeOptions {
            max_read_age: Duration::from_secs(1200),
            ..Default::default()
        },
    )?;
    let c = Cancel::default();
    let timer = Instant::now();
    // At most 25k games * 81 prefix positions; explicit cap on candidate map.
    let mut counts: HashMap<Key, [u32; 4]> = HashMap::new();
    let (sid, n) = db.read(&c, |s| {
        let n = s.count()?;
        if n > 25000 {
            return Err(plybyte_core::Error::Invalid(
                "opening feasibility screen limited to 25k records".into(),
            ));
        }
        s.visit(|r| {
            let g = r.game;
            let mut seen: HashMap<Key, u32> = HashMap::new();
            Index::visit_game_positions(&g, Scope::Mainline, &c, |k, h| {
                if h.ply <= 80 {
                    seen.entry(k)
                        .and_modify(|p| *p = (*p).min(h.ply))
                        .or_insert(h.ply);
                }
                Ok(())
            })?;
            for (k, ply) in seen {
                let v = counts.entry(k).or_default();
                for (i, limit) in LIMITS.iter().enumerate() {
                    if ply <= limit * 2 {
                        v[i] += 1;
                    }
                }
            }
            if counts.len() > 2_025_000 {
                return Err(plybyte_core::Error::Invalid("opening candidate cap".into()));
            }
            Ok(())
        })?;
        Ok((s.id(), n))
    })?;
    let select_ms = timer.elapsed().as_millis();
    let distinct: [usize; 4] =
        std::array::from_fn(|i| counts.values().filter(|v| v[i] > 0).count());
    let hot: [usize; 4] = std::array::from_fn(|i| counts.values().filter(|v| v[i] >= 9).count());
    counts.retain(|_, v| v[3] >= 9);
    let timer = Instant::now();
    let mut cache: HashMap<Key, Four> = counts.keys().map(|k| (*k, Default::default())).collect();
    // Also measure a fixed filtered aggregate. Arbitrary filters would
    // still need replay or postings; this is not a general metadata index.
    let filter = Filter::Text {
        field: plybyte_core::Field::EitherPlayer,
        mode: plybyte_core::TextMatch::Prefix,
        value: "A".into(),
    };
    let mut filtered: HashMap<Key, Stats> = HashMap::new();
    let mut late = 0u64;
    db.read(&c, |s| {
        if s.id() != sid {
            return Err(plybyte_core::Error::Conflict);
        }
        s.visit(|r| {
            let g = r.game;
            let selected = plybyte_index::header_matches(&g.header, &filter);
            let mut seen_main = HashSet::new();
            let mut seen_all = HashSet::new();
            Index::visit_game_positions(&g, Scope::AllVariations, &c, |k, h| {
                if let Some(v) = cache.get_mut(&k) {
                    if h.ply > 80 {
                        late += 1;
                    }
                    if h.variation.is_empty() {
                        if seen_main.insert(k) {
                            add(&mut v[0], h.next, &g.header);
                            if selected {
                                add(filtered.entry(k).or_default(), h.next, &g.header);
                            }
                        }
                        add(&mut v[1], h.next, &g.header);
                    }
                    if seen_all.insert(k) {
                        add(&mut v[2], h.next, &g.header);
                    }
                    add(&mut v[3], h.next, &g.header);
                }
                Ok(())
            })
        })
    })?;
    let replay_ms = timer.elapsed().as_millis();
    let starts = [
        Start::Standard,
        Start::Fen {
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
            chess960: false,
        },
        Start::Fen {
            fen: "rnbqkbnr/pp1ppppp/8/2p5/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2".into(),
            chess960: false,
        },
    ];
    let mut validation = vec![];
    for start in starts {
        let k = Index::compact_key(&start)?;
        if let Some(v) = cache.get(&k) {
            for (i, expected) in v.iter().enumerate() {
                let q = Query {
                    filter: Filter::All,
                    position: Some(PositionQuery {
                        position: Position::Exact(start.clone()),
                        scope: if i >= 2 {
                            Scope::AllVariations
                        } else {
                            Scope::Mainline
                        },
                        occurrences: if i % 2 == 0 {
                            Occurrences::FirstPerGame
                        } else {
                            Occurrences::All
                        },
                    }),
                    sort: Sort::Id,
                };
                let t = Instant::now();
                let actual = db.read(&c, |s| s.aggregate(&q))?;
                assert_eq!(actual, *expected);
                validation.push(serde_json::json!({"start":start,"scope_mode":i,"scan_ms":t.elapsed().as_secs_f64()*1000.,"count":actual.values().map(|s|s.count).sum::<u64>()}));
            }
            let q = Query {
                filter: filter.clone(),
                position: Some(PositionQuery {
                    position: Position::Exact(start),
                    scope: Scope::Mainline,
                    occurrences: Occurrences::FirstPerGame,
                }),
                sort: Sort::Id,
            };
            assert_eq!(
                db.read(&c, |s| s.aggregate(&q))?,
                filtered.get(&k).cloned().unwrap_or_default()
            );
        }
    }
    assert!(!validation.is_empty());
    let initial = Index::compact_key(&Start::Standard)?;
    let mut profiles = vec![];
    for (i, limit) in LIMITS.iter().enumerate() {
        let p = scratch.join(format!("cache-{limit}"));
        std::fs::create_dir(&p)?;
        let t = Instant::now();
        // SAFETY: fresh private scratch directory; no external mapper or writer.
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(512 * 1024 * 1024)
                .max_dbs(1)
                .flags(EnvFlags::empty())
                .open(&p)?
        };
        let mut txn = env.write_txn()?;
        let table = env.create_database::<Bytes, Bytes>(&mut txn, Some("opening"))?;
        let mut keys: Vec<_> = counts
            .iter()
            .filter(|(_, v)| v[i] >= 9)
            .map(|(k, _)| *k)
            .collect();
        keys.sort_unstable();
        let mut payload = 0usize;
        for k in &keys {
            let bytes = bincode::serialize(&cache[k])?;
            payload += k.len() + bytes.len();
            table.put(&mut txn, k, &bytes)?;
        }
        txn.commit()?;
        let store_ms = t.elapsed().as_millis();
        let t = Instant::now();
        let r = env.read_txn()?;
        for _ in 0..1000 {
            let v: Four =
                bincode::deserialize(table.get(&r, &initial)?.ok_or("initial position absent")?)?;
            assert_eq!(v, cache[&initial]);
        }
        let lookup_us = t.elapsed().as_secs_f64() * 1000.;
        drop(r);
        let allocated = std::fs::metadata(p.join("data.mdb"))?.len();
        let mut compact = std::fs::File::create(scratch.join(format!("compact-{limit}")))?;
        env.copy_to_file(&mut compact, CompactionOption::Enabled)?;
        let bytes = compact.metadata()?.len();
        drop(compact);
        env.prepare_for_closing().wait();
        profiles.push(serde_json::json!({"fullmove_limit":limit,"distinct_prefix_keys":distinct[i],"hot_keys":hot[i],"logical_key_value_bytes":payload,"allocated_bytes":allocated,"compacted_bytes":bytes,"bytes_per_game":bytes as f64/n as f64,"store_ms":store_ms,"warm_initial_lookup_us":lookup_us}));
    }
    db.close();
    println!(
        "{}",
        serde_json::json!({"games":n,"snapshot":sid,"candidate_select_ms":select_ms,"complete_replay_ms":replay_ms,"late_occurrences_over_80_plies":late,"validated":validation,"profiles":profiles,"scope":"unfiltered full-game aggregates for early frequent keys; fixed filtered oracle only; missing keys require scan; no production format change"})
    );
    Ok(())
}
