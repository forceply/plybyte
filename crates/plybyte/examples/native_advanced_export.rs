//! Full annotated projection with explicit source mapping for advanced search.
use plybyte::{cbvault_bridge::stream_playable_records, Cancel, Error};
use std::{
    io::{BufWriter, Write},
    path::Path,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args_os().collect();
    if a.len() != 4 {
        return Err("native database, JSONL, source map required".into());
    }
    let mut out = BufWriter::new(std::fs::File::create(&a[2])?);
    let mut map = BufWriter::new(std::fs::File::create(&a[3])?);
    let mut count = 0u64;
    let mut plies = 0u64;
    let mut coverage = plybyte::cbvault_bridge::NativeCoverage::default();
    let r = stream_playable_records(
        Path::new(&a[1]),
        plybyte::records::Eligibility::Games,
        &Cancel::default(),
        |r| {
            let native = r
                .record
                .attributes
                .provenance
                .as_ref()
                .and_then(|p| p.source_record())
                .unwrap();
            coverage.accumulate(&r.coverage);
            let g = r.record.game;
            plies += g.line.moves.len() as u64;
            count += 1;
            if g.header.id.0 != count || native.0 != count {
                return Err(Error::Invalid("non-dense or non-game source mapping; benchmark requires explicit record-aware import".into()));
            }
            serde_json::to_writer(&mut out, &g).map_err(|e| Error::Io(e.to_string()))?;
            out.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))?;
            writeln!(map, "{},{}", g.header.id.0, native.0)
                .map_err(|e| Error::Io(e.to_string()))?;
            Ok(())
        },
    )?;
    out.flush()?;
    map.flush()?;
    assert_eq!(r.selected, count);
    println!(
        "{}",
        serde_json::json!({"games":r.selected,"catalogue":r,"mainline_plies":plies,"coverage":coverage})
    );
    Ok(())
}
