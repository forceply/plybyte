//! Derive one deterministic read workload and exact oracle outputs from shared input.
use gigachess::{Board, Move};
use plybyte_conformance::{aggregate, canonical::read_records, query, suite::standard_queries};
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
fn after(game: &Game, n: usize) -> Result<Start> {
    let mut b: Board = game.start.board()?;
    for node in game.line.moves.iter().take(n) {
        b.play(Move::from_word(node.word))
            .map_err(|_| Error::Corrupt("invalid workload sample move".into()))?;
    }
    Ok(Start::Board96(
        b.to_board96()
            .map_err(|e| Error::Invalid(e.to_string()))?
            .to_vec(),
    ))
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
    let mut seed = 20261203u64;
    let mut indices = std::collections::BTreeSet::new();
    while indices.len() < 128.min(games.len()) {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        indices.insert((seed % games.len() as u64) as usize);
    }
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
    let names = [
        "metadata-id",
        "metadata-year-ascending",
        "metadata-year-descending",
        "metadata-elo-descending",
        "metadata-complex",
        "metadata-not-unicode",
        "metadata-empty",
        "position-start-mainline-first",
        "position-start-mainline-all",
        "position-start-variations-first",
        "position-start-variations-all",
        "position-partial",
        "position-filtered",
    ];
    let qs = standard_queries();
    assert_eq!(qs.len(), names.len());
    let mut cases = names.into_iter().zip(qs).collect::<Vec<_>>();
    if let Some(&i) = indices.iter().find(|&&i| games[i].line.moves.len() >= 16) {
        let position = after(&games[i], 16)?;
        cases.push((
            "position-sampled-ply16",
            Query {
                filter: Filter::All,
                position: Some(PositionQuery {
                    position: Position::Exact(position),
                    scope: Scope::Mainline,
                    occurrences: Occurrences::All,
                }),
                sort: Sort::Id,
            },
        ));
    }
    for (id, q) in cases {
        let rows = query(&games, &q, &cancel)?;
        let opening = q
            .position
            .as_ref()
            .map(|_| aggregate(&rows).into_iter().collect::<Vec<_>>());
        let total = rows.len();
        emit(
            &mut out,
            &json!({"id":id,"kind":"query","query":q,"page_sizes":[50,200],"exact_total":total,"deep_offset":(total>50).then_some((total.saturating_sub(1)/2/50).max(1)*50),"result":{"rows":rows,"opening":opening,"exact_total":total}}),
        )?;
    }
    out.flush()?;
    Ok(())
}
