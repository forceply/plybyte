//! Explicitly lossy benchmark-only projection from canonical record JSONL.
//! Shipping PGN export retains its strict lossless guards.
use chessdb::record::{records::PlayableRecord, Cancel, Fact, Score, Start};
use serde_json::json;
use std::{
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};
fn main() {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 3);
    let input = BufReader::new(File::open(&a[1]).unwrap());
    let mut output = BufWriter::new(File::create(&a[2]).unwrap());
    let c = Cancel::default();
    let (
        mut seen,
        mut included,
        mut nonstandard,
        mut null_moves,
        mut missing_scores,
        mut missing_ratings,
    ) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    for line in input.lines() {
        let r: PlayableRecord = serde_json::from_str(&line.unwrap()).unwrap();
        seen += 1;
        let mut g = r.game;
        if g.start != Start::Standard {
            nonstandard += 1;
            continue;
        }
        if g.line
            .moves
            .iter()
            .any(|n| gigachess::Move::from_word(n.word) == gigachess::Move::NULL)
        {
            null_moves += 1;
            continue;
        }
        for e in [
            &mut g.header.white,
            &mut g.header.black,
            &mut g.header.event,
            &mut g.header.site,
        ] {
            e.id = None;
            if let Some(name) = &mut e.name {
                *name = name.replace(['\r', '\n'], " ");
            }
        }
        // Only the mainline is compared. Typed facts, IDs, auxiliary tags,
        // annotations and variations are not represented in this projection.
        g.header.tags.clear();
        g.header.eco = None;
        g.header.round = None;
        if !matches!(
            g.header.result,
            Fact::Value(Score::WhiteWin | Score::BlackWin | Score::Draw) | Fact::Missing
        ) {
            g.header.result = Fact::Missing;
            missing_scores += 1;
        }
        for rating in [&mut g.header.white_elo, &mut g.header.black_elo] {
            if !matches!(rating, Fact::Value(n) if *n > 0) && *rating != Fact::Missing {
                *rating = Fact::Missing;
                missing_ratings += 1;
            }
        }
        g.line.initial_comments.clear();
        for n in &mut g.line.moves {
            n.annotation = chessdb::record::Annotation {
                before: vec![],
                after: vec![],
                nags: vec![],
            };
            n.alternatives.clear();
        }
        plybyte::pgn::write_pgn(&g, &mut output, &c)
            .unwrap_or_else(|e| panic!("source game {}: {e:?}", seen));
        included += 1;
    }
    output.flush().unwrap();
    assert!(included > 0 && seen == included + nonstandard + null_moves);
    println!(
        "{}",
        json!({
            "source_records":seen, "included":included, "excluded_nonstandard":nonstandard,
            "excluded_null_moves":null_moves, "normalized_scores":missing_scores,
            "normalized_ratings":missing_ratings,
            "projection":"canonical JSONL to mainline-only PGN; no typed facts, annotations, variations, entity IDs or extra tags"
        })
    );
}
