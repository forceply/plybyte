//! Isolated candidate screening comparison. No on-disk format changes.
use gigachess::Board;
use plybyte_core::*;
use plybyte_index::advanced::*;
use std::{hint::black_box, time::Instant};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let n: usize = args[1].parse().unwrap();
    let mut rng: u64 = args[2].parse().unwrap();
    let c = Cancel::default();
    let mut games = plybyte_conformance::fixtures::semantic_games()?;
    while games.len() < n {
        let mut g = plybyte_conformance::sample_game();
        g.header.id = GameId(games.len() as u64 + 1);
        g.start = Start::Standard;
        g.line.moves.clear();
        let mut board = Board::startpos();
        let limit = if games.len() % 2 == 0 { 12 } else { 60 };
        for _ in 0..limit {
            let legal = board.legal_moves();
            if legal.is_empty() {
                break;
            }
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let m = legal[(rng as usize) % legal.len()];
            g.line.moves.push(Node {
                word: m.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            });
            board.play(m).unwrap();
        }
        g.header.mainline_plies = g.line.moves.len() as u32;
        games.push(g);
    }
    let start = Instant::now();
    let full: Vec<_> = games
        .iter()
        .map(|g| FragmentSummary::build(g, &c))
        .collect::<Result<_>>()?;
    let build_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let sparse: Vec<_> = full.iter().map(FragmentSummary::encode_sparse).collect();
    let sparse_encode_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let specialized: Vec<_> = full
        .iter()
        .map(ExperimentalStructural56::from_full)
        .collect();
    let specialized_encode_ns = start.elapsed().as_nanos();
    assert_eq!(std::mem::size_of::<ExperimentalStructural56>(), 56);
    let mut report = vec![];
    for (required, either, excluded) in [
        ("Pe4 pe5 Nf3", "", ""),
        ("Bc4", "", ""),
        ("Na8", "", ""),
        ("Qa8", "", ""),
        ("Xe4", "", ""),
        ("Pe2", "", ""),
        ("", "Pe4 Pd4", ""),
        ("Nf3", "", "Pe2"),
        ("Ke1", "", ""),
    ] {
        for (scope, horizontal, vertical, length) in [
            (Scope::Mainline, false, false, 1),
            (Scope::AllVariations, true, true, 2),
        ] {
            let q = CompiledFragment::new(FragmentQuery {
                look_for: parse_fragment(required)?,
                either: parse_fragment(either)?,
                exclude: parse_fragment(excluded)?,
                scope,
                horizontal,
                vertical,
                length,
                first: 1,
                last: 40,
                ..Default::default()
            })?;
            let truth: Vec<_> = games
                .iter()
                .map(|g| q.matches(g, &c, &mut Work::default()))
                .collect::<Result<_>>()?;
            let a: Vec<_> = sparse
                .iter()
                .map(|b| FragmentSummary::may_match_sparse_verified(b, &q))
                .collect::<Result<_>>()?;
            let b: Vec<_> = specialized.iter().map(|s| s.may_match(&q)).collect();
            for ((&t, &a), &b) in truth.iter().zip(&a).zip(&b) {
                assert!(!t || (a && b), "false negative: {required}");
                assert!(
                    !a || b,
                    "specialized screen must be conservative relative to full"
                );
            }
            let mut samples = vec![];
            for i in 0..12 {
                for arm in if i % 2 == 0 {
                    ["sparse", "structural56"]
                } else {
                    ["structural56", "sparse"]
                } {
                    let start = Instant::now();
                    let count = if arm == "sparse" {
                        sparse
                            .iter()
                            .filter(|s| {
                                FragmentSummary::may_match_sparse_verified(
                                    black_box(s),
                                    black_box(&q),
                                )
                                .unwrap()
                            })
                            .count()
                    } else {
                        specialized
                            .iter()
                            .filter(|s| black_box(s).may_match(black_box(&q)))
                            .count()
                    };
                    samples.push(serde_json::json!({"arm":arm,"scan_ns":start.elapsed().as_nanos(),"candidates":black_box(count)}));
                }
            }
            // Include replay of the surviving records: a faster screen with
            // more false positives must not be mistaken for a faster query.
            let mut replay = vec![];
            for i in 0..4 {
                for (arm, mask) in if i % 2 == 0 {
                    [("sparse", &a), ("structural56", &b)]
                } else {
                    [("structural56", &b), ("sparse", &a)]
                } {
                    let start = Instant::now();
                    let mut count = 0;
                    for (g, &keep) in games.iter().zip(mask) {
                        if keep && q.matches(g, &c, &mut Work::default())? {
                            count += 1;
                        }
                    }
                    let ns = start.elapsed().as_nanos();
                    assert_eq!(count, truth.iter().filter(|&&t| t).count());
                    replay.push(serde_json::json!({"arm":arm,"replay_ns":ns,"matches":count}));
                }
            }
            report.push(serde_json::json!({"required":required,"either":either,"excluded":excluded,"scope":format!("{scope:?}"),"horizontal":horizontal,"vertical":vertical,"length":length,"matches":truth.iter().filter(|&&t| t).count(),"samples":samples,"replay":replay}));
        }
    }
    println!(
        "{}",
        serde_json::json!({"records":games.len(),"seed":args[2],"build_ns":build_ns,"sparse_bytes":sparse.iter().map(Vec::len).sum::<usize>(),"structural_bytes":56*games.len(),"sparse_encode_ns":sparse_encode_ns,"structural_encode_ns":specialized_encode_ns,"queries":report})
    );
    Ok(())
}
