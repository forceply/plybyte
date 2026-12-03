use plybyte_core::*;
use plybyte_index_lab::{Index, Source};
use serde_json::{json, Value};
use std::{hint::black_box, time::Instant};
pub fn cases(
    idx: &Index,
    source: &impl Source,
    plan: &Value,
    c: &Cancel,
) -> std::result::Result<Vec<Value>, Box<dyn std::error::Error>> {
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
        let rows = idx.query(source, &q, c)?;
        let stats = idx
            .aggregate(source, &q, c)?
            .into_iter()
            .collect::<Vec<_>>();
        let full = json!({"exact_total":rows.len(),"rows":rows,"opening":stats});
        let req = PageRequest {
            limit: 50,
            after: None,
            exact_total: true,
        };
        let page = || -> Result<Page> { idx.page(source, &q, &req, c) };
        let aggregate = || -> Result<std::collections::BTreeMap<Option<MoveWord>, OpeningStats>> {
            idx.aggregate(source, &q, c)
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
    Ok(outputs)
}
