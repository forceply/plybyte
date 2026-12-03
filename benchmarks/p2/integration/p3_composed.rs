//! Real canonical corpus on the actual sealed snapshot, not a memory store.
//! Index build is outside latency samples; modes run separately in fresh processes.
use plybyte_core::*;
use plybyte_index_lab::{Index, Mode, SnapshotSource};
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use serde_json::{json, Value};
use std::{fs::File, path::Path, time::Instant};
#[path = "support/p3_cases.rs"]
mod p3_cases;

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let root = Path::new(&a[1]);
    let plan: Value = serde_json::from_reader(File::open(&a[2])?)?;
    let generation: Value = serde_json::from_reader(File::open(&a[3])?)?;
    if plan["canonical_sha256"] != generation["canonical_sha256"] {
        return Err("canonical projection mismatch".into());
    }
    let mode = match a[4].as_str() {
        "Adaptive" => Mode::Adaptive,
        "Hybrid" => Mode::Hybrid,
        _ => return Err("mode".into()),
    };
    let store = Sealed::open_with(root, ReadStrategy::Buffered)?;
    if plan["record_count"].as_u64() != Some(store.count()) {
        return Err("count".into());
    }
    let c = Cancel::default();
    let source = SnapshotSource(&store);
    let t = Instant::now();
    let mut games = Vec::new();
    store.stream(&c, &mut |g| {
        games.push(g);
        Ok(())
    })?;
    let hydrate_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    let idx = Index::build(store.id(), games, mode, &c)?;
    let build_ns = t.elapsed().as_nanos();
    let outputs = p3_cases::cases(&idx, &source, &plan, &c)?;
    println!(
        "{}",
        json!({"mode":a[4],"canonical_sha256":generation["canonical_sha256"],"games":store.count(),"hydrate_ns":hydrate_ns,"index_build_ns":build_ns,"positions":idx.position_count(),"posting_payload_bytes":idx.posting_payload_bytes(),"key_payload_bytes":idx.key_payload_bytes(),"metadata_payload_bytes":idx.metadata_payload_bytes(),"aggregate_payload_bytes":idx.aggregate_payload_bytes(),"scope":"warm sealed snapshot; P3 index; source hydration and build excluded; payload estimates not total footprint","cases":outputs})
    );
    Ok(())
}
