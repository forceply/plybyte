//! Isolated integration check against the pinned P3 implementation.
use plybyte_core::*;
use plybyte_index_lab::{Change, GenerationIndex, SnapshotSource};
use plybyte_transactional_experiments::{
    semantic::{CommittedChange, ExperimentalDb},
    Result as R,
};
use std::path::Path;
fn games(s: &dyn Snapshot, c: &Cancel) -> R<Vec<Game>> {
    let mut out = Vec::new();
    s.stream(c, &mut |g| {
        out.push(g);
        Ok(())
    })?;
    Ok(out)
}
fn parity(index: &GenerationIndex, s: &dyn Snapshot, c: &Cancel) -> R<()> {
    let all = games(s, c)?;
    for q in plybyte_conformance::fixtures::semantic_queries(&all) {
        let rows = plybyte_conformance::query(&all, &q, c)?;
        assert_eq!(index.query(&SnapshotSource(s), &q, c)?, rows);
        if q.position.is_some() {
            assert_eq!(
                index.aggregate(&SnapshotSource(s), &q, c)?,
                plybyte_conformance::aggregate(&rows)
            );
        }
    }
    Ok(())
}
fn advance(
    index: &GenerationIndex,
    db: &ExperimentalDb,
    c: &Cancel,
) -> R<(GenerationIndex, Box<dyn Snapshot>)> {
    let (s, delta) = db.snapshot_since(index.id())?;
    let changes = delta
        .into_iter()
        .map(|d| {
            Ok(match d {
                CommittedChange::Insert(id) => Change::Insert(s.game(id, c)?),
                CommittedChange::Replace(id) => Change::Replace(s.game(id, c)?),
                CommittedChange::Delete(id) => Change::Delete(id),
            })
        })
        .collect::<R<Vec<_>>>()?;
    let next = index.apply(s.id(), changes, c)?;
    Ok((next, s))
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let path = Path::new(&a[2]);
    assert!(!path.exists());
    let engine = format!("{}+idx", a[1]);
    let source = [25; 16];
    let db = ExperimentalDb::open(&engine, path, source)?;
    let c = Cancel::default();
    let mut tx = db.begin_write()?;
    for g in plybyte_conformance::fixtures::semantic_games()? {
        tx.insert(g)?;
    }
    tx.commit()?;
    let old = db.snapshot()?;
    let base = GenerationIndex::build(old.id(), games(old.as_ref(), &c)?, &c)?;
    parity(&base, old.as_ref(), &c)?;
    let mut tx = db.begin_write()?;
    tx.delete(GameId(1))?;
    let mut g = old.game(GameId(2), &c)?;
    g.header.white.name = Some("P3 handoff changed".into());
    g.line = old.game(GameId(3), &c)?.line;
    g.start = old.game(GameId(3), &c)?.start;
    g.header.mainline_plies = g.line.moves.len() as u32;
    tx.update(g)?;
    let inserted = tx.insert(plybyte_conformance::sample_game())?;
    tx.commit()?;
    drop(db);
    // Index publication intentionally delayed until after reopening.
    let db = ExperimentalDb::open(&engine, path, source)?;
    let (next, snap) = advance(&base, &db, &c)?;
    parity(&next, snap.as_ref(), &c)?;
    parity(&base, old.as_ref(), &c)?;
    let q = plybyte_conformance::suite::standard_queries().remove(0);
    assert_eq!(
        base.query(&SnapshotSource(snap.as_ref()), &q, &c),
        Err(Error::Conflict)
    );
    let mut tx = db.begin_write()?;
    tx.delete(inserted)?;
    tx.rollback()?;
    let (same, delta) = db.snapshot_since(next.id())?;
    assert!(delta.is_empty());
    parity(&next, same.as_ref(), &c)?;
    let mut tx = db.begin_write()?;
    tx.delete(inserted)?;
    tx.commit()?;
    let (last, final_snap) = advance(&next, &db, &c)?;
    parity(&last, final_snap.as_ref(), &c)?;
    let compacted = last.compact(&SnapshotSource(final_snap.as_ref()), &c)?;
    parity(&compacted, final_snap.as_ref(), &c)?;
    assert!(matches!(db.snapshot_since(base.id()), Err(Error::Conflict)));
    let rebuilt = GenerationIndex::build(final_snap.id(), games(final_snap.as_ref(), &c)?, &c)?;
    parity(&rebuilt, final_snap.as_ref(), &c)?;
    println!("{engine}: actual P3 generation index: insert/edit/delete, reopen, rollback, old readers, stale-generation refusal, compaction and rebuild parity passed");
    Ok(())
}
