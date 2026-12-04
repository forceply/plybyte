//! Matched native advanced-search qualification. No second chess matcher.
use plybyte_core::*;
use plybyte_index_lab::advanced::{
    parse_fragment, records::Ending, CompiledFragment, FragmentQuery, MoveNumbering,
};
use plybyte_index_lab::Source;
use plybyte_transactional_experiments::unified_api::{Mutation, UnifiedLab};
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
    let summary = match a[4].as_str() {
        "direct" => false,
        "summary" => true,
        _ => return Err("profile".into()),
    };
    let input = BufReader::new(File::open(&a[3])?);
    let timer = Instant::now();
    let db = UnifiedLab::create_profile(path, path.parent().unwrap(), [40; 16], MAP, summary)?;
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
    let prune = match req["profile"].as_str() {
        Some("direct") => false,
        Some("summary") => true,
        _ => return Err("profile".into()),
    };
    if req["workers"] != 1 || req["exact_total"] != true {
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
    // This benchmark imports a verified live-game-only corpus with dense
    // native IDs. This is not a general analysis-record importer.
    let db = UnifiedLab::open_readonly(db_path, db_path.parent().unwrap(), MAP)?;
    let timer = Instant::now();
    let (sid, ids, d) = db.read(|p, c| {
        let mut ids = vec![];
        let d = if scope == "analysis" {
            Default::default()
        } else {
            p.fragment_visit(
                &f,
                &filter,
                &endings,
                Occurrences::FirstPerGame,
                prune,
                c,
                |id, _| {
                    ids.push(id.0);
                    Ok(())
                },
            )?
        };
        Ok((p.id(), ids, d))
    })?;
    let query_ns = ns(timer);
    let total = ids.len();
    let limit = req["limit"].as_u64().unwrap_or(0) as usize;
    let ids = if limit == 0 {
        ids
    } else {
        ids.into_iter().take(limit).collect()
    };
    db.close();
    println!(
        "{}",
        json!({"query_id":q["id"],"complete":true,"failed":0,"matches":total,"ids":ids,"query_ns":query_ns,"workers":1,"native_version":version(),"snapshot":sid,"candidates":d.candidates,"replayed":d.bodies,"summary_reads":d.summaries,"positions":d.work.positions_tested,"moves":d.work.moves_replayed})
    );
    Ok(())
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("create") if a.len() == 5 => create(&a),
        Some("query") if a.len() == 4 => query(&a),
        Some("native-version") => {
            println!("{}", version());
            Ok(())
        }
        _ => Err("create DB JSONL direct|summary; query DB REQUEST; native-version".into()),
    }
}
