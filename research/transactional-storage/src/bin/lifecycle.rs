use plybyte_core::{Cancel, Database, GameId};
use plybyte_transactional_experiments::{semantic::ExperimentalDb, Result};
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let p = std::path::Path::new(&a[2]);
    assert!(!p.exists());
    let id;
    {
        let db = ExperimentalDb::open(&a[1], p, [9; 16])?;
        plybyte_conformance::lifecycle::assert_transaction_lifecycle(&db)?;
        id = db.snapshot()?.id();
    }
    let db = ExperimentalDb::open(&a[1], p, [9; 16])?;
    let snapshot = db.snapshot()?;
    assert_eq!(snapshot.id(), id);
    assert_eq!(snapshot.verify(&Cancel::default())?.games, 1);
    assert!(snapshot.header(GameId(1)).is_err());
    println!("{} shared lifecycle + reopen: pass", a[1]);
    Ok(())
}
