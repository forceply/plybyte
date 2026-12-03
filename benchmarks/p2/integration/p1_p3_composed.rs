//! Fixed P3 Hybrid index, native read-only SQLite or LMDB payload storage.
//! Build the exact same logical index from the same verified sealed source.
use plybyte_core::*;
use plybyte_index_lab::{Index, Mode, Source};
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use plybyte_transactional_experiments as p1;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs::File, path::Path, time::Instant};
#[path = "support/p3_cases.rs"]
mod p3_cases;
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Native {
    sid: SnapshotId,
    store: Box<dyn p1::Store>,
}
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
impl Source for Native {
    fn id(&self) -> SnapshotId {
        self.sid
    }
    fn header(&self, id: GameId) -> Result<Header> {
        p1::decode_header(&self.store.get(id).map_err(io)?.ok_or(Error::NotFound)?).map_err(io)
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        p1::decode(&self.store.get(id).map_err(io)?.ok_or(Error::NotFound)?).map_err(io)
    }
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
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let plan: Value = serde_json::from_reader(File::open(&a[2])?)?;
    let generation: Value = serde_json::from_reader(File::open(&a[3])?)?;
    let engine = &a[4];
    let dest = Path::new(&a[5]);
    if !matches!(engine.as_str(), "sqlite-optimized" | "lmdb") {
        return Err("unsupported engine".into());
    }
    if plan["canonical_sha256"] != generation["canonical_sha256"] {
        return Err("projection identity".into());
    }
    let source = Sealed::open_with(Path::new(&a[1]), ReadStrategy::Buffered)?;
    if plan["record_count"].as_u64() != Some(source.count()) {
        return Err("count".into());
    }
    std::fs::create_dir(dest)?;
    let path = dest.join("engine");
    let c = Cancel::default();
    let t = Instant::now();
    let mut writer = p1::open(engine, &path)?;
    let mut expected = Sha256::new();
    let mut batch = Vec::with_capacity(1000);
    source.stream(&c, &mut |g| {
        serde_json::to_writer(&mut expected, &g).map_err(io)?;
        expected.update(b"\n");
        batch.push(p1::put(&g).map_err(io)?);
        if batch.len() == 1000 {
            writer.import_fresh(&batch).map_err(io)?;
            batch.clear();
        }
        Ok(())
    })?;
    if !batch.is_empty() {
        writer.import_fresh(&batch)?;
    }
    drop(writer);
    let import_ns = t.elapsed().as_nanos();
    let bytes = size(dest)?;
    let (mut store, ro) = p1::open_readonly(engine, &path)?;
    assert!(ro);
    assert!(store.apply(&[], true).is_err());
    let mut digest = Sha256::new();
    let mut games = Vec::new();
    let t = Instant::now();
    store.scan(&mut |id, b| {
        let g = p1::decode(b)?;
        assert_eq!(id, g.header.id);
        serde_json::to_writer(&mut digest, &g)?;
        digest.update(b"\n");
        games.push(g);
        Ok(())
    })?;
    let hydrate_ns = t.elapsed().as_nanos();
    assert_eq!(games.len() as u64, source.count());
    let actual = format!("{:x}", digest.finalize());
    assert_eq!(actual, format!("{:x}", expected.finalize()));
    assert_eq!(generation["canonical_sha256"], actual);
    let reader = Native {
        sid: source.id(),
        store,
    };
    let t = Instant::now();
    let idx = Index::build(reader.id(), games, Mode::Hybrid, &c)?;
    let build_ns = t.elapsed().as_nanos();
    let outputs = p3_cases::cases(&idx, &reader, &plan, &c)?;
    println!(
        "{}",
        json!({"mode":engine,"index":"Hybrid","canonical_sha256":actual,"games":source.count(),"storage_bytes":bytes,"import_ns":import_ns,"hydrate_ns":hydrate_ns,"index_build_ns":build_ns,"positions":idx.position_count(),"posting_payload_bytes":idx.posting_payload_bytes(),"key_payload_bytes":idx.key_payload_bytes(),"metadata_payload_bytes":idx.metadata_payload_bytes(),"aggregate_payload_bytes":idx.aggregate_payload_bytes(),"scope":"identical P3 Hybrid index; native P1 read-only storage; warm query, build excluded; memory payload estimate only","cases":outputs})
    );
    Ok(())
}
