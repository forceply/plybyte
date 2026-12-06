//! Application-facing JSON transport over the production preview API.
//! No native transactions or mapped bytes escape the Rust core.
//! The diagnostic interface in lib.rs remains separate.
use plybyte::*;
use serde_json::{json, Value};
use std::{
    fs::{File, OpenOptions},
    io::{BufReader, BufWriter, Cursor as Input, Write},
    path::Path,
    time::{Duration, Instant},
};

type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn coverage(v: &Value) -> Result<IndexOptions> {
    match v.as_str() {
        Some("compact") => Ok(IndexOptions::COMPACT),
        Some("personal") => Ok(IndexOptions::PERSONAL),
        Some("reference") => Ok(IndexOptions::REFERENCE),
        _ if v.is_object() => {
            let flag = |k| {
                v[k].as_bool()
                    .ok_or_else(|| Error::Invalid(format!("index flag {k}")))
            };
            Ok(IndexOptions {
                metadata: flag("metadata")?,
                exact_positions: flag("exact_positions")?,
                advanced_search: flag("advanced_search")?,
            })
        }
        _ => Err(Error::Invalid("index preset or flags".into())),
    }
}
fn value<T: serde::de::DeserializeOwned>(v: &Value, k: &str, default: T) -> R<T> {
    if v[k].is_null() {
        Ok(default)
    } else {
        Ok(serde_json::from_value(v[k].clone())?)
    }
}
fn expected(db: &NativeDatabase, v: &Value) -> R<SnapshotId> {
    if v["expected"].is_null() {
        Ok(db.snapshot_id()?)
    } else {
        Ok(serde_json::from_value(v["expected"].clone())?)
    }
}
fn path_arg<'a>(v: &'a Value, k: &str) -> R<&'a Path> {
    Ok(Path::new(
        v[k].as_str().ok_or_else(|| format!("{k} required"))?,
    ))
}
fn fragment(v: &Value) -> R<(advanced::FragmentQuery, advanced::Criteria)> {
    use advanced::{Criteria, MoveNumbering};
    use records::{Ending, RecordScope};
    let text = |k: &str| -> R<&str> {
        if v[k].is_null() {
            Ok("")
        } else {
            v[k].as_str().ok_or_else(|| format!("invalid {k}").into())
        }
    };
    let mirror = text("mirror")?;
    if !mirror.chars().all(|c| c == 'h' || c == 'v') {
        return Err("mirror must contain h and/or v".into());
    }
    let numbering = match text("numbering")? {
        "" | "fen" => MoveNumbering::Fen,
        "relative" => MoveNumbering::Relative,
        _ => return Err("numbering".into()),
    };
    let scope = match text("records")? {
        "" | "games" => RecordScope::Games,
        "analysis" => RecordScope::Analysis,
        "all" => RecordScope::GamesAndAnalysis,
        _ => return Err("record scope".into()),
    };
    let endings = match text("ending")? {
        "" => vec![],
        "mate" => vec![Ending::Mate],
        "check" => vec![Ending::Check],
        "stalemate" => vec![Ending::Stalemate],
        _ => return Err("ending".into()),
    };
    Ok((
        advanced::FragmentQuery {
            look_for: advanced::parse_fragment(text("look")?)?,
            either: advanced::parse_fragment(text("or")?)?,
            exclude: advanced::parse_fragment(text("exclude")?)?,
            horizontal: mirror.contains('h'),
            vertical: mirror.contains('v'),
            first: value(v, "first", 1)?,
            last: value(v, "last", 40)?,
            length: value(v, "length", 1)?,
            numbering,
            scope: if value(v, "variations", false)? {
                Scope::AllVariations
            } else {
                Scope::Mainline
            },
        },
        Criteria {
            scope,
            endings,
            ..Default::default()
        },
    ))
}
pub fn execute(path: &str, request: &str) -> R<String> {
    if request.len() > 32 * 1024 * 1024 {
        return Err("request limit; use streamed file import".into());
    }
    let v: Value = serde_json::from_str(request)?;
    let op = v["op"].as_str().ok_or("operation required")?;
    let path = Path::new(path);
    let c = if let Some(ms) = v["deadline_ms"].as_u64() {
        Cancel::with_deadline(
            Instant::now()
                .checked_add(Duration::from_millis(ms))
                .ok_or("deadline range")?,
        )
    } else {
        Cancel::default()
    };
    if v["cancelled"] == true {
        c.cancel();
    }
    c.check()?;
    let options = NativeOptions {
        map_bytes: value(&v, "map_bytes", NativeOptions::default().map_bytes)?,
        ..Default::default()
    };
    if options.map_bytes < 1024 * 1024 || options.map_bytes % 4096 != 0 {
        return Err(
            Error::Invalid("map size must be a 4 KiB multiple, at least 1 MiB".into()).into(),
        );
    }
    let db = if op == "create" {
        NativeDatabase::create(path, coverage(&v["preset"])?, options)?
    } else if v["read_only"] == true {
        NativeDatabase::open_read_only(path, options)?
    } else {
        NativeDatabase::open(path, options)?
    };
    let output = (|| -> R<Value> {
        match op {
            "create" | "snapshot" => Ok(json!({"snapshot":db.snapshot_id()?})),
            "stats" => db.read(&c,|s|{
                let x=s.indexes();
                Ok(json!({"snapshot":s.id(),"records":s.count()?,"indexes":{"metadata":x.metadata,"exact_positions":x.exact_positions,"advanced_search":x.advanced_search},"opening_cache_positions":s.opening_cache_count()?,"tables":s.table_bytes()?,"allocated_bytes":db.allocated_bytes()}))
            }).map_err(Into::into),
            "capabilities" => {
                let x=db.capabilities(&c)?;
                Ok(json!({
                    "snapshot":x.snapshot,"format_revision":x.format_revision,
                    "runtime":x.runtime,"writable":x.writable,
                    "indexes":{"metadata":x.indexes.metadata,"exact_positions":x.indexes.exact_positions,"advanced_search":x.indexes.advanced_search},
                    "opening_cache_positions":x.opening_cache_positions,
                    "map_bytes":x.map_bytes,"max_read_age_ms":x.max_read_age.as_millis(),
                    "max_local_readers":x.max_local_readers,"max_queued_writers":x.max_queued_writers,
                    "retained_growth_limit":x.retained_growth_limit,
                    "advanced_search":x.advanced_search,"online_map_resize":x.online_map_resize,
                    "independent_process_sharing":x.independent_process_sharing,
                    // The native API borrows inside Rust; the JSON boundary
                    // copies results. Do not advertise foreign mapped views.
                    "borrowed_mainline":false,"borrowed_variations":false,
                    "borrowed_annotations":false,"line_projection":true,
                    "ordered_headers":true,"durable_import_progress":false,
                    "durable_mutation_receipts":true,"adaptive_opening_selection":true
                }))
            }
            "headers" => {
                let ids:Vec<GameId>=serde_json::from_value(v["ids"].clone())?;
                Ok(serde_json::to_value(db.read(&c,|s|s.headers(&ids))?)?)
            }
            "lines" => {
                let id:GameId=serde_json::from_value(v["id"].clone())?;
                let include_variations=value(&v,"variations",false)?;
                db.read(&c,|s|{
                    const MAX_WORDS:usize=1_000_000;
                    const MAX_BRANCHES:usize=10_000;
                    let main=s.mainline(id)?;
                    let mut remaining=MAX_WORDS.checked_sub(main.len()).ok_or_else(||Error::Invalid("line projection word limit".into()))?;
                    let mut branches=Vec::new();
                    if include_variations {
                        s.visit_variations(id,|path,branch|{
                            remaining=remaining.checked_sub(branch.len()).ok_or_else(||Error::Invalid("line projection word limit".into()))?;
                            if branches.len()>=MAX_BRANCHES{return Err(Error::Invalid("line projection branch limit".into()));}
                            branches.push(json!({"path":path,"moves":branch.moves().collect::<Vec<_>>()}));
                            Ok(())
                        })?;
                    }
                    Ok(json!({"start":main.start(),"moves":main.moves().collect::<Vec<_>>(),"variations":branches}))
                }).map_err(Into::into)
            }
            "import_pgn" => {
                let r = db.import_pgn(Input::new(v["pgn"].as_str().ok_or("PGN required")?), value(&v,"batch",128)?, &c)?;
                Ok(json!({"committed":r.committed,"snapshot":r.snapshot}))
            }
            "import_file" => {
                let p=path_arg(&v,"source")?;
                let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
                let batch=value(&v,"batch",128)?;
                let r=match ext.as_str(){
                    "pgn"=>db.import_pgn(BufReader::new(File::open(p)?),batch,&c)?,
                    "jsonl"=>db.import_records(BufReader::new(File::open(p)?),batch,&c)?,
                    "cbh"|"2cbh"=>plybyte::native_import::import_chessbase(&db,p,records::RecordScope::GamesAndAnalysis,batch,&c)?,
                    _=>return Err("import extension must be pgn, jsonl, cbh or 2cbh".into()),
                };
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
                let (q,m)=fragment(&v)?;
                let f=value(&v,"filter",Filter::All)?;
                let occurrences=value(&v,"occurrences",Occurrences::All)?;
                let p=value(&v,"page",PageRequest{limit:25,after:None,exact_total:true})?;
                Ok(serde_json::to_value(db.read(&c, |s| s.fragment_page(&q,&f,&m,occurrences,&p))?)?)
            }
            "opening" => {
                let q = serde_json::from_value(v["query"].clone())?;
                Ok(json!(db.read(&c, |s| s.aggregate(&q))?.into_iter().collect::<Vec<_>>()))
            }
            "explain" => {
                let q=serde_json::from_value(v["query"].clone())?;
                Ok(db.read(&c,|s|s.explain(&q))?)
            }
            "mutation_receipt" => {
                let key=MutationKey(serde_json::from_value(v["key"].clone())?);
                let receipt=db.read(&c,|s|s.mutation_receipt(key))?;
                Ok(match receipt {
                    Some(r)=>json!({"snapshot":r.snapshot,"inserted":r.inserted}),
                    None=>Value::Null,
                })
            }
            "insert" | "replace" | "delete" | "commit" | "commit_idempotent" => {
                // A retry must supply the original expected generation;
                // defaulting to the live generation would change its identity.
                let sid=if op=="commit_idempotent" {
                    serde_json::from_value(v["expected"].clone())?
                } else {
                    expected(&db,&v)?
                };
                let changes=match op{
                    "insert"=>vec![Mutation::InsertRecord(serde_json::from_value(v["record"].clone())?)],
                    "replace"=>vec![Mutation::ReplaceRecord(serde_json::from_value(v["record"].clone())?)],
                    "delete"=>vec![Mutation::Delete(serde_json::from_value(v["id"].clone())?)],
                    _=>{
                        let changes=v["changes"].as_array().ok_or("changes array required")?;
                        if changes.len()>2048{return Err("mutation batch limit".into());}
                        let mut out=Vec::with_capacity(changes.len());
                        for x in changes{
                            let obj=x.as_object().ok_or("mutation object required")?;
                            if obj.len()!=1{return Err("one mutation per item".into());}
                            if let Some(r)=x.get("insert"){out.push(Mutation::InsertRecord(serde_json::from_value(r.clone())?));}
                            else if let Some(r)=x.get("replace"){out.push(Mutation::ReplaceRecord(serde_json::from_value(r.clone())?));}
                            else if let Some(id)=x.get("delete"){out.push(Mutation::Delete(serde_json::from_value(id.clone())?));}
                            else{return Err("unknown mutation".into());}
                        }
                        out
                    }
                };
                if op=="commit_idempotent" {
                    let key=MutationKey(serde_json::from_value(v["key"].clone())?);
                    let receipt=db.commit_idempotent(sid,key,changes,&c)?;
                    Ok(json!({"snapshot":receipt.snapshot,"inserted":receipt.inserted}))
                } else {
                    let (snapshot,inserted)=db.commit(sid,changes,&c)?;
                    Ok(json!({"snapshot":snapshot,"inserted":inserted}))
                }
            }
            "indexes" => Ok(json!({"snapshot":db.set_indexes(expected(&db,&v)?,coverage(&v["preset"])?,&c)?})),
            "rebuild_indexes" => Ok(json!({"snapshot":db.rebuild_indexes(expected(&db,&v)?,&c)?})),
            "reclaim_names" => {
                let (sid,m)=db.reclaim_dictionary(expected(&db,&v)?,&c)?;
                Ok(json!({"snapshot":sid,"before":m.before,"after":m.after,"headers_rewritten":m.headers_rewritten}))
            }
            "opening_cache" | "update_opening_cache_selection" => {
                let starts: Vec<Start> = serde_json::from_value(v["starts"].clone())?;
                let sid = if op=="update_opening_cache_selection" {
                    db.update_opening_cache_selection(expected(&db,&v)?, &starts, &c)?
                } else {
                    db.configure_opening_cache(expected(&db,&v)?, &starts, &c)?
                };
                Ok(json!({"snapshot":sid,"positions":db.read(&c,|s|s.opening_cache_count())?}))
            }
            "prepare_indexed_copy" => {
                let sid=db.prepare_indexed_copy(expected(&db,&v)?,path_arg(&v,"destination")?,coverage(&v["preset"])?,options,&c)?;
                Ok(json!({"snapshot":sid}))
            }
            "compact" => Ok(json!({"bytes":db.compact_copy(path_arg(&v,"destination")?)?})),
            "verify" => Ok(json!({"count":db.read(&c, |s| s.verify())?})),
            "export" => {
                // Retained for small records / fixture consumers. Bound the
                // in-memory transport, and use export_file for large collections.
                struct Bounded(Vec<u8>);
                impl Write for Bounded {
                    fn write(&mut self,b:&[u8])->std::io::Result<usize>{
                        if self.0.len().saturating_add(b.len())>32*1024*1024{
                            return Err(std::io::Error::other("export limit; use export_file"));
                        }
                        self.0.extend(b);Ok(b.len())
                    }
                    fn flush(&mut self)->std::io::Result<()>{Ok(())}
                }
                let mut buf=Bounded(Vec::new());
                db.read(&c, |s| s.export_records(&mut buf))?;
                Ok(json!({"jsonl":String::from_utf8(buf.0)?}))
            }
            "export_file" => {
                let p=path_arg(&v,"destination")?;
                let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
                if ext!="pgn"&&ext!="jsonl"{return Err("export extension must be pgn or jsonl".into());}
                let mut out=BufWriter::new(OpenOptions::new().write(true).create_new(true).open(p)?);
                let result=db.read(&c,|s|if ext=="pgn"{s.export_pgn(&mut out)}else{s.export_records(&mut out)})
                    .and_then(|()|out.flush().map_err(|e|Error::Io(e.to_string())));
                drop(out);
                if let Err(e)=result{let _=std::fs::remove_file(p);return Err(e.into());}
                Ok(json!({"bytes":std::fs::metadata(p)?.len()}))
            }
            _ => Err("unknown preview operation".into()),
        }
    })();
    db.close();
    Ok(serde_json::to_string(&output?)?)
}
