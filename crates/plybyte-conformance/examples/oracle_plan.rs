//! Derive one deterministic read workload and exact oracle outputs from shared input.
use plybyte_conformance::{
    aggregate,
    canonical::read_records,
    query,
    workload::{cases, deep_offset, sample_indices},
};
use plybyte_core::*;
use serde_json::json;
use std::io::{BufReader, BufWriter, Write};

fn emit(
    out: &mut impl Write,
    value: &serde_json::Value,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    serde_json::to_writer(&mut *out, value)?;
    out.write_all(b"\n")?;
    Ok(())
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("canonical JSONL path required")?;
    let cancel = Cancel::default();
    let mut games = Vec::new();
    read_records(BufReader::new(std::fs::File::open(path)?), &cancel, |g| {
        games.push(g);
        Ok(())
    })?;
    if games.is_empty() {
        return Err("empty corpus".into());
    }
    let mut out = BufWriter::new(std::io::stdout().lock());
    let indices = sample_indices(games.len() as u64)
        .into_iter()
        .map(|i| i as usize)
        .collect::<Vec<_>>();
    let ids = indices
        .iter()
        .map(|&i| games[i].header.id)
        .collect::<Vec<_>>();
    let headers = indices
        .iter()
        .map(|&i| &games[i].header)
        .collect::<Vec<_>>();
    let bodies = indices.iter().map(|&i| &games[i]).collect::<Vec<_>>();
    emit(
        &mut out,
        &json!({"id":"header-random","kind":"retrieval","ids":ids,"result":headers}),
    )?;
    emit(
        &mut out,
        &json!({"id":"game-random","kind":"retrieval","ids":ids,"result":bodies}),
    )?;
    let cases = cases(&bodies)?;
    for (id, q) in cases {
        let rows = query(&games, &q, &cancel)?;
        let opening = q
            .position
            .as_ref()
            .map(|_| aggregate(&rows).into_iter().collect::<Vec<_>>());
        let total = rows.len();
        emit(
            &mut out,
            &json!({"id":id,"kind":"query","query":q,"page_sizes":[50,200],"exact_total":total,"deep_offset":deep_offset(total as u64),"result":{"rows":rows,"opening":opening,"exact_total":total}}),
        )?;
    }
    out.flush()?;
    Ok(())
}
