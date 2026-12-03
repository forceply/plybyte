//! Same sealed annotated records, v2 JSON vs opt-in v3 per-record Zstd.
//! Identical complete logical digests. Source is a verified v2 generation.
use plybyte_core::*;
use plybyte_sealed_experiment::{create_compressed, ReadStrategy, Sealed};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Instant};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn size(p: &Path) -> R<u64> {
    if p.is_file() {
        return Ok(p.metadata()?.len());
    }
    let mut n = 0;
    for f in std::fs::read_dir(p)? {
        n += size(&f?.path())?;
    }
    Ok(n)
}
fn digest(r: &Sealed, c: &Cancel) -> Result<String> {
    let mut h = Sha256::new();
    r.stream(c, &mut |g| {
        serde_json::to_writer(&mut h, &g).map_err(|e| Error::Io(e.to_string()))?;
        h.update(b"\n");
        Ok(())
    })?;
    Ok(format!("{:x}", h.finalize()))
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let source = Path::new(&a[1]);
    let dest = Path::new(&a[2]);
    let c = Cancel::default();
    let old = Sealed::open_with(source, ReadStrategy::Buffered)?;
    let d = digest(&old, &c)?;
    let t = Instant::now();
    create_compressed(dest, old.id(), old.high_water(), &c, |emit| {
        old.stream(&c, emit)
    })?;
    let seal_ns = t.elapsed().as_nanos();
    let new = Sealed::open_with(dest, ReadStrategy::Buffered)?;
    let t = Instant::now();
    assert_eq!(new.verify(&c)?.games, old.count());
    let verify_ns = t.elapsed().as_nanos();
    assert_eq!(digest(&new, &c)?, d);
    let mut ids = Vec::new();
    let mut seed = 20261203u64;
    for _ in 0..128 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ids.push(old.game_id_at(seed % old.count())?);
    }
    for &id in &ids {
        assert_eq!(old.game(id, &c)?, new.game(id, &c)?);
    }
    let mut runs = Vec::new();
    for rep in 0..5 {
        for i in if rep % 2 == 0 { [0, 1] } else { [1, 0] } {
            let r = if i == 0 { &old } else { &new };
            let mut samples = Vec::new();
            let mut h = Sha256::new();
            for &id in &ids {
                let t = Instant::now();
                let g = r.game(id, &c)?;
                samples.push(t.elapsed().as_nanos() as u64);
                serde_json::to_writer(&mut h, &g)?;
                h.update(b"\n");
            }
            let t = Instant::now();
            r.stream(&c, &mut |g| {
                std::hint::black_box(g);
                Ok(())
            })?;
            let stream_ns = t.elapsed().as_nanos();
            runs.push(serde_json::json!({"pair":rep,"mode":if i==0{"json"}else{"zstd"},"random_game_ns":samples,"stream_ns":stream_ns,"timed_result_sha256":format!("{:x}",h.finalize())}));
        }
    }
    assert!(runs
        .iter()
        .all(|x| x["timed_result_sha256"] == runs[0]["timed_result_sha256"]));
    println!(
        "{}",
        serde_json::json!({"games":old.count(),"canonical_sha256":d,"json_bytes":size(source)?,"zstd_bytes":size(dest)?,"reseal_ns":seal_ns,"verify_ns":verify_ns,"runs":runs,"scope":"same verified v2 annotated projection; opt-in v3 Zstd level 3; five alternating warm read pairs; source build not timed"})
    );
    Ok(())
}
