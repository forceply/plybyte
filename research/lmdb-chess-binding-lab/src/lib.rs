//! Thin test bindings over the same native Rust qualification API.
use plybyte_core::*;
use plybyte_index_lab::Source;
use plybyte_native::unified_api::{Mutation, UnifiedLab};
mod preview;
use serde_json::{json, Value};
use std::{ffi::CString, path::Path, ptr};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn version() -> String {
    let (mut a, mut b, mut c) = (0, 0, 0);
    unsafe {
        raw::mdb_version(&mut a, &mut b, &mut c);
    }
    format!("{a}.{b}.{c}")
}
fn check(rc: i32) -> R<()> {
    if rc != 0 {
        Err(format!("native LMDB error {rc}").into())
    } else {
        Ok(())
    }
}
fn precreate(path: &Path) -> R<()> {
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    let p = CString::new(path.to_str().ok_or("UTF-8 qualification path required")?)?;
    // Exclusive file, no open environments. Bootstrap only the physical page
    // size; authoritative schema/transactions are the shared Rust API.
    unsafe {
        let mut env = ptr::null_mut();
        check(raw::mdb_env_create(&mut env))?;
        let result = (|| -> R<()> {
            check(raw::mdb_env_set_pagesize(env, 4096))?;
            check(raw::mdb_env_set_mapsize(env, 64 * 1024 * 1024))?;
            check(raw::mdb_env_set_maxdbs(env, 10))?;
            check(raw::mdb_env_set_maxreaders(env, 32))?;
            check(raw::mdb_env_open(
                env,
                p.as_ptr(),
                raw::MDB_NOSUBDIR,
                0o600 as raw::mdb_mode_t,
            ))?;
            check(raw::mdb_env_sync(env, 1))?;
            Ok(())
        })();
        raw::mdb_env_close(env);
        result
    }
}
fn execute(path: &str, request: &str) -> R<String> {
    if version() != "1.0.3" {
        return Err("official native version mismatch".into());
    }
    if request.len() > 32 * 1024 * 1024 {
        return Err("request limit".into());
    }
    let request: Value = serde_json::from_str(request)?;
    let op = request["op"].as_str().ok_or("operation required")?;
    let path = Path::new(path);
    let scratch = path.parent().ok_or("database parent required")?;
    let db = if op == "create" {
        let source: [u8; 16] = serde_json::from_value(request["source"].clone())?;
        precreate(path)?;
        UnifiedLab::initialize_precreated_empty(path, scratch, source)?
    } else if request["read_only"].as_bool().unwrap_or(false) {
        UnifiedLab::open_readonly(path, scratch, 64 * 1024 * 1024)?
    } else {
        UnifiedLab::open(path, scratch, None)?
    };
    let result = (|| -> R<Value> {
        match op {
            "create" => {
                let games: Vec<Game> = serde_json::from_value(request["games"].clone())?;
                let sid = db.read(|p, _| Ok(p.id()))?;
                if games.is_empty() {
                    return Ok(json!({"snapshot":sid}));
                }
                let (snapshot, inserted) = db.apply(
                    sid,
                    games.into_iter().map(Mutation::Insert).collect(),
                    &Cancel::default(),
                )?;
                Ok(json!({"snapshot":snapshot,"inserted":inserted}))
            }
            "read" => Ok(db.read(|p, c| Ok(json!({"snapshot":p.id(),"games":p.games(c)?})))?),
            "record" => {
                let id: GameId = serde_json::from_value(request["id"].clone())?;
                Ok(db.read(|p, c| {
                    serde_json::to_value(p.playable_record(id, c)?)
                        .map_err(|e| Error::Invalid(e.to_string()))
                })?)
            }
            "verify" => Ok(db.read(|p, c| {
                Ok(json!({"snapshot":p.id(),"games":p.verify(c)?,"native_version":version()}))
            })?),
            "explain" => {
                let q: Query = serde_json::from_value(request["query"].clone())?;
                Ok(db.read(|p, c| p.explain_query(&q, c))?)
            }
            "query" => {
                let q: Query = serde_json::from_value(request["query"].clone())?;
                Ok(db.read(|p, c| {
                    let rows = p.query(&q, c)?;
                    let opening = if q.position.is_some() {
                        Some(p.aggregate(&q, c)?.into_iter().collect::<Vec<_>>())
                    } else {
                        None
                    };
                    Ok(json!({"rows":rows,"opening":opening}))
                })?)
            }
            "fragment" => {
                use plybyte_core::records::{Ending, RecordScope};
                use plybyte_index_lab::advanced::records::{CompiledMetadata, Criteria};
                use plybyte_index_lab::advanced::{
                    parse_fragment, CompiledFragment, FragmentQuery, MoveNumbering,
                };
                let q = &request["query"];
                let txt = |k: &str| q[k].as_str().unwrap_or("");
                let n = |k: &str, d: u16| -> R<u16> {
                    Ok(q[k].as_u64().map(u16::try_from).transpose()?.unwrap_or(d))
                };
                let f = CompiledFragment::new(FragmentQuery {
                    look_for: parse_fragment(txt("look"))?,
                    either: parse_fragment(txt("or"))?,
                    exclude: parse_fragment(txt("exclude"))?,
                    horizontal: txt("mirror").contains('h'),
                    vertical: txt("mirror").contains('v'),
                    first: n("first", 1)?,
                    last: n("last", 40)?,
                    length: n("length", 1)?,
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
                let metadata = CompiledMetadata::new(Criteria {
                    scope: match txt("records") {
                        "" | "games" => RecordScope::Games,
                        "analysis" => RecordScope::Analysis,
                        "all" => RecordScope::GamesAndAnalysis,
                        _ => return Err("record scope".into()),
                    },
                    endings: match txt("ending") {
                        "" => vec![],
                        "mate" => vec![Ending::Mate],
                        "check" => vec![Ending::Check],
                        "stalemate" => vec![Ending::Stalemate],
                        _ => return Err("ending".into()),
                    },
                    ..Default::default()
                })?;
                let filter: Filter = if request["filter"].is_null() {
                    Filter::All
                } else {
                    serde_json::from_value(request["filter"].clone())?
                };
                let limit = request["limit"].as_u64().unwrap_or(0) as usize;
                Ok(db.read(|p, c| {
                    let mut rows = vec![];
                    let visitor=|id,hits|{
                        if limit==0||rows.len()<limit{rows.push(json!({"id":id,"hits":hits}));}
                        Ok(())
                    };
                    let d=if let Some(prune)=request["prune"].as_bool(){
                        p.fragment_visit_scoped(&f,&filter,&metadata,Occurrences::All,prune,c,visitor)?
                    }else{
                        p.fragment_visit_auto(&f,&filter,&metadata,Occurrences::All,None,c,request["explain"]==true,visitor)?
                    };
                    if request["explain"]==true{
                        return Ok(json!({"rows":rows,"total":d.matches,"plan":{"direct_ranges":d.direct_ranges,"summary_ranges":d.summary_ranges,"metadata_ranges":d.metadata_ranges,"terminal_ranges":d.terminal_ranges,"temporal_ranges":d.temporal_ranges},"work":{"candidates":d.candidates,"replayed":d.bodies,"positions":d.work.positions_tested,"summary_reads":d.summaries},"stage_ns":{"planning":d.planning_ns,"header":d.header_ns,"summary_get":d.summary_get_ns,"summary_filter":d.summary_filter_ns,"replay":d.replay_ns,"result":d.result_ns,"body":d.body_ns}}));
                    }
                    Ok(json!({"rows":rows,"total":d.matches}))
                })?)
            }
            "page" => {
                let q: Query = serde_json::from_value(request["query"].clone())?;
                let page: PageRequest = serde_json::from_value(request["page"].clone())?;
                Ok(db.read(|p, c| {
                    Ok(serde_json::to_value(p.page(&q, &page, c)?)
                        .map_err(|e| Error::Invalid(e.to_string()))?)
                })?)
            }
            "reclaim_dictionary" => {
                let expected: SnapshotId = serde_json::from_value(request["expected"].clone())?;
                let c = Cancel::default();
                if request["cancelled"] == true {
                    c.cancel();
                }
                let (snapshot, m) = db.reclaim_dictionary(expected, &c)?;
                Ok(
                    json!({"snapshot":snapshot,"before":m.before,"after":m.after,"headers_rewritten":m.headers_rewritten}),
                )
            }
            "compact" => {
                let dst = request["destination"]
                    .as_str()
                    .ok_or("destination required")?;
                Ok(json!({"bytes":db.compact_copy(Path::new(dst))?}))
            }
            "apply" => {
                let sid: SnapshotId = serde_json::from_value(request["expected"].clone())?;
                let mut changes = Vec::new();
                for item in request["changes"].as_array().ok_or("changes required")? {
                    if let Some(g) = item.get("insert_record") {
                        changes.push(Mutation::InsertRecord(serde_json::from_value(g.clone())?));
                    } else if let Some(g) = item.get("replace_record") {
                        changes.push(Mutation::ReplaceRecord(serde_json::from_value(g.clone())?));
                    } else if let Some(g) = item.get("replace") {
                        changes.push(Mutation::Replace(serde_json::from_value(g.clone())?));
                    } else if let Some(g) = item.get("insert") {
                        changes.push(Mutation::Insert(serde_json::from_value(g.clone())?));
                    } else if let Some(id) = item.get("delete") {
                        changes.push(Mutation::Delete(serde_json::from_value(id.clone())?));
                    } else {
                        return Err("unknown mutation".into());
                    }
                }
                let cancel = Cancel::default();
                if request["cancelled"].as_bool().unwrap_or(false) {
                    cancel.cancel();
                }
                let (snapshot, inserted) = db.apply(sid, changes, &cancel)?;
                Ok(json!({"snapshot":snapshot,"inserted":inserted}))
            }
            _ => Err("unknown operation".into()),
        }
    })();
    db.close();
    Ok(serde_json::to_string(&result?)?)
}
#[cfg(feature = "python")]
mod python {
    use pyo3::{exceptions::PyValueError, prelude::*};
    #[pyfunction]
    fn native_version() -> String {
        super::version()
    }
    #[pyfunction]
    fn execute(path: &str, request: &str) -> PyResult<String> {
        super::execute(path, request).map_err(|e| PyValueError::new_err(e.to_string()))
    }
    #[pyfunction]
    fn preview_execute(path: &str, request: &str) -> PyResult<String> {
        super::preview::execute(path, request).map_err(|e| PyValueError::new_err(e.to_string()))
    }
    #[pymodule]
    fn plybyte_chess_probe(m: &Bound<'_, PyModule>) -> PyResult<()> {
        m.add_function(wrap_pyfunction!(native_version, m)?)?;
        m.add_function(wrap_pyfunction!(execute, m)?)?;
        m.add_function(wrap_pyfunction!(preview_execute, m)?)?;
        Ok(())
    }
}
#[cfg(feature = "node")]
mod node {
    use napi_derive::napi;
    #[napi(js_name = "nativeVersion")]
    pub fn native_version() -> String {
        super::version()
    }
    #[napi(js_name = "previewExecute")]
    pub fn preview_execute(path: String, request: String) -> napi::Result<String> {
        super::preview::execute(&path, &request).map_err(|e| napi::Error::from_reason(e.to_string()))
    }
    #[napi(js_name = "execute")]
    pub fn execute(path: String, request: String) -> napi::Result<String> {
        super::execute(&path, &request).map_err(|e| napi::Error::from_reason(e.to_string()))
    }
}
