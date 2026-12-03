//! Verify that real game records and exact metadata postings recover together.
use plybyte_core::*;
use plybyte_transactional_experiments::{self as s, metadata_index as idx, Change, Result};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};
fn game(id: u64, name: &str) -> Game {
    let mut g = plybyte_conformance::sample_game();
    g.header.id = GameId(id);
    g.header.white.name = Some(name.into());
    g
}
fn find(db: &dyn s::Store, name: &str) -> Result<Vec<GameId>> {
    let filter = Filter::Text {
        field: Field::White,
        mode: TextMatch::Exact,
        value: name.into(),
    };
    let mut result = Vec::new();
    for id in idx::candidates(db, &filter)?.ok_or("index absent")? {
        let b = db.get(id)?.ok_or("dangling posting")?;
        if plybyte_conformance::filter(&s::decode_header(&b)?, &filter) {
            result.push(id);
        }
    }
    // Independent full scan catches false negatives as well as false positives.
    let mut expected = Vec::new();
    db.scan(&mut |id, b| {
        if plybyte_conformance::filter(&s::decode_header(b)?, &filter) {
            expected.push(id);
        }
        Ok(())
    })?;
    assert_eq!(result, expected);
    Ok(result)
}
fn park(marker: &str) {
    println!("{marker}");
    std::io::stdout().flush().unwrap();
    loop {
        std::thread::park();
    }
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let engine = format!("{}+idx", a[1]);
    let path = Path::new(&a[2]);
    if let Some(mode) = a.get(3) {
        let mut db = s::open(&engine, path)?;
        db.apply_observed(
            &[
                s::put(&game(1, "new"))?,
                s::put(&game(3, "new"))?,
                Change::Delete(GameId(2)),
            ],
            true,
            &mut || {
                if mode == "before" {
                    park("PRECOMMIT")
                }
            },
        )?;
        park("ACK");
    }
    assert!(!path.exists());
    for mode in ["before", "after"] {
        let mut db = s::open(&engine, path)?;
        db.apply(
            &[
                s::put(&game(1, "old"))?,
                s::put(&game(2, "old"))?,
                Change::Delete(GameId(3)),
            ],
            true,
        )?;
        drop(db);
        let mut child = Command::new(std::env::current_exe()?)
            .args([&a[1], &a[2], mode])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
        assert_eq!(
            line.trim(),
            if mode == "before" { "PRECOMMIT" } else { "ACK" }
        );
        child.kill()?;
        child.wait()?;
        let db = s::open(&engine, path)?;
        let old = find(db.as_ref(), "old")?;
        let new = find(db.as_ref(), "new")?;
        if mode == "before" {
            assert_eq!(old, vec![GameId(1), GameId(2)]);
            assert!(new.is_empty());
        } else {
            assert!(old.is_empty());
            assert_eq!(new, vec![GameId(1), GameId(3)]);
        }
        println!("{engine} {mode}: data/index recovery parity pass");
    }
    Ok(())
}
