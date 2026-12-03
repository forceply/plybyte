use plybyte_conformance::{position_hits, sample_game};
use plybyte_core::*;
use std::{hint::black_box, time::Instant};
fn main() {
    let game = sample_game();
    let q = PositionQuery {
        position: Position::Exact(Start::Standard),
        scope: Scope::AllVariations,
        occurrences: Occurrences::All,
    };
    let cancel = Cancel::default();
    let expected = position_hits(&game, &q, &cancel).unwrap();
    let mut samples = Vec::new();
    for _ in 0..100 {
        let t = Instant::now();
        let actual = position_hits(black_box(&game), black_box(&q), &cancel).unwrap();
        samples.push(t.elapsed().as_nanos() as u64);
        assert_eq!(actual, expected);
    }
    println!(
        "{}",
        serde_json::json!({"samples_ns":samples,"result":expected})
    );
}
