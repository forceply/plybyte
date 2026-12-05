//! Application-facing JSON transport over the production preview API.
//! The qualification interface remains separate for diagnostics.
use plybyte::*;
use serde_json::{json, Value};
use std::{io::Cursor as Input, path::Path};

fn coverage(v: &Value) -> Result<IndexOptions> {
    match v.as_str() {
        Some("compact") => Ok(IndexOptions::COMPACT),
        Some("personal") => Ok(IndexOptions::PERSONAL),
        Some("reference") => Ok(IndexOptions::REFERENCE),
        _ => Err(Error::Invalid("index preset".into())),
    }
}
pub fn execute(
    path: &str,
    request: &str,
) -> std::result::Result<String, Box<dyn std::error::Error>> {
    if request.len() > 32 * 1024 * 1024 {
        return Err("request limit".into());
    }
    let v: Value = serde_json::from_str(request)?;
    let op = v["op"].as_str().ok_or("operation required")?;
    let path = Path::new(path);
    let c = Cancel::default();
    let options = NativeOptions {
        map_bytes: 256 * 1024 * 1024,
        ..Default::default()
    };
    let db = if op == "create" {
        NativeDatabase::create(path, coverage(&v["preset"])?, options)?
    } else if v["read_only"] == true {
        NativeDatabase::open_read_only(path, options)?
    } else {
        NativeDatabase::open(path, options)?
    };
    let output = (|| -> std::result::Result<Value, Box<dyn std::error::Error>> {
        match op {
            "create" => Ok(json!({"snapshot":db.snapshot_id()?})),
            "import_pgn" => {
                let r = db.import_pgn(
                    Input::new(v["pgn"].as_str().ok_or("PGN required")?),
                    128,
                    &c,
                )?;
                Ok(json!({"committed":r.committed,"snapshot":r.snapshot}))
            }
            "record" => {
                let id = serde_json::from_value(v["id"].clone())?;
                Ok(serde_json::to_value(db.read(&c, |s| s.record(id))?)?)
            }
            "page" => {
                let q = serde_json::from_value(v["query"].clone())?;
                let p = serde_json::from_value(v["page"].clone())?;
                Ok(serde_json::to_value(db.read(&c, |s| s.page(&q, &p))?)?)
            }
            "fragment" => {
                let q = advanced::FragmentQuery {
                    look_for: advanced::parse_fragment(v["look"].as_str().ok_or("look required")?)?,
                    ..Default::default()
                };
                let p = PageRequest {
                    limit: 25,
                    after: None,
                    exact_total: true,
                };
                Ok(serde_json::to_value(db.read(&c, |s| {
                    s.fragment_page(
                        &q,
                        &Filter::All,
                        &advanced::Criteria::default(),
                        Occurrences::All,
                        &p,
                    )
                })?)?)
            }
            "opening" => {
                let q = serde_json::from_value(v["query"].clone())?;
                Ok(json!(db
                    .read(&c, |s| s.aggregate(&q))?
                    .into_iter()
                    .collect::<Vec<_>>()))
            }
            "replace" => {
                let r = serde_json::from_value(v["record"].clone())?;
                let sid = serde_json::from_value(v["expected"].clone())?;
                Ok(json!({"snapshot":db.commit(sid,vec![Mutation::ReplaceRecord(r)],&c)?.0}))
            }
            "delete" => {
                let id = serde_json::from_value(v["id"].clone())?;
                let sid = serde_json::from_value(v["expected"].clone())?;
                Ok(json!({"snapshot":db.commit(sid,vec![Mutation::Delete(id)],&c)?.0}))
            }
            "indexes" => Ok(
                json!({"snapshot":db.set_indexes(db.snapshot_id()?,coverage(&v["preset"])?,&c)?}),
            ),
            "opening_cache" => {
                let starts: Vec<Start> = serde_json::from_value(v["starts"].clone())?;
                let sid = db.configure_opening_cache(db.snapshot_id()?, &starts, &c)?;
                Ok(json!({"snapshot":sid,"positions":db.read(&c,|s|s.opening_cache_count())?}))
            }
            "compact" => Ok(
                json!({"bytes":db.compact_copy(Path::new(v["destination"].as_str().ok_or("destination required")?))?}),
            ),
            "verify" => Ok(json!({"count":db.read(&c, |s| s.verify())?})),
            "export" => {
                let mut buf = Vec::new();
                db.read(&c, |s| s.export_records(&mut buf))?;
                Ok(json!({"jsonl":String::from_utf8(buf)?}))
            }
            _ => Err("unknown preview operation".into()),
        }
    })();
    db.close();
    Ok(serde_json::to_string(&output?)?)
}
