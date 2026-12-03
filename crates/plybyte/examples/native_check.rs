use plybyte::{cbvault_bridge::stream_mainlines, Cancel, Error};
use std::io::{self, BufWriter, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("native database path required")?;
    let mut out = BufWriter::new(io::stdout().lock());
    let report = stream_mainlines(std::path::Path::new(&path), true, &Cancel::default(), |r| {
        if r.keys.len() != r.moves.len() + 1 {
            return Err(Error::Corrupt("key count mismatch".into()));
        }
        let record = serde_json::json!({"fen":r.setup_fen,"moves":r.moves,"keys":r.keys,"white":r.white,"black":r.black,"event":r.event,"site":r.site});
        serde_json::to_writer(&mut out, &record).map_err(|e| Error::Io(e.to_string()))?;
        out.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))
    })?;
    out.flush()?;
    eprintln!("{report:?}");
    Ok(())
}
