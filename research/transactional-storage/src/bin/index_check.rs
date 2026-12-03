use plybyte_core::*;
use plybyte_transactional_experiments::{self as s, metadata_index as idx, Change, Result};
fn text(field: Field, mode: TextMatch, value: &str) -> Filter {
    Filter::Text {
        field,
        mode,
        value: value.into(),
    }
}
fn check(db: &dyn s::Store, games: &[Game], f: &Filter) -> Result<()> {
    let expected: Vec<_> = games
        .iter()
        .filter(|g| plybyte_conformance::filter(&g.header, f))
        .map(|g| g.header.id)
        .collect();
    let mut actual = vec![];
    if let Some(ids) = idx::candidates(db, f)? {
        for id in ids {
            let b = db.get(id)?.ok_or("stale key")?;
            if plybyte_conformance::filter(&s::decode_header(&b)?, f) {
                actual.push(id)
            }
        }
    } else {
        db.scan(&mut |id, b| {
            if plybyte_conformance::filter(&s::decode_header(b)?, f) {
                actual.push(id);
            }
            Ok(())
        })?;
    }
    assert_eq!(actual, expected, "{f:?}");
    Ok(())
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let path = std::path::Path::new(&a[2]);
    assert!(!path.exists());
    let engine = format!("{}+idx", a[1]);
    let mut db = s::open(&engine, path)?;
    let mut g = plybyte_conformance::sample_game();
    g.header.id = GameId(1);
    g.header.white.name = Some("Éléonore\0Иванов".into());
    g.header.black.name = Some(format!("{}日本語", "a".repeat(127)));
    g.header.date.year = Some(2020);
    g.header.white_elo = Some(2000);
    g.header.black_elo = Some(2100);
    let mut h = g.clone();
    h.header.id = GameId(2);
    let mut third = g.clone();
    third.header.id = GameId(u64::MAX);
    third.header.white.name = None;
    third.header.white_elo = None;
    let games = vec![g.clone(), h.clone(), third.clone()];
    db.apply(&games.iter().map(s::put).collect::<Result<Vec<_>>>()?, true)?;
    let mut filters = vec![
        Filter::All,
        text(Field::EitherPlayer, TextMatch::Prefix, "élé"),
        text(Field::White, TextMatch::Exact, "ÉLÉONORE\0ИВАНОВ"),
        text(
            Field::Black,
            TextMatch::Exact,
            h.header.black.name.as_deref().unwrap(),
        ),
        text(
            Field::Black,
            TextMatch::Prefix,
            &format!("{}日", "a".repeat(127)),
        ),
        Filter::Year {
            min: 2020,
            max: 2020,
        },
        Filter::Year {
            min: 2021,
            max: 2019,
        },
        Filter::EloBoth {
            min: 2000,
            max: 2100,
        },
        Filter::Not(Box::new(text(Field::White, TextMatch::Contains, "é"))),
        text(Field::EitherPlayer, TextMatch::Contains, "本語"),
    ];
    filters.push(Filter::And(vec![filters[1].clone(), filters[5].clone()]));
    filters.push(Filter::Or(vec![filters[1].clone(), filters[9].clone()]));
    for f in &filters {
        check(db.as_ref(), &games, f)?;
    }
    assert_eq!(
        idx::duplicates(db.as_ref(), &s::encode(&g)?)?,
        vec![GameId(1), GameId(2)]
    );
    let mut edited = h.clone();
    edited.header.white.name = Some("New player".into());
    let changes = [s::put(&edited)?, Change::Delete(GameId(1))];
    db.apply(&changes, false)?;
    for f in &filters {
        check(db.as_ref(), &games, f)?;
    }
    db.apply(&changes, true)?;
    let remaining = vec![edited, third];
    for f in &filters {
        check(db.as_ref(), &remaining, f)?;
    }
    assert!(idx::duplicates(db.as_ref(), &s::encode(&g)?)?.is_empty());
    drop(db);
    // Reopening without the +idx suffix must retain index maintenance.
    let mut db = s::open(&a[1], path)?;
    assert!(db.indexed());
    db.apply(&[s::put(&g)?], true)?;
    let mut remaining = remaining;
    remaining.insert(0, g);
    for f in &filters {
        check(db.as_ref(), &remaining, f)?;
    }
    println!(
        "{} index parity, rollback, edit/delete, reopen, duplicates: pass",
        a[1]
    );
    Ok(())
}
