//! Release qualification only: execute the frozen independent workload on
//! the ordinary native database, not the removed experimental storage lab.
use plybyte::{research::*, *};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    path::Path,
    time::Instant,
};

type AnyResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn page(
    s: &ReadSnapshot<'_>,
    q: &Query,
    limit: u32,
    after: Option<Cursor>,
    total: bool,
) -> Result<Page> {
    s.page(
        q,
        &PageRequest {
            limit,
            after,
            exact_total: total,
        },
    )
}

fn all_rows(s: &ReadSnapshot<'_>, q: &Query) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    let mut cursor = None;
    loop {
        let p = page(s, q, 10_000, cursor, false)?;
        rows.extend(p.rows);
        cursor = p.next;
        if cursor.is_none() {
            return Ok(rows);
        }
    }
}

fn emit(out: &mut impl Write, id: &str, metric: &str, value: Value) -> AnyResult<()> {
    serde_json::to_writer(&mut *out, &json!({"id":id,"metric":metric,"result":value}))?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

fn main() -> AnyResult<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err("canonical JSONL, oracle plan, fresh native database required".into());
    }
    let plan: Value = serde_json::from_reader(File::open(&args[1])?)?;
    let count = plan["record_count"].as_u64().ok_or("record count")?;
    let cases = plan["cases"].as_array().ok_or("cases")?;
    let c = Cancel::default();
    let options = NativeOptions::default();
    let path = Path::new(&args[2]);
    if path.exists() {
        return Err("native database must be fresh".into());
    }
    let db = NativeDatabase::create_research_indexed(path, IndexOptions::COMPACT, options)?;
    let t = Instant::now();
    let input = BufReader::new(File::open(&args[0])?);
    let mut seen = 0u64;
    let imported = db
        .import_batches(db.snapshot_id()?, 256, &c, |visit| {
            for line in input.lines() {
                c.check()?;
                let line = line.map_err(|e| Error::Io(e.to_string()))?;
                let game: Game =
                    serde_json::from_str(&line).map_err(|e| Error::Invalid(e.to_string()))?;
                seen += 1;
                if game.header.id != GameId(seen) {
                    return Err(Error::Invalid("noncontiguous canonical record ID".into()));
                }
                visit(Mutation::Insert(game))?;
            }
            Ok(())
        })
        .map_err(|e| format!("native import failed: {e:?}"))?;
    assert_eq!(seen, count);
    assert_eq!(imported.committed, count);
    let import_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    db.set_indexes(imported.snapshot, IndexOptions::REFERENCE, &c)?;
    let index_ns = t.elapsed().as_nanos();
    db.close();
    let db = NativeDatabase::open_read_only(path, options)?;
    assert_eq!(db.read(&c, |s| s.count())?, count);
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let mut out = BufWriter::new(std::io::stdout().lock());
    emit(
        &mut out,
        "",
        "setup",
        json!({"records":count,"import_ns":import_ns,"index_ns":index_ns,"runtime":[1,0,3]}),
    )?;
    for case in cases {
        let id = case["id"].as_str().ok_or("case ID")?;
        if case["kind"] == "retrieval" {
            let ids: Vec<GameId> = serde_json::from_value(case["ids"].clone())?;
            let value = if id == "header-random" {
                json!(db.read(&c, |s| ids
                    .iter()
                    .map(|id| s.header(*id))
                    .collect::<Result<Vec<_>>>())?)
            } else if id == "game-random" {
                json!(db.read(&c, |s| ids
                    .iter()
                    .map(|id| s.game(*id))
                    .collect::<Result<Vec<_>>>())?)
            } else {
                return Err("unknown retrieval case".into());
            };
            emit(&mut out, id, "retrieval", value)?;
            continue;
        }
        let q: Query = serde_json::from_value(case["query"].clone())?;
        let first = db.read(&c, |s| page(s, &q, 50, None, false))?;
        emit(
            &mut out,
            id,
            "first-page",
            json!({"rows":first.rows,"has_next":first.next.is_some()}),
        )?;
        let counted = db.read(&c, |s| page(s, &q, 50, None, true))?;
        emit(
            &mut out,
            id,
            "first-page-total",
            json!({"rows":counted.rows,"has_next":counted.next.is_some(),"exact_total":counted.exact_total}),
        )?;
        if let Some(offset) = case["deep_offset"].as_u64() {
            let deep = db.read(&c, |s| {
                let mut cursor = None;
                let mut remaining = offset;
                while remaining > 0 {
                    let size = remaining.min(10_000) as u32;
                    let p = page(s, &q, size, cursor, false)?;
                    if p.rows.len() != size as usize || p.next.is_none() {
                        return Err(Error::Corrupt("deep page cursor missing".into()));
                    }
                    cursor = p.next;
                    remaining -= u64::from(size);
                }
                page(s, &q, 50, cursor, false)
            })?;
            emit(
                &mut out,
                id,
                "deep-page",
                json!({"rows":deep.rows,"has_next":deep.next.is_some()}),
            )?;
        }
        let opening = if q.position.is_some() {
            let stats = db
                .read(&c, |s| s.aggregate(&q))?
                .into_iter()
                .collect::<Vec<_>>();
            emit(&mut out, id, "aggregate", json!(stats))?;
            Some(stats)
        } else {
            None
        };
        let rows = db.read(&c, |s| all_rows(s, &q))?;
        emit(
            &mut out,
            id,
            "full-query",
            json!({"exact_total":rows.len(),"rows":rows,"opening":opening}),
        )?;
    }
    db.close();
    Ok(())
}
