//! P0's shared canonical native-mainline-v1 projection. Source mapping is
//! distinct from game identity and is hashed without materializing JSONL.
use plybyte::cbvault_bridge::stream_projected_games;
use plybyte_core::*;
use plybyte_sealed_experiment::{create_from_producer, Sealed};
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path, time::Instant};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let path = Path::new(&args[1]);
    let dest = Path::new(&args[2]);
    let count: u64 = args[3].parse().expect("game count");
    let plies: u64 = args[4].parse().expect("ply count");
    let sha = &args[5];
    assert_eq!(sha.len(), 64);
    if path.extension().and_then(|s| s.to_str()) != Some("2cbh") {
        return Err(Error::Invalid(
            "canonical performance source must be 2CBH".into(),
        ));
    }
    let mut source = [0u8; 16];
    let identity = Sha256::digest(format!("native-mainline-v1/2cbh:{sha}").as_bytes());
    source.copy_from_slice(&identity[..16]);
    let cancel = Cancel::default();
    let mut records = Sha256::new();
    let mut mapping = Sha256::new();
    let t = Instant::now();
    create_from_producer(
        dest,
        SnapshotId {
            source,
            generation: 1,
        },
        count,
        &cancel,
        |emit| {
            let report = stream_projected_games(path, &cancel, |source_id, g| {
                // Same serializer and newline as P0 canonical_prepare, not the
                // physical-layout screen's independent digest.
                serde_json::to_writer(&mut records, &g).map_err(|e| Error::Io(e.to_string()))?;
                records.update(b"\n");
                writeln!(mapping, "{},{}", g.header.id.0, source_id.0)
                    .map_err(|e| Error::Io(e.to_string()))?;
                emit(g)
            })?;
            if report.games != count || report.plies != plies {
                return Err(Error::Corrupt(format!("corpus counts: {report:?}")));
            }
            if count == 25000 {
                let canonical = format!("{:x}", records.clone().finalize());
                let map = format!("{:x}", mapping.clone().finalize());
                if canonical != "21acf1bf500d87e3bc5d04fa149961c4a6519763dc3540d57f0efa90d0f4a001"
                    || map != "be1a1342e94193745391dd6d59d157aa2582d4b90047edcc073911d259d70d06"
                {
                    return Err(Error::Corrupt("P0 canonical smoke identity differs".into()));
                }
            }
            Ok(())
        },
    )?;
    let seal_ns = t.elapsed().as_nanos();
    let sealed = Sealed::open(dest)?;
    let t = Instant::now();
    assert_eq!(sealed.verify(&cancel)?.games, count);
    let verify_ns = t.elapsed().as_nanos();
    let canonical_sha256 = format!("{:x}", records.finalize());
    let mapping_sha256 = format!("{:x}", mapping.finalize());
    println!(
        "{}",
        serde_json::json!({"fixture":"native-mainline-v1","source_format":"2cbh","games":count,"plies":plies,"archive_sha256":sha,"canonical_sha256":canonical_sha256,"mapping_sha256":mapping_sha256,"seal_ns_including_digest":seal_ns,"verify_ns":verify_ns})
    );
    Ok(())
}
