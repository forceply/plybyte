//! Real canonical corpus on the actual sealed snapshot, not a memory store.
//! Index build is outside latency samples; modes run separately in fresh processes.
use plybyte_core::*;
use plybyte_index_lab::{Index, Mode, SnapshotSource};
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use serde_json::{json, Value};
use std::{fs::File, hint::black_box, path::Path, time::Instant};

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
    let mut outputs = Vec::new();
    for (case_id, metric) in [
        ("position-start-mainline-first", "first-page-total"),
        ("position-sampled-ply16", "first-page-total"),
        ("position-filtered", "aggregate"),
        ("position-start-mainline-all", "aggregate"),
    ] {
        let case = plan["cases"]
            .as_array()
            .ok_or("cases")?
            .iter()
            .find(|x| x["id"] == case_id)
            .ok_or("case")?;
        let q: Query = serde_json::from_value(case["query"].clone())?;
        let rows = idx.query(&source, &q, &c)?;
        let stats = idx
            .aggregate(&source, &q, &c)?
            .into_iter()
            .collect::<Vec<_>>();
        let full = json!({"exact_total":rows.len(),"rows":rows,"opening":stats});
        let req = PageRequest {
            limit: 50,
            after: None,
            exact_total: true,
        };
        let page = || -> Result<Page> { idx.page(&source, &q, &req, &c) };
        let aggregate = || -> Result<std::collections::BTreeMap<Option<MoveWord>, OpeningStats>> {
            idx.aggregate(&source, &q, &c)
        };
        let page_json = |p: Page| json!({"rows":p.rows,"has_next":p.next.is_some(),"exact_total":p.exact_total});
        let mut samples = Vec::with_capacity(30);
        let timed_result = if metric == "aggregate" {
            let warm = aggregate()?;
            for _ in 0..30 {
                let t = Instant::now();
                let x = black_box(aggregate()?);
                samples.push(t.elapsed().as_nanos() as u64);
                assert_eq!(x, warm);
            }
            json!(warm.into_iter().collect::<Vec<_>>())
        } else {
            let warm = page_json(page()?);
            for _ in 0..30 {
                let t = Instant::now();
                let x = black_box(page()?);
                samples.push(t.elapsed().as_nanos() as u64);
                assert_eq!(page_json(x), warm);
            }
            warm
        };
        outputs.push(json!({"case":case_id,"metric":metric,"result":full,"timed_result":timed_result,"samples_ns":samples}));
    }
    println!(
        "{}",
        json!({"mode":a[4],"canonical_sha256":generation["canonical_sha256"],"games":store.count(),"hydrate_ns":hydrate_ns,"index_build_ns":build_ns,"positions":idx.position_count(),"posting_payload_bytes":idx.posting_payload_bytes(),"key_payload_bytes":idx.key_payload_bytes(),"metadata_payload_bytes":idx.metadata_payload_bytes(),"aggregate_payload_bytes":idx.aggregate_payload_bytes(),"scope":"warm sealed snapshot; P3 index; source hydration and build excluded; payload estimates not total footprint","cases":outputs})
    );
    Ok(())
}
