//! Full shared PGN subset roundtrip through the actual sealed store.
use plybyte_core::*;
use plybyte_sealed_experiment::{create_pgn, Sealed};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::Path,
    time::Instant,
};
fn count(line: &Line) -> u64 {
    line.moves.len() as u64
        + line
            .moves
            .iter()
            .flat_map(|n| &n.alternatives)
            .map(count)
            .sum::<u64>()
}
fn digest(h: &mut Sha256, g: &Game) -> Result<()> {
    serde_json::to_writer(&mut *h, g).map_err(|e| Error::Io(e.to_string()))?;
    h.update(b"\n");
    Ok(())
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let input = Path::new(&a[1]);
    let dest = Path::new(&a[2]);
    let export = Path::new(&a[3]);
    let expected: u64 = a[4].parse()?;
    let c = Cancel::default();
    let mut source = Sha256::new();
    let mut plies = 0u64;
    let mut all = 0u64;
    let n = pgn::read_pgn(BufReader::new(File::open(input)?), &c, |g| {
        plies += u64::from(g.header.mainline_plies);
        all += count(&g.line);
        digest(&mut source, &g)
    })?;
    assert_eq!(n, expected);
    let t = Instant::now();
    create_pgn(
        dest,
        SnapshotId {
            source: [17; 16],
            generation: 1,
        },
        expected,
        BufReader::new(File::open(input)?),
        &c,
    )?;
    let seal_ns = t.elapsed().as_nanos();
    let r = Sealed::open(dest)?;
    assert_eq!(r.verify(&c)?.games, expected);
    let mut packed = Sha256::new();
    r.stream(&c, &mut |g| digest(&mut packed, &g))?;
    let mut out = BufWriter::new(File::create_new(export)?);
    r.export(ExchangeFormat::Pgn, &mut out, &c)?;
    out.flush()?;
    drop(out);
    let mut roundtrip = Sha256::new();
    let n = pgn::read_pgn(BufReader::new(File::open(export)?), &c, |g| {
        digest(&mut roundtrip, &g)
    })?;
    assert_eq!(n, expected);
    let [a, b, c] = [source, packed, roundtrip].map(|h| format!("{:x}", h.finalize()));
    assert_eq!(a, b);
    assert_eq!(a, c);
    println!(
        "{}",
        serde_json::json!({"games":expected,"mainline_plies":plies,"all_plies":all,"canonical_sha256":a,"seal_ns":seal_ns,"scope":"full PGN subset; parsed source, packed records and reimported export agree"})
    );
    Ok(())
}
