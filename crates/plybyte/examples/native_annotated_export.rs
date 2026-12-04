//! Reproducible, licensed representative subset; no native proprietary data.
use plybyte::{cbvault_bridge::stream_annotated_pgn_projection, Cancel, Error, GameId};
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
    let report =
        stream_annotated_pgn_projection(Path::new(&args[0]), &Cancel::default(), |_, mut g| {
            // Deterministic broad coverage from all 25k input records.
            if g.header.id.0 % 12 != 1 {
                return Ok(());
            }
            count += 1;
            g.header.id = GameId(count);
            serde_json::to_writer(&mut out, &g).map_err(|e| Error::Io(e.to_string()))?;
            out.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))?;
            Ok(())
        })?;
    out.flush()?;
    assert_eq!(report.games, 25000);
    println!(
        "{{\"input_games\":{},\"representative_games\":{count}}}",
        report.games
    );
    Ok(())
}
