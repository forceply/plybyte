//! Identical logical digest reader for both compact-layout comparison arms.
use plybyte_core::*;
use plybyte_index_lab::Source;
use plybyte_transactional_experiments::unified_api::UnifiedLab;
use sha2::{Digest, Sha256};
use std::{path::Path, time::Instant};

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let arg = std::env::args().nth(1).ok_or("database path")?;
    let path = Path::new(&arg);
    let db = UnifiedLab::open_readonly(path, path.parent().unwrap(), 32usize * 1024 * 1024 * 1024)?;
    let (snapshot, high) = db.read(|p, _| Ok((p.id(), p.high_water()?)))?;
    let timer = Instant::now();
    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut next = 1u64;
    // Use bounded native read leases, not a multi-minute pinned transaction.
    while next <= high {
        let end = high.min(next.saturating_add(255));
        db.read(|p, c| {
            if p.id() != snapshot {
                return Err(Error::Conflict);
            }
            for id in next..=end {
                c.check()?;
                match p.game(GameId(id), c) {
                    Ok(g) => {
                        if g.header.id != GameId(id) {
                            return Err(Error::Corrupt("record identity".into()));
                        }
                        let bytes =
                            serde_json::to_vec(&g).map_err(|e| Error::Corrupt(e.to_string()))?;
                        hash.update(bytes);
                        hash.update(b"\n");
                        count += 1;
                    }
                    Err(Error::NotFound) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        })?;
        next = end.checked_add(1).ok_or("ID exhaustion")?;
    }
    db.close();
    println!(
        "{}",
        serde_json::json!({"snapshot":snapshot,"games":count,"logical_sha256":format!("{:x}",hash.finalize()),"read_ns":timer.elapsed().as_nanos() as u64})
    );
    Ok(())
}
