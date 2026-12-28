//! Focused same-binary cache vs exact no-cache budget benchmark on pinned Lichess 100K.
use chessdb::{
    query::{ExactPosition, Expr, PageRequest, Query},
    read::{
        OpeningCount, OpeningPreparationLimits, OpeningRows, OpeningStatistics, PreparedOpening,
        PreparedOpeningExplorer,
    },
    record::Cancel,
};
use gigachess::{Board, Move, Square};
use plybyte::{NativeDatabase, NativeOptions, ProfileOptions};
use std::{env, fs::File, hint::black_box, io::BufReader, path::Path, time::Instant};
fn elapsed(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn median(mut x: Vec<u64>) -> u64 {
    x.sort_unstable();
    x[x.len() / 2]
}
fn main() {
    let a: Vec<_> = env::args().collect();
    let path = Path::new(&a[1]);
    let c = Cancel::default();
    if !path.exists() {
        let db = NativeDatabase::create(path, ProfileOptions::COMPACT, NativeOptions::default())
            .unwrap();
        let report = db
            .import_pgn(BufReader::new(File::open(&a[2]).unwrap()), 256, &c)
            .unwrap();
        assert_eq!(report.committed, 100000);
        db.set_profile(report.snapshot, ProfileOptions::BALANCED, &c)
            .unwrap();
        db.close();
    }
    let db = NativeDatabase::open_read_only(path, NativeOptions::default()).unwrap();
    let q = Query::new(Expr::True);
    let mut b = Board::startpos();
    b.play_checkered(Move::quiet(
        Square::from_coords(4, 1),
        Square::from_coords(4, 3),
    ))
    .unwrap();
    let target = ExactPosition::from_board(&b);
    let req = PageRequest::new(25).unwrap().with_total();
    let expected = db
        .read(&c, |s| {
            Ok((
                s.opening_count(&q, &target)?,
                s.opening_statistics(&q, &target)?,
                s.opening_rows(&q, &target, &req)?,
            ))
        })
        .unwrap();
    let default = OpeningPreparationLimits::default();
    let start = db
        .read(&c, |s| s.prepare_opening(&q, &target, default))
        .unwrap();
    let tight = OpeningPreparationLimits {
        max_retained_bytes: start.retained_bytes(),
        ..default
    };
    println!("mode,round,prep_ns,first_ns,median_warm_ns,p95_warm_ns,retained_before,retained_after,total");
    for round in 0..8 {
        for cache in if round % 2 == 0 {
            [false, true]
        } else {
            [true, false]
        } {
            let t = Instant::now();
            let p = db
                .read(&c, |s| {
                    s.prepare_opening(&q, &target, if cache { default } else { tight })
                })
                .unwrap();
            let prep = elapsed(t);
            let before = p.retained_bytes();
            let run = || {
                db.read(&c, |s| {
                    Ok((
                        s.prepared_opening_count(&p)?,
                        s.prepared_opening_statistics(&p)?,
                        s.prepared_opening_rows(&p, &q, &target, &req)?,
                    ))
                })
                .unwrap()
            };
            let t = Instant::now();
            let result = run();
            let first = elapsed(t);
            assert_eq!(result, expected);
            let after = p.retained_bytes();
            if cache {
                assert!(after > before)
            } else {
                assert_eq!(after, before)
            }
            let mut raw = vec![];
            for _ in 0..15 {
                let t = Instant::now();
                let got = black_box(run());
                raw.push(elapsed(t));
                assert_eq!(got, expected);
            }
            let m = median(raw.clone());
            raw.sort_unstable();
            let p95 = raw[14];
            println!(
                "{},{},{},{},{},{},{},{},{}",
                if cache { "cached" } else { "uncached" },
                round,
                prep,
                first,
                m,
                p95,
                before,
                after,
                expected.0
            );
        }
    }
}
