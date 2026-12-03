use plybyte::{cbvault_bridge::stream_projected_games, Cancel, Error};
use std::io::{BufWriter, Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = args.next().ok_or("native path required")?;
    let output = args.next().ok_or("output JSONL required")?;
    let map = args.next().ok_or("ID map path required")?;
    let mut out = BufWriter::new(std::fs::File::create(output)?);
    let mut map = BufWriter::new(std::fs::File::create(map)?);
    let r = stream_projected_games(
        std::path::Path::new(&input),
        &Cancel::default(),
        |source, g| {
            serde_json::to_writer(&mut out, &g).map_err(|e| Error::Io(e.to_string()))?;
            out.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))?;
            writeln!(map, "{},{}", g.header.id.0, source.0)
                .map_err(|e| Error::Io(e.to_string()))?;
            Ok(())
        },
    )?;
    out.flush()?;
    map.flush()?;
    println!(
        "{{\"games\":{},\"mainline_plies\":{},\"skipped_non_games\":{}}}",
        r.games, r.plies, r.skipped_non_games
    );
    Ok(())
}
