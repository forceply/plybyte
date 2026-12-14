// Original benchmark adapter; use Brett's actual public native APIs.
use brett::{
    chess::{CastlingMode, Fen},
    scid::ScidLibrary,
    search::{build_struct_sig_cache, search_library_from, PositionQuery, PositionSearchMode},
};
use std::{env, hint::black_box, sync::atomic::AtomicBool, time::Instant};

fn main() -> anyhow::Result<()> {
    let a: Vec<_> = env::args().collect();
    let t = Instant::now();
    let db = ScidLibrary::open(&a[1])?;
    let open = t.elapsed().as_nanos();
    let acc = db.accelerator().expect("Brett accelerator");
    let cancel = AtomicBool::new(false);
    let t = Instant::now();
    let cache = build_struct_sig_cache(&db, |_, _| {}, &cancel).expect("Brett structural cache");
    assert_eq!(cache.len(), db.len());
    drop(cache);
    let build = t.elapsed().as_nanos();
    let mut parts = Vec::new();
    for label in ["all", "event", "root", "e4"] {
        let target = match label {
            "root" => Some("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"),
            "e4" => Some("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"),
            _ => None,
        };
        let query = target.map(|fen| {
            let board = fen
                .parse::<Fen>()
                .unwrap()
                .into_position(CastlingMode::Standard)
                .unwrap();
            let mut q = PositionQuery::from_chess_position(&board, PositionSearchMode::Absolute);
            q.max_ply = 131070;
            q
        });
        let mut samples = Vec::new();
        let mut expected = String::new();
        for r in -1..15 {
            let t = Instant::now();
            let (n, ids): (usize, Vec<usize>) = match label {
                "all" => {
                    let n = black_box(&db).len();
                    (n, (1..=n.min(25)).collect())
                }
                "event" => {
                    let id = db.event_id_for_title("Event07").expect("event");
                    let posting = acc.event_games(id);
                    (
                        posting.len(),
                        posting.iter().take(25).map(|i| *i as usize + 1).collect(),
                    )
                }
                _ => {
                    // This API returns rich hits rather than a count-only
                    // result. Measure its actual complete membership path,
                    // not just the first 25 or an invented search engine.
                    let batch = search_library_from(
                        &db,
                        query.as_ref().unwrap(),
                        0,
                        db.len().saturating_add(1),
                        |_, _, _| {},
                        &cancel,
                    );
                    assert!(!batch.truncated && !batch.cancelled);
                    let n = batch.hits.len();
                    let mut ids: Vec<_> =
                        batch.hits.into_iter().map(|h| h.game_index + 1).collect();
                    ids.sort_unstable();
                    ids.truncate(25);
                    (n, ids)
                }
            };
            let elapsed = t.elapsed().as_nanos();
            let v = format!("[{n},{ids:?}]");
            if r < 0 {
                expected = v;
            } else {
                assert_eq!(expected, v);
                samples.push(elapsed);
            }
        }
        parts.push(format!(
            "\"{label}\":{{\"output\":{expected},\"samples_ns\":{samples:?}}}"
        ));
    }
    println!("{{\"engine\":\"brett\",\"open_including_possible_accelerator_build_ns\":{open},\"structural_cache_build_ns\":{build},\"results\":{{{}}}}}",parts.join(","));
    Ok(())
}
