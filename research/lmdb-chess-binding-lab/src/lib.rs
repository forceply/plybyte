//! Thin test bindings over the same native Rust qualification API.
use plybyte_core::*;
use plybyte_index_lab::Source;
use plybyte_transactional_experiments::unified_api::{Mutation, UnifiedLab};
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
            check(raw::mdb_env_set_maxdbs(env, 8))?;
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
            "verify" => Ok(db.read(|p, c| {
                Ok(json!({"snapshot":p.id(),"games":p.verify(c)?,"native_version":version()}))
            })?),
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
            "page" => {
                let q: Query = serde_json::from_value(request["query"].clone())?;
                let page: PageRequest = serde_json::from_value(request["page"].clone())?;
                Ok(db.read(|p, c| {
                    Ok(serde_json::to_value(p.page(&q, &page, c)?)
                        .map_err(|e| Error::Invalid(e.to_string()))?)
                })?)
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
                    if let Some(g) = item.get("replace") {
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
    #[pymodule]
    fn plybyte_chess_probe(m: &Bound<'_, PyModule>) -> PyResult<()> {
        m.add_function(wrap_pyfunction!(native_version, m)?)?;
        m.add_function(wrap_pyfunction!(execute, m)?)?;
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
    #[napi(js_name = "execute")]
    pub fn execute(path: String, request: String) -> napi::Result<String> {
        super::execute(&path, &request).map_err(|e| napi::Error::from_reason(e.to_string()))
    }
}
