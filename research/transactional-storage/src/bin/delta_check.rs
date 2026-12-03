use plybyte_core::*;
use plybyte_transactional_experiments::{
    semantic::{CommittedChange, ExperimentalDb},
    Result,
};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let engine = format!("{}+idx", a[1]);
    let path = Path::new(&a[2]);
    let source = [21; 16];
    let c = Cancel::default();
    if let Some(mode) = a.get(3) {
        let db = ExperimentalDb::open(&engine, path, source)?;
        let old = db.snapshot()?;
        let mut tx = db.begin_write()?;
        let mut g = old.game(GameId(1), &c)?;
        g.header.white.name = Some("edited".into());
        tx.update(g)?;
        tx.delete(GameId(2))?;
        let id = tx.insert(plybyte_conformance::sample_game())?;
        if mode == "after" {
            tx.commit()?;
        }
        println!("READY {}", id.0);
        std::io::stdout().flush()?;
        loop {
            std::thread::park();
        }
    }
    assert!(!path.exists());
    let db = ExperimentalDb::open(&engine, path, source)?;
    let empty = db.snapshot()?;
    let mut tx = db.begin_write()?;
    let first = tx.insert(plybyte_conformance::sample_game())?;
    let second = tx.insert(plybyte_conformance::sample_game())?;
    let cancelled = tx.insert(plybyte_conformance::sample_game())?;
    tx.delete(cancelled)?;
    let committed = tx.commit()?;
    let (old, d) = db.snapshot_since(empty.id())?;
    assert_eq!(old.id(), committed);
    assert_eq!(
        d,
        vec![
            CommittedChange::Insert(first),
            CommittedChange::Insert(second)
        ]
    );
    drop(db);
    for mode in ["before", "after"] {
        let mut child = Command::new(std::env::current_exe()?)
            .args([&a[1], &a[2], mode])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
        let id: u64 = line
            .strip_prefix("READY ")
            .ok_or("child failed")?
            .trim()
            .parse()?;
        child.kill()?;
        child.wait()?;
        let db = ExperimentalDb::open(&engine, path, source)?;
        let (snap, delta) = db.snapshot_since(committed)?;
        if mode == "before" {
            assert_eq!(snap.id(), committed);
            assert!(delta.is_empty());
            assert_eq!(snap.verify(&c)?.games, 2);
        } else {
            assert_eq!(snap.id().generation, committed.generation + 1);
            assert_eq!(
                delta,
                vec![
                    CommittedChange::Replace(first),
                    CommittedChange::Delete(second),
                    CommittedChange::Insert(GameId(id))
                ]
            );
            assert!(snap.game(second, &c).is_err());
            assert_eq!(
                snap.game(first, &c)?.header.white.name.as_deref(),
                Some("edited")
            );
            assert_eq!(snap.verify(&c)?.games, 2);
            assert!(matches!(
                db.snapshot_since(empty.id()),
                Err(Error::Conflict)
            ));
        }
    }
    assert_eq!(old.verify(&c)?.games, 2);
    println!("{engine} atomic committed delta, aborted ID reservation, process termination and generation mismatch: pass");
    Ok(())
}
