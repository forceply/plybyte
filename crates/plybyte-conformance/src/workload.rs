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
    cases.extend(professional_opening_queries(sample));
    Ok(cases)
}
/// Reproducible multi-parameter opening analysis; the sampled player case
/// intentionally uses a real corpus identity, not a fabricated name.
pub fn professional_opening_queries(sample: &[&Game]) -> Vec<(&'static str, Query)> {
    let query = |filter| Query {
        filter,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    };
    let mut qs = vec![(
        "position-numeric-professional",
        query(Filter::And(vec![
            Filter::Year {
                min: 2015,
                max: 2025,
            },
            Filter::EloBoth {
                min: 2200,
                max: 2800,
            },
            Filter::Result(Fact::Value(Score::Draw)),
        ])),
    )];
    if let Some(g) = sample.iter().find(|g| {
        g.start == Start::Standard
            && g.header.white.name.as_ref().is_some_and(|n| !n.is_empty())
            && g.header.date.year_opt().is_some()
            && crate::known_rating(g.header.white_elo).is_some_and(|n| u16::try_from(n).is_ok())
            && crate::known_rating(g.header.black_elo).is_some_and(|n| u16::try_from(n).is_ok())
    }) {
        let h = &g.header;
        let year = h.date.year_opt().unwrap();
        let a = u16::try_from(crate::known_rating(h.white_elo).unwrap()).unwrap();
        let b = u16::try_from(crate::known_rating(h.black_elo).unwrap()).unwrap();
        qs.push((
            "position-professional",
            query(Filter::And(vec![
                Filter::Text {
                    field: Field::EitherPlayer,
                    mode: TextMatch::Exact,
                    value: h.white.name.clone().unwrap(),
                },
                Filter::Year {
                    min: year.saturating_sub(2),
                    max: year.saturating_add(2),
                },
                Filter::EloBoth {
                    min: a.min(b).saturating_sub(100),
                    max: a.max(b).saturating_add(100),
                },
            ])),
        ));
    }
    qs.push((
        "position-result-broad",
        query(Filter::Result(Fact::Value(Score::Draw))),
    ));
    if let Some(g) = sample.iter().find(|g| {
        g.start == Start::Standard
            && g.header.date.year_opt().is_some()
            && crate::known_rating(g.header.white_elo).is_some_and(|n| u16::try_from(n).is_ok())
            && crate::known_rating(g.header.black_elo).is_some_and(|n| u16::try_from(n).is_ok())
    }) {
        let h = &g.header;
        let year = h.date.year_opt().unwrap();
        let a = u16::try_from(crate::known_rating(h.white_elo).unwrap()).unwrap();
        let b = u16::try_from(crate::known_rating(h.black_elo).unwrap()).unwrap();
        qs.push((
            "position-numeric-nonempty",
            query(Filter::And(vec![
                Filter::Year {
                    min: year.saturating_sub(3),
                    max: year.saturating_add(3),
                },
                Filter::EloBoth {
                    min: a.min(b).saturating_sub(100),
                    max: a.max(b).saturating_add(100),
                },
                Filter::Result(h.result),
            ])),
        ));
        if let (Some(event), Some(eco)) = (h.event.name.as_ref(), h.eco.as_ref()) {
            qs.push((
                "position-event-eco",
                query(Filter::And(vec![
                    Filter::Text {
                        field: Field::Event,
                        mode: TextMatch::Exact,
                        value: event.clone(),
                    },
                    Filter::Text {
                        field: Field::Eco,
                        mode: TextMatch::Exact,
                        value: eco.clone(),
                    },
                    Filter::Year {
                        min: year.saturating_sub(2),
                        max: year.saturating_add(2),
                    },
                    Filter::Result(h.result),
                ])),
            ));
        }
    }
    qs
}
pub fn deep_offset(total: u64) -> Option<u64> {
    (total > 50).then_some((total.saturating_sub(1) / 2 / 50).max(1) * 50)
}
