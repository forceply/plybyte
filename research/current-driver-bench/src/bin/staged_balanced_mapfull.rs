use plybyte::*;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, Write},
    path::Path,
};
struct Hash(Sha256);
impl Write for Hash {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn hash(db: &NativeDatabase, c: &Cancel) -> Result<String> {
    let mut h = Hash(Sha256::new());
    db.read(c, |s| s.export_records(&mut h))?;
    Ok(format!("{:x}", h.0.finalize()))
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let p = Path::new(&a[1]);
    let src = Path::new(&a[2]);
    let c = Cancel::default();
    let opt = NativeOptions {
        map_bytes: 12 * 1024 * 1024,
        ..Default::default()
    };
    let db = NativeDatabase::create(p, ProfileOptions::COMPACT, opt)?;
    let r = db
        .import_pgn(BufReader::new(File::open(src).unwrap()), 256, &c)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    assert_eq!(r.committed, 25000);
    let sha = hash(&db, &c)?;
    let stale = Snapshot {
        source: r.snapshot.source,
        generation: r.snapshot.generation - 1,
    };
    assert!(matches!(
        db.set_profile(stale, ProfileOptions::BALANCED, &c),
        Err(Error::Conflict)
    ));
    let err = db
        .set_profile(r.snapshot, ProfileOptions::BALANCED, &c)
        .expect_err("12MiB must not fit exact Balanced index");
    assert!(
        format!("{err:?}").to_lowercase().contains("map"),
        "unexpected failure {err:?}"
    );
    assert_eq!(db.snapshot_id()?, r.snapshot);
    assert_eq!(db.profile()?, ProfileOptions::COMPACT);
    assert_eq!(db.read(&c, |s| s.verify())?, 25000);
    assert_eq!(hash(&db, &c)?, sha);
    db.close();
    let db = NativeDatabase::open(p, opt)?;
    assert_eq!(db.snapshot_id()?, r.snapshot);
    assert_eq!(db.profile()?, ProfileOptions::COMPACT);
    assert_eq!(hash(&db, &c)?, sha);
    db.close();
    println!("mapfull={err:?} committed=25000 generation={} compact_reopen_sha256={sha} stale_conflict=true",r.snapshot.generation);
    Ok(())
}
