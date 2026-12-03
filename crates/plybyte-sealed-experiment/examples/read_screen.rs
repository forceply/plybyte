//! Paired release read-path comparison over the identical immutable files.
use plybyte_core::*;
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, hint::black_box, path::Path, time::Instant};

fn elapsed<T>(
    samples: &mut BTreeMap<String, Vec<u64>>,
    key: &str,
    f: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let t = Instant::now();
    let out = f()?;
    samples
        .entry(key.into())
        .or_default()
        .push(t.elapsed().as_nanos() as u64);
    Ok(out)
}
fn hash<T: serde::Serialize>(h: &mut Sha256, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|e| Error::Io(e.to_string()))?;
    h.update((bytes.len() as u64).to_le_bytes());
    h.update(bytes);
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let db = Sealed::open(root)?;
    let mut seed = 0x504c59u64;
    let mut ids = Vec::new();
    for _ in 0..128 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ids.push(db.game_id_at(seed % db.count())?);
    }
    let mut stats = std::array::from_fn::<_, 3, _>(|_| BTreeMap::new());
    let mut fingerprints = [Sha256::new(), Sha256::new(), Sha256::new()];
    let modes = [
        ReadStrategy::LegacySeek,
        ReadStrategy::Positioned,
        ReadStrategy::Buffered,
    ];
    let cancel = Cancel::default();
    let filters = [
        Filter::All,
        Filter::And(vec![
            Filter::Year {
                min: 1980,
                max: 2026,
            },
            Filter::EloBoth {
                min: 1800,
                max: 3000,
            },
        ]),
    ];
    let page = PageRequest {
        limit: 50,
        after: None,
        exact_total: true,
    };
    // Initial warm-up excluded from samples, same source, no cache eviction.
    for mode in modes {
        let r = Sealed::open_with(root, mode)?;
        for &id in &ids {
            black_box(r.game(id, &cancel)?);
        }
    }
    for rep in 0..5 {
        for i in if rep % 2 == 0 { [0, 1, 2] } else { [2, 1, 0] } {
            let samples = &mut stats[i];
            let h = &mut fingerprints[i];
            let r = elapsed(samples, "open-warm", || Sealed::open_with(root, modes[i]))?;
            for &id in &ids {
                hash(h, &elapsed(samples, "header-random", || r.header(id))?)?;
                hash(h, &elapsed(samples, "move-random", || r.move_bytes(id))?)?;
                hash(h, &elapsed(samples, "game-random", || r.game(id, &cancel))?)?;
            }
            let batch = elapsed(samples, "batch-100", || {
                ids[..100]
                    .iter()
                    .map(|&id| r.game(id, &cancel))
                    .collect::<Result<Vec<_>>>()
            })?;
            hash(h, &batch)?;
            for (name, f) in ["metadata-all", "metadata-combined"]
                .into_iter()
                .zip(&filters)
            {
                let q = Query {
                    filter: f.clone(),
                    position: None,
                    sort: Sort::YearDescending,
                };
                let p = elapsed(samples, name, || r.query(&q, &page, &cancel))?;
                // Cursor encodings are identical in this read-path experiment.
                hash(h, &p)?;
            }
            let mut count = 0u64;
            let mut plies = 0u64;
            elapsed(samples, "stream-full", || {
                r.stream(&cancel, &mut |g| {
                    count += 1;
                    plies += g.line.moves.len() as u64;
                    black_box(g);
                    Ok(())
                })
            })?;
            hash(h, &(count, plies))?;
        }
    }
    let digest: Vec<_> = fingerprints
        .into_iter()
        .map(|h| format!("{:x}", h.finalize()))
        .collect();
    assert_eq!(digest[0], digest[1]);
    assert_eq!(digest[0], digest[2]);
    println!(
        "{}",
        serde_json::json!({"games":db.count(),"scope":"same packed format, native Rust, warm process and filesystem cache; not SQLite comparison","result_digest":digest[0],"legacy":stats[0],"positioned":stats[1],"buffered":stats[2]})
    );
    Ok(())
}
