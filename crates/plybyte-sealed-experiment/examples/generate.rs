//! Original deterministic fixture for screening storage APIs, not competitive corpus.
use gigachess::Board;
use plybyte_conformance::sample_game;
use plybyte_core::*;
use plybyte_sealed_experiment::{create, Sealed};
use std::{path::Path, time::Instant};

fn game(id: u64) -> Game {
    let mut g = sample_game();
    g.header.id = GameId(id);
    g.header.white.name = Some(if id.is_multiple_of(23) {
        "Åsa".into()
    } else {
        format!("Player {}", id % 977)
    });
    g.header.black.name = (!id.is_multiple_of(13)).then(|| format!("Player {}", (id * 19) % 977));
    g.header.event.name = Some(format!("Event {}", id % 121));
    g.header.site.name = Some(
        if id.is_multiple_of(2) {
            "東京"
        } else {
            "Zürich"
        }
        .into(),
    );
    g.header.white_elo = (!id.is_multiple_of(11)).then_some(1200 + (id % 1400) as u16);
    g.header.black_elo = (!id.is_multiple_of(7)).then_some(1300 + ((id * 11) % 1300) as u16);
    g.header.date.year = (!id.is_multiple_of(19)).then_some(1950 + (id % 77) as u16).unwrap_or(0);
    g.header.eco = Some(format!(
        "{}{:02}",
        char::from(b'A' + (id % 5) as u8),
        id % 100
    ));
    g.header.result = [
        Fact::Value(Score::WhiteWin),
        Fact::Value(Score::BlackWin),
        Fact::Value(Score::Draw),
        Fact::Missing,
        Fact::Value(Score::Unfinished),
    ][(id % 5) as usize];
    if !id.is_multiple_of(17) {
        let mut board = Board::startpos();
        let mut seed = id;
        let mut moves = Vec::new();
        for _ in 0..(24 + id % 80) {
            let legal = board.legal_moves();
            if legal.is_empty() {
                break;
            }
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let m = legal[((seed >> 32) as usize) % legal.len()];
            board.play(m).unwrap();
            moves.push(Node {
                word: m.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            });
        }
        g.line = Line {
            initial_comments: vec![],
            moves,
        };
        g.header.mainline_plies = g.line.moves.len() as u32;
    }
    g
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let n: u64 = a[2].parse().expect("count");
    let path = Path::new(&a[1]);
    let c = Cancel::default();
    let t = Instant::now();
    create(
        path,
        Snapshot {
            source: [3; 16],
            generation: 1,
        },
        n,
        (1..=n).map(|id| Ok(game(id))),
        &c,
    )?;
    let elapsed = t.elapsed().as_nanos();
    let db = Sealed::open(path)?;
    assert_eq!(db.count(), n);
    println!("{{\"games\":{n},\"generate_and_seal_ns\":{elapsed}}}");
    Ok(())
}
