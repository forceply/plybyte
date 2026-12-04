//! Matched native advanced-search qualification. No second chess matcher.
use plybyte_core::*;
use plybyte_index_lab::advanced::{
    parse_fragment, records::Ending, CompiledFragment, FragmentQuery, MoveNumbering,
};
use plybyte_index_lab::Source;
use plybyte_transactional_experiments::unified_api::{
    FragmentDiagnostics, Mutation, SummaryMode, UnifiedLab,
};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
    time::Instant,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAP: usize = 4 * 1024 * 1024 * 1024;
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn version() -> String {
    let v = heed::lmdb_version();
    format!("{}.{}.{}", v.major, v.minor, v.patch)
}
fn create(a: &[String]) -> R<()> {
    let path = Path::new(&a[2]);
    let summary = SummaryMode::profile(&a[4])?;
    let input = BufReader::new(File::open(&a[3])?);
    let timer = Instant::now();
    let db =
        UnifiedLab::create_summary_profile(path, path.parent().unwrap(), [40; 16], MAP, summary)?;
    let c = Cancel::default();
    let mut sid = db.read(|p, _| Ok(p.id()))?;
    let mut batch = vec![];
    let mut count = 0u64;
    let mut builds = 0u64;
    let mut writes = 0u64;
    let mut commit = |batch: &mut Vec<Mutation>| -> R<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let (next, ids, stats) = db.apply_measured(sid, std::mem::take(batch), &c)?;
        assert_eq!(
            ids,
            (count + 1..=count + ids.len() as u64)
                .map(GameId)
                .collect::<Vec<_>>()
        );
        count += ids.len() as u64;
        sid = next;
        builds += stats.summary_builds;
        writes += stats.summary_writes;
        Ok(())
    };
    let mut ordinal = 0u64;
    for line in input.lines() {
        let g: Game = serde_json::from_str(&line?)?;
        ordinal += 1;
        assert_eq!(g.header.id, GameId(ordinal));
        batch.push(Mutation::Insert(g));
        if batch.len() == 512 {
            commit(&mut batch)?;
        }
    }
    commit(&mut batch)?;
    assert_eq!(count, ordinal);
    let build_ns = ns(timer);
    let summary_bytes = db.read(|p, _| p.summary_bytes())?;
    let copy = path.with_extension("compact");
    let compact_ns = Instant::now();
    let physical = db.compact_copy(&copy)?;
    let compact_ns = ns(compact_ns);
    db.close();
    // The benchmark queries the compacted authoritative file, not an in-memory
    // model. Fresh lock files are created at each path.
    let sealed = UnifiedLab::open_readonly(&copy, path.parent().unwrap(), MAP)?;
    assert_eq!(sealed.read(|p, _| Ok(p.id()))?, sid);
    sealed.close();
    println!(
        "{}",
        json!({"snapshot":sid,"games":count,"profile":a[4],"native_version":version(),"build_ns":build_ns,"physical_bytes":physical,"compact_ns":compact_ns,"summary_bytes":summary_bytes,"summary_builds":builds,"summary_writes":writes,"compact_path":copy})
    );
    Ok(())
}
fn query(a: &[String]) -> R<()> {
    let db_path = Path::new(&a[2]);
    let req: Value = serde_json::from_reader(File::open(&a[3])?)?;
    let q = &req["query"];
    let prune =
        SummaryMode::profile(req["profile"].as_str().ok_or("profile")?)? != SummaryMode::Off;
    let workers = usize::try_from(req["workers"].as_u64().ok_or("workers")?)?;
    if ![1, 4].contains(&workers) || req["exact_total"] != true {
        return Err("unsupported operation".into());
    }
    let txt = |k: &str| q[k].as_str().unwrap_or("");
    let num = |k: &str, d: u16| -> R<u16> {
        Ok(q[k].as_u64().map(u16::try_from).transpose()?.unwrap_or(d))
    };
    let f = CompiledFragment::new(FragmentQuery {
        look_for: parse_fragment(txt("look"))?,
        either: parse_fragment(txt("or"))?,
        exclude: parse_fragment(txt("exclude"))?,
        horizontal: txt("mirror").contains('h'),
        vertical: txt("mirror").contains('v'),
        first: num("first", 1)?,
        last: num("last", 40)?,
        length: num("length", 1)?,
        numbering: if txt("numbering") == "relative" {
            MoveNumbering::Relative
        } else {
            MoveNumbering::Fen
        },
        scope: if q["variations"] == true {
            Scope::AllVariations
        } else {
            Scope::Mainline
        },
    })?;
    let mut filters = vec![];
    if let Some(n) = q["elo_min"].as_u64() {
        filters.push(Filter::EloBoth {
            min: u16::try_from(n)?,
            max: u16::MAX,
        });
    }
    if let Some(r) = q["result"].as_str() {
        if r != "1/2" {
            return Err("result not registered".into());
        }
        filters.push(Filter::Result(GameResult::Draw));
    }
    let filter = if filters.is_empty() {
        Filter::All
    } else {
        Filter::And(filters)
    };
    let endings = match txt("ending") {
        "" => vec![],
        "mate" => vec![Ending::Mate],
        "check" => vec![Ending::Check],
        "stalemate" => vec![Ending::Stalemate],
        _ => return Err("ending".into()),
    };
    let scope = txt("records");
    if !["", "games", "all", "analysis"].contains(&scope) {
        return Err("scope".into());
    }
    use plybyte_index_lab::advanced::records::{CompiledMetadata, Criteria, RecordScope};
    let scope = match scope {
        "analysis" => RecordScope::Analysis,
        "all" => RecordScope::GamesAndAnalysis,
        _ => RecordScope::Games,
    };
    let metadata = CompiledMetadata::new(Criteria {
        scope,
        endings,
        ..Default::default()
    })?;
    let db = UnifiedLab::open_readonly(db_path, db_path.parent().unwrap(), MAP)?;
    let timer = Instant::now();
    let (sid, high) = db.read(|p, _| Ok((p.id(), p.high_water()?)))?;
    let limit = usize::try_from(req["limit"].as_u64().unwrap_or(0))?;
    let per = (high / (workers as u64) + u64::from(high % (workers as u64) != 0)).max(1);
    let all = std::thread::scope(|threads| -> R<Vec<(Vec<u64>, FragmentDiagnostics)>> {
        let mut handles = vec![];
        for worker in 0..workers {
            let lo = (worker as u64) * per + 1;
            let hi = high.min((worker as u64 + 1) * per);
            if lo > hi {
                continue;
            }
            let db = &db;
            let f = &f;
            let filter = &filter;
            let metadata = &metadata;
            handles.push(threads.spawn(move || {
                db.read(|p, c| {
                    if p.id() != sid {
                        return Err(Error::Conflict);
                    }
                    let mut ids = vec![];
                    let d = p.fragment_visit_range(
                        f,
                        filter,
                        metadata,
                        Occurrences::FirstPerGame,
                        prune,
                        Some((GameId(lo), GameId(hi))),
                        c,
                        |id, _| {
                            if limit == 0 || ids.len() < limit {
                                ids.push(id.0);
                            }
                            Ok(())
                        },
                    )?;
                    Ok((ids, d))
                })
            }));
        }
        let mut out = vec![];
        for h in handles {
            out.push(h.join().map_err(|_| "query worker panicked")??);
        }
        Ok(out)
    })?;
    let mut ids = vec![];
    let mut d = FragmentDiagnostics::default();
    for (v, x) in all {
        ids.extend(v);
        d.candidates += x.candidates;
        d.headers += x.headers;
        d.summaries += x.summaries;
        d.bodies += x.bodies;
        d.matches += x.matches;
        d.work.positions_tested += x.work.positions_tested;
        d.work.moves_replayed += x.work.moves_replayed;
    }
    if limit != 0 {
        ids.truncate(limit);
    }
    let total = d.matches;
    let query_ns = ns(timer);
    db.close();
    println!(
        "{}",
        json!({"query_id":q["id"],"complete":true,"failed":0,"matches":total,"ids":ids,"query_ns":query_ns,"workers":workers,"native_version":version(),"snapshot":sid,"candidates":d.candidates,"replayed":d.bodies,"summary_reads":d.summaries,"positions":d.work.positions_tested,"moves":d.work.moves_replayed})
    );
    Ok(())
}
fn typed_scope(a: &[String]) -> R<()> {
    use plybyte_core::records::{PlayableRecord, RecordScope};
    use plybyte_index_lab::advanced::records::{
        Bounds, CompiledMetadata, Criteria, EloMode, EloRange,
    };
    let path = Path::new(&a[2]);
    let records: Vec<PlayableRecord> = serde_json::from_reader(File::open(&a[3])?)?;
    let db = UnifiedLab::create_profile(
        path,
        path.parent().unwrap(),
        [32; 16],
        64 * 1024 * 1024,
        true,
    )?;
    let sid = db.read(|p, _| Ok(p.id()))?;
    let (sid, ids, _) = db.apply_measured(
        sid,
        records
            .iter()
            .cloned()
            .map(Mutation::InsertRecord)
            .collect(),
        &Cancel::default(),
    )?;
    let f = CompiledFragment::new(FragmentQuery {
        look_for: parse_fragment("Pe4")?,
        ..Default::default()
    })?;
    let mut results = vec![];
    db.read(|p, c| {
        assert_eq!(p.verify(c)?, 2);
        for (record, id) in records.iter().zip(&ids) {
            let mut record = record.clone();
            record.game.header.id = *id;
            assert_eq!(p.playable_record(*id, c)?, record);
        }
        for prune in [false, true] {
            for (scope, want) in [
                (RecordScope::Games, vec![1]),
                (RecordScope::Analysis, vec![2]),
                (RecordScope::GamesAndAnalysis, vec![1, 2]),
            ] {
                for elo in [false, true] {
                    let m = CompiledMetadata::new(Criteria {
                        scope,
                        elo: elo.then_some(EloRange {
                            range: Bounds {
                                min: Some(2000),
                                max: None,
                            },
                            mode: EloMode::One,
                        }),
                        ..Default::default()
                    })?;
                    let mut found = vec![];
                    p.fragment_visit_scoped(
                        &f,
                        &Filter::All,
                        &m,
                        Occurrences::All,
                        prune,
                        c,
                        |id, _| {
                            found.push(
                                p.playable_record(id, c)?
                                    .attributes
                                    .source_record
                                    .unwrap()
                                    .0,
                            );
                            Ok(())
                        },
                    )?;
                    let expected = if elo {
                        want.iter().copied().filter(|&i| i == 1).collect()
                    } else {
                        want.clone()
                    };
                    assert_eq!(found, expected);
                    results.push(
                        json!({"scope":format!("{scope:?}"),"elo":elo,"prune":prune,"ids":found}),
                    );
                }
            }
        }
        assert_eq!(p.id(), sid);
        Ok(())
    })?;
    db.close();
    println!(
        "{}",
        json!({"native_version":version(),"passed":true,"cases":results})
    );
    Ok(())
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("create") if a.len() == 5 => create(&a),
        Some("typed-scope") if a.len() == 4 => typed_scope(&a),
        Some("query") if a.len() == 4 => query(&a),
        Some("native-version") => {
            println!("{}", version());
            Ok(())
        }
        _ => Err("create DB JSONL direct|summary; query DB REQUEST; native-version".into()),
    }
}
