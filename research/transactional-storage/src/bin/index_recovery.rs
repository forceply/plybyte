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
    #[cfg(feature = "consolidation")]
    if name == "new" {
        g.line.moves.clear();
        g.header.mainline_plies = 0;
    }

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
    #[cfg(feature = "consolidation")]
    if let Some(mode) = a.get(3) {
        if mode == "space-init" {
            if path.exists() {
                return Err("fresh scratch required".into());
            }
            let mut db = s::open(&engine, path)?;
            db.apply(&[s::put(&game(1, "old"))?, s::put(&game(2, "old"))?], true)?;
            return Ok(());
        }
        if mode == "space-write" {
            let mut db = s::open(&engine, path)?;
            let mut changes = vec![Change::Delete(GameId(1)), s::put(&game(2, "new"))?];
            for id in 10..90 {
                let mut g = game(id, "new");
                g.line.initial_comments.push("x".repeat(1024 * 1024));
                changes.push(s::put(&g)?);
            }
            db.apply(&changes, true)?;
            return Ok(());
        }
        if mode == "space-check" {
            let db = s::open(&engine, path)?;
            assert_eq!(find(db.as_ref(), "old")?, vec![GameId(1), GameId(2)]);
            assert!(find(db.as_ref(), "new")?.is_empty());
            let mut ids = Vec::new();
            db.scan(&mut |id, b| {
                assert_eq!(s::decode(b)?, game(id.0, "old"));
                ids.push(id);
                Ok(())
            })?;
            assert_eq!(ids, vec![GameId(1), GameId(2)]);
            let mut actual = Vec::new();
            s::position_keys::visit(db.as_ref(), &Start::Standard, &mut |h| {
                actual.push(h);
                Ok(())
            })?;
            let q = PositionQuery {
                position: Position::Exact(Start::Standard),
                scope: Scope::Mainline,
                occurrences: Occurrences::All,
            };
            let mut expected = Vec::new();
            for id in ids {
                expected.extend(plybyte_conformance::position_hits(
                    &game(id.0, "old"),
                    &q,
                    &Cancel::default(),
                )?);
            }
            actual.sort();
            expected.sort();
            assert_eq!(actual, expected);
            println!("{engine}: ENOSPC game+position+metadata parity pass");
            return Ok(());
        }
    }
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
        #[cfg(feature = "consolidation")]
        {
            let mut board = game(1, "old").start.board()?;
            let sample = game(1, "old");
            if let Some(node) = sample.line.moves.first() {
                board.play(gigachess::Move::from_word(node.word))?;
                let target = Start::Board96(board.to_board96()?.to_vec());
                let q = PositionQuery {
                    position: Position::Exact(target.clone()),
                    scope: Scope::Mainline,
                    occurrences: Occurrences::All,
                };
                let mut expected = Vec::new();
                db.scan(&mut |_, b| {
                    expected.extend(plybyte_conformance::position_hits(
                        &s::decode(b)?,
                        &q,
                        &Cancel::default(),
                    )?);
                    Ok(())
                })?;
                let mut actual = Vec::new();
                s::position_keys::visit(db.as_ref(), &target, &mut |h| {
                    actual.push(h);
                    Ok(())
                })?;
                actual.sort();
                expected.sort();
                assert_eq!(actual, expected);
                assert_eq!(actual.is_empty(), mode == "after");
            } else {
                return Err("invalid test sample".into());
            }
        }
        println!("{engine} {mode}: data/index recovery parity pass");
    }
    Ok(())
}
