use plybyte_core::{
    pgn::{read_pgn, write_pgn},
    Cancel, Error,
};
use std::io::BufReader;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut games = 0u64;
    let mut plies = 0u64;
    let mut all = 0u64;
    fn count(l: &plybyte_core::Line) -> u64 {
        l.moves.len() as u64
            + l.moves
                .iter()
                .flat_map(|n| &n.alternatives)
                .map(count)
                .sum::<u64>()
    }
    let path = std::env::args_os().nth(1).ok_or("PGN path")?;
    let expected: u64 = std::env::args().nth(2).ok_or("expected games")?.parse()?;
    let c = Cancel::default();
    read_pgn(BufReader::new(std::fs::File::open(path)?), &c, |g| {
        games += 1;
        plies += u64::from(g.header.mainline_plies);
        all += count(&g.line);
        let mut bytes = vec![];
        write_pgn(&g, &mut bytes, &c)?;
        let mut matches = 0;
        read_pgn(bytes.as_slice(), &c, |mut copy| {
            copy.header.id = g.header.id;
            if copy != g {
                return Err(Error::Corrupt(format!(
                    "PGN round-trip mismatch game {}",
                    g.header.id.0
                )));
            }
            matches += 1;
            Ok(())
        })?;
        if matches != 1 {
            return Err(Error::Corrupt("PGN round-trip record count".into()));
        }
        Ok(())
    })?;
    assert_eq!(games, expected);
    println!("{{\"games\":{games},\"mainline_plies\":{plies},\"all_plies\":{all}}}");
    Ok(())
}
