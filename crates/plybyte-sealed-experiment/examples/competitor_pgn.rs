//! Common standard-mainline PGN exchange benchmark. Competitor code runs as
//! an external process; GigaChess remains the only chess implementation here.
use plybyte_core::*;
use plybyte_sealed_experiment::{create_pgn, ReadStrategy, Sealed};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::Path,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn digest(path: &Path) -> R<serde_json::Value> {
    let mut h = Sha256::new();
    let mut plies = 0u64;
    let n = pgn::read_pgn(BufReader::new(File::open(path)?), &Cancel::default(), |g| {
        // Independent ordered move/result comparison: explicitly exclude
        // metadata collation, annotations, proprietary tags and entity IDs.
        let b = g
            .start
            .board()?
            .to_board96()
            .map_err(|e| Error::Corrupt(e.to_string()))?;
        let moves = g.line.moves.iter().map(|n| n.word).collect::<Vec<_>>();
        plies += moves.len() as u64;
        serde_json::to_writer(&mut h, &(b.to_vec(), g.header.result, moves))
            .map_err(|e| Error::Io(e.to_string()))?;
        h.update(b"\n");
        Ok(())
    })?;
    Ok(
        serde_json::json!({"games":n,"plies":plies,"ordered_mainline_result_sha256":format!("{:x}",h.finalize())}),
    )
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let c = Cancel::default();
    match a[1].as_str() {
        "prepare" => {
            let r = Sealed::open_with(Path::new(&a[2]), ReadStrategy::Buffered)?;
            let mut out = BufWriter::new(File::create_new(&a[3])?);
            let mut n = 0u64;
            r.stream(&c, &mut |mut g| {
                if !matches!(g.start, Start::Standard)
                    || g.line.moves.len() < 2
                    || g.line.moves.iter().any(|n| n.word == u16::MAX)
                    || !matches!(
                        g.header.result,
                        GameResult::WhiteWin | GameResult::BlackWin | GameResult::Draw
                    )
                {
                    return Ok(());
                }
                g.header.id = GameId(n + 1);
                // Keep common metadata when representable. Export failures
                // are errors, never silently drop a selected game.
                pgn::write_pgn(&g, &mut out, &c)?;
                n += 1;
                Ok(())
            })?;
            out.flush()?;
            drop(out);
            let d = digest(Path::new(&a[3]))?;
            assert_eq!(d["games"], n);
            println!(
                "{}",
                serde_json::json!({"source_games":r.count(),"selected":d,"selection":"standard starting position, finished result, >=2 plies, no null moves"})
            );
        }
        "digest" => println!("{}", digest(Path::new(&a[2]))?),
        "import" => {
            let count = a[4].parse()?;
            create_pgn(
                Path::new(&a[3]),
                SnapshotId {
                    source: [29; 16],
                    generation: 1,
                },
                count,
                BufReader::new(File::open(&a[2])?),
                &c,
            )?;
        }
        "export" => {
            let r = Sealed::open_with(Path::new(&a[2]), ReadStrategy::Buffered)?;
            let mut out = BufWriter::new(File::create_new(&a[3])?);
            r.export(ExchangeFormat::Pgn, &mut out, &c)?;
            out.flush()?;
        }
        _ => return Err("unknown mode".into()),
    }
    Ok(())
}
