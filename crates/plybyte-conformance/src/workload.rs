//! Shared deterministic benchmark case selection, independent of storage.
use crate::suite::standard_queries;
use gigachess::Move;
use plybyte_core::*;
use std::collections::BTreeSet;

pub const SEED: u64 = 20261203;
pub fn sample_indices(count: u64) -> BTreeSet<u64> {
    let mut indices = BTreeSet::new();
    let mut seed = SEED;
    while (indices.len() as u64) < 128.min(count) {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        indices.insert(seed % count);
    }
    indices
}
pub fn cases(sample: &[&Game]) -> Result<Vec<(&'static str, Query)>> {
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
    if let Some(g) = sample.iter().find(|g| g.line.moves.len() >= 16) {
        let mut b = g.start.board()?;
        for n in g.line.moves.iter().take(16) {
            b.play(Move::from_word(n.word))
                .map_err(|_| Error::Corrupt("invalid workload sample move".into()))?;
        }
        cases.push((
            "position-sampled-ply16",
            Query {
                filter: Filter::All,
                position: Some(PositionQuery {
                    position: Position::Exact(Start::Board96(
                        b.to_board96()
                            .map_err(|e| Error::Invalid(e.to_string()))?
                            .to_vec(),
                    )),
                    scope: Scope::Mainline,
                    occurrences: Occurrences::All,
                }),
                sort: Sort::Id,
            },
        ));
    }
    Ok(cases)
}
pub fn deep_offset(total: u64) -> Option<u64> {
    (total > 50).then_some((total.saturating_sub(1) / 2 / 50).max(1) * 50)
}
