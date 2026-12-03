//! End-to-end P1 snapshot to actual P2 immutable publication.
use plybyte_core::*;
use plybyte_sealed_experiment as p2;
use plybyte_transactional_experiments::{semantic::ExperimentalDb, Result as R};
use std::path::Path;
fn records(s: &dyn Snapshot, c: &Cancel) -> R<Vec<Game>> {
    let mut out = Vec::new();
    s.stream(c, &mut |g| {
        out.push(g);
        Ok(())
    })?;
    Ok(out)
}
fn compare(sealed: &p2::Sealed, s: &dyn Snapshot, c: &Cancel) -> R<()> {
    assert_eq!(sealed.id(), s.id());
    let g = records(s, c)?;
    plybyte_conformance::suite::assert_records(sealed, &g)?;
    for q in plybyte_conformance::fixtures::semantic_queries(&g)
        .into_iter()
        .filter(|q| q.position.is_none())
    {
        plybyte_conformance::suite::assert_query_path(
            sealed.id(),
            &g,
            &q,
            2,
            |q, p, c| sealed.query(q, p, c),
            |q, c| sealed.aggregate(q, c),
        )?;
    }
    assert!(sealed.verify(c)?.issues.is_empty());
    Ok(())
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let root = Path::new(&a[2]);
    std::fs::create_dir(root)?;
    let engine = format!("{}+idx", a[1]);
    let c = Cancel::default();
    let db = ExperimentalDb::open(&engine, &root.join("writable"), [26; 16])?;
    let mut tx = db.begin_write()?;
    for g in plybyte_conformance::fixtures::semantic_games()? {
        tx.insert(g)?;
    }
    tx.commit()?;
    let mut tx = db.begin_write()?;
    let aborted = tx.insert(plybyte_conformance::sample_game())?;
    tx.rollback()?;
    let (old, high) = db.snapshot_with_high_water()?;
    assert_eq!(high, aborted.0);
    let first = root.join("sealed");
    p2::seal(&first, old.as_ref(), high, &c)?;
    let pinned = p2::Sealed::open(&first)?;
    compare(&pinned, old.as_ref(), &c)?;
    assert_eq!(pinned.high_water(), high);
    let mut tx = db.begin_write()?;
    let inserted = tx.insert(plybyte_conformance::sample_game())?;
    assert!(inserted.0 > high);
    tx.commit()?;
    let (new, high) = db.snapshot_with_high_water()?;
    let id = p2::append(&first, old.id(), [new.game(inserted, &c)], &c)?;
    assert_eq!(id, new.id());
    let appended = p2::Sealed::open(&first)?;
    compare(&appended, new.as_ref(), &c)?;
    assert_eq!(appended.high_water(), high);
    compare(&pinned, old.as_ref(), &c)?;
    // P2 append is not an edit/delete API: a new immutable projection is
    // required. Old generations stay open, unchanged.
    let mut tx = db.begin_write()?;
    tx.delete(GameId(1))?;
    let mut g = new.game(GameId(2), &c)?;
    g.header.white.name = Some("new immutable projection".into());
    tx.update(g)?;
    tx.commit()?;
    let (latest, high) = db.snapshot_with_high_water()?;
    let second = root.join("rebuilt");
    p2::seal(&second, latest.as_ref(), high, &c)?;
    compare(&p2::Sealed::open(&second)?, latest.as_ref(), &c)?;
    compare(&appended, new.as_ref(), &c)?;
    compare(&pinned, old.as_ref(), &c)?;
    assert!(p2::append(&first, old.id(), [latest.game(GameId(2), &c)], &c).is_err());
    println!("{engine}: actual P2 seal/append/rebuild, exact records, high-water, queries and pinned prior generations passed");
    Ok(())
}
