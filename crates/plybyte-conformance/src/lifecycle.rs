//! Reusable backend lifecycle tests. Run only against disposable databases.
use crate::{assert_snapshot, sample_game};
use plybyte_core::*;

/// Verifies atomic commit, rollback, generation isolation, edit/delete and cursor invalidation.
/// The backend must be newly created and empty, and support writable position queries.
pub fn assert_transaction_lifecycle(db: &dyn Database) -> Result<()> {
    let cancel = Cancel::default();
    let q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    let empty = db.snapshot()?;
    if empty.verify(&cancel)?.games != 0 {
        return Err(Error::Invalid("test requires empty database".into()));
    }
    let mut tx = db.begin_write()?;
    let mut a = sample_game();
    a.header.id = tx.insert(a.clone())?;
    let mut b = sample_game();
    b.header.id = tx.insert(b.clone())?;
    if a.header.id == b.header.id {
        return Err(Error::Corrupt("duplicate ID".into()));
    }
    let committed = tx.commit()?;
    let old = db.snapshot()?;
    if old.id() != committed
        || old.id() == empty.id()
        || empty.header(a.header.id) != Err(Error::NotFound)
    {
        return Err(Error::Corrupt("commit/snapshot isolation failure".into()));
    }
    assert_snapshot(old.as_ref(), &[a.clone(), b.clone()], &q, 1)?;
    let first = old.query(
        &q,
        &PageRequest {
            limit: 1,
            after: None,
            exact_total: true,
        },
        &cancel,
    )?;
    let cursor = first
        .next
        .ok_or_else(|| Error::Corrupt("missing continuation".into()))?;
    let mut tx = db.begin_write()?;
    tx.delete(a.header.id)?;
    tx.rollback()?;
    if db.snapshot()?.game(a.header.id, &cancel)? != a {
        return Err(Error::Corrupt("rollback leaked".into()));
    }
    let mut tx = db.begin_write()?;
    tx.delete(a.header.id)?;
    b.header.tags.insert("Edited".into(), "yes".into());
    tx.update(b.clone())?;
    tx.commit()?;
    let new = db.snapshot()?;
    if new.header(a.header.id) != Err(Error::NotFound)
        || old.game(a.header.id, &cancel)? != a
        || old
            .game(b.header.id, &cancel)?
            .header
            .tags
            .contains_key("Edited")
    {
        return Err(Error::Corrupt("delete/edit snapshot leakage".into()));
    }
    if new.query(
        &q,
        &PageRequest {
            limit: 1,
            after: Some(cursor),
            exact_total: true,
        },
        &cancel,
    ) != Err(Error::StaleCursor)
    {
        return Err(Error::Corrupt("stale cursor accepted".into()));
    }
    assert_snapshot(new.as_ref(), &[b], &q, 1)?;
    cancel.cancel();
    if new.query(
        &q,
        &PageRequest {
            limit: 1,
            after: None,
            exact_total: true,
        },
        &cancel,
    ) != Err(Error::Cancelled)
    {
        return Err(Error::Corrupt("cancellation lost".into()));
    }
    Ok(())
}

/// Recovery oracle for a fault-injected, reopened backend. A crash before acknowledgment may
/// expose either complete state; an acknowledged durable commit MUST expose the new state.
pub fn assert_recovery(
    snapshot: &dyn StorageSnapshot,
    before: &[Game],
    after: &[Game],
    acknowledged: bool,
) -> Result<()> {
    let mut actual = Vec::new();
    snapshot.stream(&Cancel::default(), &mut |g| {
        actual.push(g);
        Ok(())
    })?;
    actual.sort_by_key(|g| g.header.id);
    let mut before = before.to_vec();
    before.sort_by_key(|g| g.header.id);
    let mut after = after.to_vec();
    after.sort_by_key(|g| g.header.id);
    if actual == after || (!acknowledged && actual == before) {
        Ok(())
    } else {
        Err(Error::Corrupt("torn or lost durable commit".into()))
    }
}
