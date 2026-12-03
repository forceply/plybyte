// Deterministic process termination, not a power-loss simulator.
use plybyte_core::GameId;
use plybyte_transactional_experiments::{open, Change, Result};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};
fn put(i: u64, v: u8) -> Change {
    Change::Put(GameId(i), vec![v; 4096])
}
fn stop_at(marker: &str) {
    println!("{marker}");
    std::io::stdout().flush().unwrap();
    loop {
        std::thread::park();
    }
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let engine = &args[1];
    let path = Path::new(&args[2]);
    // Run only on an isolated, capacity-limited test filesystem.
    if let Some(mode) = args.get(3) {
        if mode == "space-init" {
            assert!(!path.exists());
            let mut db = open(engine, path)?;
            db.apply(&[put(1, 1), put(3, 4)], true)?;
            return Ok(());
        }
        if mode == "space-write" {
            let mut db = open(engine, path)?;
            // Incompressible deterministic payload, >48 MiB test volume.
            let mut x = 0x123456789abcdefu64;
            let mut changes = vec![Change::Delete(GameId(1))];
            for i in 10..90 {
                let mut b = vec![0u8; 1024 * 1024];
                for word in b.chunks_exact_mut(8) {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    word.copy_from_slice(&x.to_le_bytes());
                }
                changes.push(Change::Put(GameId(i), b));
            }
            db.apply(&changes, true)?;
            return Ok(());
        }
        if mode == "space-check" {
            let db = open(engine, path)?;
            let mut ids = vec![];
            db.scan(&mut |id, _| {
                ids.push(id);
                Ok(())
            })?;
            assert_eq!(ids, vec![GameId(1), GameId(3)]);
            assert_eq!(db.get(GameId(1))?, Some(vec![1; 4096]));
            assert_eq!(db.get(GameId(3))?, Some(vec![4; 4096]));
            println!("{engine} ENOSPC recovery: pass");
            return Ok(());
        }
    }
    if let Some(mode) = args.get(3) {
        let mut db = open(engine, path)?;
        let changes = [put(1, 2), put(2, 3), Change::Delete(GameId(3))];
        db.apply_observed(&changes, true, &mut || {
            if mode == "before" {
                stop_at("PRECOMMIT")
            }
        })?;
        stop_at("ACK");
    }
    assert!(!path.exists(), "requires fresh disposable path");
    for mode in ["before", "after"] {
        {
            let mut db = open(engine, path)?;
            db.apply(&[put(1, 1), Change::Delete(GameId(2)), put(3, 4)], true)?;
        }
        let mut child = Command::new(std::env::current_exe()?)
            .args([engine, path.to_str().ok_or("path")?, mode])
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
        let db = open(engine, path)?;
        assert_eq!(
            db.get(GameId(1))?,
            Some(vec![if mode == "before" { 1 } else { 2 }; 4096])
        );
        assert_eq!(
            db.get(GameId(2))?,
            if mode == "before" {
                None
            } else {
                Some(vec![3; 4096])
            }
        );
        assert_eq!(
            db.get(GameId(3))?,
            if mode == "before" {
                Some(vec![4; 4096])
            } else {
                None
            }
        );
        println!("{engine} {mode}: pass");
    }
    Ok(())
}
