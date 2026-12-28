//! Shared same-work PGN qualification harness; use unchanged against both the
//! previous immutable PlyByte revision and the candidate. No PGN logic here.
use plybyte_core::{
    pgn::{read_pgn, write_pgn},
    Cancel, Error, Line,
};
use sha2::{Digest, Sha256};
use std::io::{self, BufReader, Write};
use std::time::Instant;

#[derive(Default)]
struct ByteSink {
    bytes: u64,
}
impl Write for ByteSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes = self
            .bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| io::Error::other("output byte count overflow"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[derive(Default)]
struct DigestSink(Sha256);
impl Write for DigestSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn all_plies(l: &Line) -> u64 {
    l.moves.len() as u64
        + l.moves
            .iter()
            .flat_map(|node| &node.alternatives)
            .map(all_plies)
            .sum::<u64>()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("PGN path")?;
    let expected: u64 = std::env::args()
        .nth(2)
        .ok_or("expected game count")?
        .parse()?;
    let mode = std::env::args().nth(3).ok_or("read|write|parity")?;
    if !matches!(mode.as_str(), "read" | "write" | "parity") {
        return Err("invalid mode".into());
    }
    let cancel = Cancel::default();
    let mut games = 0u64;
    let mut plies = 0u64;
    let mut total_plies = 0u64;
    let mut write_ns = 0u128;
    let mut sink = ByteSink::default();
    let mut digest = DigestSink::default();
    let begin = Instant::now();
    let returned = read_pgn(
        BufReader::new(std::fs::File::open(path)?),
        &cancel,
        |game| {
            games += 1;
            plies += u64::from(game.header.mainline_plies);
            total_plies += all_plies(&game.line);
            std::hint::black_box(&game);
            if mode == "write" {
                let t = Instant::now();
                write_pgn(&game, &mut sink, &cancel)?;
                write_ns += t.elapsed().as_nanos();
            } else if mode == "parity" {
                // Deterministic full semantic digest, all tags/annotations/lines,
                // independent of canonical PGN spelling/line wrapping.
                serde_json::to_writer(&mut digest, &game)
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                digest
                    .write_all(b"\n")
                    .map_err(|e| Error::Io(e.to_string()))?;
                let mut bytes = Vec::new();
                write_pgn(&game, &mut bytes, &cancel)?;
                let n = read_pgn(bytes.as_slice(), &cancel, |mut copy| {
                    copy.header.id = game.header.id;
                    if copy != game {
                        return Err(Error::Corrupt(format!(
                            "PGN roundtrip mismatch at {}",
                            game.header.id.0
                        )));
                    }
                    Ok(())
                })?;
                if n != 1 {
                    return Err(Error::Corrupt("wrong PGN roundtrip game count".into()));
                }
                sink.bytes += bytes.len() as u64;
            }
            Ok(())
        },
    )?;
    if returned != expected || games != expected {
        return Err(format!(
            "wrong count returned={returned} observed={games} expected={expected}"
        )
        .into());
    }
    let elapsed = begin.elapsed().as_nanos();
    let hash = if mode == "parity" {
        format!("{:x}", digest.0.finalize())
    } else {
        String::new()
    };
    println!(
        "{}",
        serde_json::json!({"mode":mode,"games":games,"mainline_plies":plies,"all_plies":total_plies,"semantic_sha256":hash,"emitted_bytes":sink.bytes,"wall_ns":elapsed,"write_ns":write_ns})
    );
    Ok(())
}
