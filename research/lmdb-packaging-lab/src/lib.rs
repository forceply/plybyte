//! Lab only: owned result bytes, no exported native handles or mapped slices.
use heed::{types::Bytes, CommitOrAbort, EnvFlags, EnvOpenOptions};
use std::path::Path;

type R<T> = Result<T, Box<dyn std::error::Error>>;
fn version() -> String {
    let v = heed::lmdb_version();
    format!("{}.{}.{}", v.major, v.minor, v.patch)
}
fn read(path: &str, key: &[u8]) -> R<Vec<u8>> {
    if version() != "1.0.3" {
        return Err("unexpected linked LMDB version".into());
    }
    if key.len() != 8 {
        return Err("game ID must be eight big-endian bytes".into());
    }
    // Lab owns an isolated immutable fixture. Do not truncate or replace it
    // while open. No borrowed value or native handle escapes the transaction.
    let env = unsafe {
        EnvOpenOptions::new()
            .max_dbs(16)
            .flags(EnvFlags::NO_SUB_DIR | EnvFlags::READ_ONLY)
            .open(Path::new(path))?
    };
    let outcome = (|| -> R<Vec<u8>> {
        let tx = env.read_txn()?;
        let db = env
            .open_databases_and_commit(tx, |dbo, tx| -> R<_> {
                Ok(CommitOrAbort::<_, ()>::Commit(
                    dbo.open_database::<Bytes, Bytes>(tx, Some("headers"))?,
                ))
            })?
            .unwrap_commit()
            .ok_or("missing headers")?;
        let tx = env.read_txn()?;
        Ok(db.get(&tx, key)?.ok_or("missing game")?.to_vec())
    })();
    env.prepare_for_closing().wait();
    outcome
}

// Lab mutation of opaque records, not a separate chess engine. The supplied
// record is a fixture-validated header. Real application writes must go via
// the shared transactional chess API and maintain all affected indexes.
fn write(path: &str, key: &[u8], value: &[u8], create: bool) -> R<()> {
    if version() != "1.0.3" || key.len() != 8 || value.len() > 16 * 1024 * 1024 {
        return Err("invalid version, key or record length".into());
    }
    if create {
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)?;
    }
    let env = unsafe {
        EnvOpenOptions::new()
            .max_dbs(16)
            .map_size(32 * 1024 * 1024)
            .flags(EnvFlags::NO_SUB_DIR)
            .open(Path::new(path))?
    };
    let outcome = (|| -> R<()> {
        let tx = env.write_txn()?;
        env.create_databases_and_commit(tx, |dbo, tx| -> R<_> {
            let db = if create {
                dbo.create_database::<Bytes, Bytes>(tx, Some("headers"))?
            } else {
                dbo.open_database::<Bytes, Bytes>(tx, Some("headers"))?
                    .ok_or("missing headers")?
            };
            db.put(tx, key, value)?;
            Ok(CommitOrAbort::<_, ()>::Commit(()))
        })?
        .unwrap_commit();
        env.force_sync()?;
        Ok(())
    })();
    env.prepare_for_closing().wait();
    outcome
}
#[cfg(feature = "python")]
mod python {
    use pyo3::{exceptions::PyValueError, prelude::*, types::PyBytes};
    #[pyfunction]
    fn native_version() -> String {
        super::version()
    }
    #[pyfunction]
    fn read_header<'py>(py: Python<'py>, path: &str, key: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
        let value = super::read(path, key).map_err(|e| PyValueError::new_err(e.to_string()))?;
        Ok(PyBytes::new(py, &value))
    }
    #[pyfunction]
    fn write_header(path: &str, key: &[u8], value: &[u8], create: bool) -> PyResult<()> {
        super::write(path, key, value, create).map_err(|e| PyValueError::new_err(e.to_string()))
    }
    #[pymodule]
    fn plybyte_native_probe(m: &Bound<'_, PyModule>) -> PyResult<()> {
        m.add_function(wrap_pyfunction!(native_version, m)?)?;
        m.add_function(wrap_pyfunction!(read_header, m)?)?;
        m.add_function(wrap_pyfunction!(write_header, m)?)?;
        Ok(())
    }
}
#[cfg(feature = "node")]
mod node {
    use napi::bindgen_prelude::Buffer;
    use napi_derive::napi;
    #[napi(js_name = "nativeVersion")]
    pub fn native_version() -> String {
        super::version()
    }
    #[napi(js_name = "readHeader")]
    pub fn read_header(path: String, key: Buffer) -> napi::Result<Buffer> {
        super::read(&path, &key)
            .map(Buffer::from)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }
    #[napi(js_name = "writeHeader")]
    pub fn write_header(
        path: String,
        key: Buffer,
        value: Buffer,
        create: bool,
    ) -> napi::Result<()> {
        super::write(&path, &key, &value, create)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }
}
