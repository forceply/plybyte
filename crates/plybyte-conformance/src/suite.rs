//! Shared correctness vectors for both stand-alone storage and composed index queries.
use crate::{aggregate, query};
use plybyte_core::*;
use std::collections::BTreeMap;

/// The same queries are run against storage-only and storage+index paths.
/// These deliberately exercise empty results, unknown metadata, all sort orders,
/// first/all occurrence and mainline/variation scope, partial masks and terminal hits.
pub fn standard_queries() -> Vec<Query> {
    let mut v = Vec::new();
    let mut add = |filter, position, sort| {
        v.push(Query {
            filter,
            position,
            sort,
        })
    };
    for sort in [
        Sort::Id,
        Sort::YearAscending,
        Sort::YearDescending,
        Sort::WhiteEloDescending,
    ] {
        add(Filter::All, None, sort);
    }
    add(
        Filter::And(vec![
            Filter::EloBoth {
                min: 2500,
                max: u16::MAX,
            },
            Filter::Year {
                min: 2015,
                max: 2025,
            },
            Filter::Text {
                field: Field::Eco,
                mode: TextMatch::Prefix,
                value: "B".into(),
            },
            Filter::Result(Fact::Value(Score::BlackWin)),
        ]),
        None,
        Sort::WhiteEloDescending,
    );
    add(
        Filter::Not(Box::new(Filter::Text {
            field: Field::EitherPlayer,
            mode: TextMatch::Contains,
            value: "å".into(),
        })),
        None,
        Sort::Id,
    );
    add(Filter::Or(vec![]), None, Sort::Id);
    for scope in [Scope::Mainline, Scope::AllVariations] {
        for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
            add(
                Filter::All,
                Some(PositionQuery {
                    position: Position::Exact(Start::Standard),
                    scope,
                    occurrences,
                }),
                Sort::Id,
            );
        }
    }
    add(
        Filter::All,
        Some(PositionQuery {
            position: Position::Partial {
                masks: vec![PieceMask {
                    color: 0,
                    role: 0,
                    required: 1 << 12,
                    forbidden: 1 << 28,
                }],
                turn: Some(0),
            },
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        Sort::YearDescending,
    );
    add(
        Filter::Result(Fact::Value(Score::Draw)),
        Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::All,
        }),
        Sort::WhiteEloDescending,
    );
    v
}
/// Query surface as closures, not a new runtime trait. A storage snapshot and
/// an index composed with the same snapshot can use this exact conformance.
pub fn assert_query_path(
    id: Snapshot,
    games: &[Game],
    q: &Query,
    page_size: u32,
    mut page: impl FnMut(&Query, &PageRequest, &Cancel) -> Result<Page>,
    mut opening: impl FnMut(&Query, &Cancel) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>>,
) -> Result<()> {
    if page_size == 0 {
        return Err(Error::Invalid("zero conformance page size".into()));
    }
    let c = Cancel::default();
    let expected = query(games, q, &c)?;
    let mut after = None;
    let mut consumed = 0;
    loop {
        let request = PageRequest {
            limit: page_size,
            after: after.clone(),
            exact_total: true,
        };
        let actual = page(q, &request, &c)?;
        if actual.exact_total != Some(expected.len() as u64)
            || actual.rows.len() > page_size as usize
        {
            return Err(Error::Corrupt("count/page size differs".into()));
        }
        let end = consumed + actual.rows.len();
        if expected.get(consumed..end) != Some(actual.rows.as_slice()) {
            return Err(Error::Corrupt("ordered page differs".into()));
        }
        if let Some(cursor) = &actual.next {
            if cursor.snapshot != id
                || actual.rows.is_empty()
                || end >= expected.len()
                || after.as_ref() == Some(cursor)
            {
                return Err(Error::Corrupt("invalid continuation".into()));
            }
        } else if end != expected.len() {
            return Err(Error::Corrupt("early terminal page".into()));
        }
        // Omitting total must not change result membership or order.
        let without_total = page(
            q,
            &PageRequest {
                exact_total: false,
                ..request
            },
            &c,
        )?;
        if without_total.rows != actual.rows
            || without_total.next.is_some() != actual.next.is_some()
            || without_total
                .exact_total
                .is_some_and(|n| n != expected.len() as u64)
        {
            return Err(Error::Corrupt(
                "optional total changed page semantics".into(),
            ));
        }
        consumed = end;
        after = actual.next;
        if after.is_none() {
            break;
        }
    }
    if q.position.is_some() && opening(q, &c)? != aggregate(&expected) {
        return Err(Error::Corrupt("opening aggregate mismatch".into()));
    }
    let zero = page(
        q,
        &PageRequest {
            limit: 0,
            after: None,
            exact_total: false,
        },
        &c,
    );
    if !matches!(zero, Err(Error::Invalid(_))) {
        return Err(Error::Corrupt("zero page size accepted".into()));
    }
    c.cancel();
    if page(
        q,
        &PageRequest {
            limit: page_size,
            after: None,
            exact_total: true,
        },
        &c,
    ) != Err(Error::Cancelled)
    {
        return Err(Error::Corrupt("pre-cancelled query did not cancel".into()));
    }
    Ok(())
}
/// A full stored-record comparison independent of the query path.
pub fn assert_records(snapshot: &dyn StorageSnapshot, games: &[Game]) -> Result<()> {
    let c = Cancel::default();
    let mut expected = games.iter().collect::<Vec<_>>();
    expected.sort_by_key(|g| g.header.id);
    let mut pos = 0;
    snapshot.stream(&c, &mut |g| {
        if expected.get(pos).copied() != Some(&g) {
            return Err(Error::Corrupt("stream record or order mismatch".into()));
        }
        pos += 1;
        Ok(())
    })?;
    if pos != expected.len() {
        return Err(Error::Corrupt("stream missing records".into()));
    }
    for g in expected {
        if snapshot.header(g.header.id)? != g.header || snapshot.game(g.header.id, &c)? != *g {
            return Err(Error::Corrupt("random record differs".into()));
        }
    }
    Ok(())
}
