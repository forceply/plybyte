//! Reproducible, licensed representative subset; no native proprietary data.
use plybyte::{cbvault_bridge::stream_playable_records, Cancel, Error, GameId};
use std::{
    io::{BufWriter, Write},
    path::Path,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("native input and output JSONL required".into());
    }
    let mut out = BufWriter::new(std::fs::File::create(&args[1])?);
    let mut count = 0u64;
    let mut coverage = plybyte::cbvault_bridge::NativeCoverage::default();
    let report = stream_playable_records(
        Path::new(&args[0]),
        plybyte::records::Eligibility::Games,
        &Cancel::default(),
        |r| {
            coverage.accumulate(&r.coverage);
            let mut g = r.record.game;
            // Deterministic broad coverage from all 25k input records.
            if g.header.id.0 % 12 != 1 {
                return Ok(());
            }
            count += 1;
            g.header.id = GameId(count);
            serde_json::to_writer(&mut out, &g).map_err(|e| Error::Io(e.to_string()))?;
            out.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))?;
            Ok(())
        },
    )?;
    out.flush()?;
    assert_eq!(report.selected, 25000);
    println!(
        "{}",
        serde_json::json!({"input_games":report.selected,"catalogue":report,"representative_games":count,"coverage":coverage})
    );
    Ok(())
}
