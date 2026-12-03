use plybyte_core::GameId;
use plybyte_transactional_experiments::{maintenance, open, Change, Result};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let engine = &a[1];
    let root = Path::new(&a[2]);
    let src = root.join("src");
    let dst = root.join("sealed");
    if a.get(3).is_some() {
        let db = open(engine, &src)?;
        let expected = maintenance::fingerprint(db.as_ref())?;
        drop(db);
        maintenance::seal_closed(engine, &src, &dst, &expected, &mut || {
            println!("PREPUBLISH");
            std::io::stdout().flush().unwrap();
            loop {
                std::thread::park();
            }
        })?;
        unreachable!();
    }
    std::fs::create_dir(root)?;
    let mut db = open(engine, &src)?;
    db.apply(&[Change::Put(GameId(1), vec![42; 4096])], true)?;
    let expected = maintenance::fingerprint(db.as_ref())?;
    drop(db);
    let mut child = Command::new(std::env::current_exe()?)
        .args([engine, root.to_str().ok_or("path")?, "child"])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
    assert_eq!(line.trim(), "PREPUBLISH");
    child.kill()?;
    child.wait()?;
    assert!(!dst.exists());
    let db = open(engine, &src)?;
    assert_eq!(maintenance::fingerprint(db.as_ref())?, expected);
    drop(db);
    // Remove only this test's known orphan stage before retrying.
    std::fs::remove_dir_all(root.join("sealed.staging"))?;
    maintenance::seal_closed(engine, &src, &dst, &expected, &mut || {})?;
    println!("{engine} interrupted offline publication and retry: pass");
    Ok(())
}
