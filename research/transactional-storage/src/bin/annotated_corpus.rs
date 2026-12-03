//! Verify an annotation-aware shared PGN projection through actual storage.
//! Input and database artifacts are scratch; only counts/digests are emitted.
use plybyte_core::*;
use plybyte_transactional_experiments::{self as s, Change, Result};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{io, path::Path, time::Instant};
fn counts(l: &Line) -> (u64, u64, u64) {
    let mut result = (l.moves.len() as u64, l.initial_comments.len() as u64, 0);
    for n in &l.moves {
        result.1 += (n.annotation.before.len() + n.annotation.after.len()) as u64;
        result.2 += n.annotation.nags.len() as u64;
        for a in &n.alternatives {
            let c = counts(a);
            result.0 += c.0;
            result.1 += c.1;
            result.2 += c.2;
        }
    }
    result
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let root = Path::new(&a[1]);
    std::fs::create_dir(root)?;
    let expected: [u64; 3] = [a[3].parse()?, a[4].parse()?, a[5].parse()?];
    let c = Cancel::default();
    let mut records = Vec::with_capacity(expected[0] as usize);
    let mut totals = [0u64; 5];
    let mut tree = Sha256::new();
    let count = pgn::read_pgn(io::stdin().lock(), &c, |g| {
        projection::validate_game(&g, &c)?;
        let b = s::encode(&g).map_err(|e| Error::Invalid(e.to_string()))?;
        assert_eq!(s::decode(&b).map_err(|e| Error::Corrupt(e.to_string()))?, g);
        let t = serde_json::to_vec(&(g.header.id, &g.start, &g.line))
            .map_err(|e| Error::Io(e.to_string()))?;
        tree.update((t.len() as u64).to_le_bytes());
        tree.update(t);
        let n = counts(&g.line);
        totals[0] += 1;
        totals[1] += g.header.mainline_plies as u64;
        totals[2] += n.0;
        totals[3] += n.1;
        totals[4] += n.2;
        records.push(Change::Put(g.header.id, b));
        Ok(())
    })?;
    assert_eq!(count, expected[0]);
    assert_eq!(totals[..3], expected);
    let tree_hash = format!("{:x}", tree.finalize());
    for engine in a[2].split(',') {
        let path = root.join(engine);
        let mut db = s::open(engine, &path)?;
        let t = Instant::now();
        for chunk in records.chunks(500) {
            db.import_fresh(chunk)?;
        }
        let import_ns = t.elapsed().as_nanos() as u64;
        drop(db);
        let db = s::open(engine, &path)?;
        let mut i = 0;
        let mut digest = Sha256::new();
        db.scan(&mut |id, b| {
            let Change::Put(k, expected) = records.get(i).ok_or("extra record")? else {
                unreachable!()
            };
            assert_eq!(id, *k);
            assert_eq!(b, expected);
            let g = s::decode(b)?;
            assert_eq!(g.header.id, id);
            digest.update(id.0.to_be_bytes());
            digest.update(b);
            i += 1;
            Ok(())
        })?;
        assert_eq!(i, records.len());
        drop(db);
        println!(
            "{}",
            json!({"engine":engine,"games":totals[0],"mainline_plies":totals[1],"all_plies":totals[2],"comments":totals[3],"nags":totals[4],"normalized_tree_sha256":tree_hash,"physical_record_digest":format!("{:x}",digest.finalize()),"import_ns":import_ns,"scope":"shared PGN annotated projection, full equality after reopen; not native proprietary metadata equivalence"})
        );
        if path.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
    }
    std::fs::remove_dir(root)?;
    Ok(())
}
