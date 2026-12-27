use chessdb::{
    metadata::{PlayerSide, RatingKind},
    query::{self as q, QueryPages},
    read::{
        Database, OpeningCount, OpeningRows, OpeningStatistics, PreparedOpening,
        PreparedOpeningExplorer, SearchCount,
    },
    record::Cancel,
    MoveNumbering,
};
use gigachess::{Board, Move, Square};
use serde_json::{json, Value};
use std::{path::Path, time::Instant};

fn page_query<D>(db: &D, q: &q::Query, offset: u64) -> Value
where
    D: Database,
    for<'a> D::Session<'a>: QueryPages + SearchCount,
{
    db.read(&Cancel::default(), |s| {
        let p = QueryPages::page(
            s,
            q,
            &q::PageRequest::new(25).unwrap().with_total(),
            q::Cancellation::default(),
        )?;
        let count = s.query_count(q)?;
        assert_eq!(p.exact_total, Some(count));
        Ok(json!([
            count,
            p.ids.iter().map(|x| x.0 + offset).collect::<Vec<_>>()
        ]))
    })
    .unwrap()
}

fn opening<D, P>(db: &D, target: &q::ExactPosition, prepared: bool, offset: u64) -> Value
where
    D: Database + 'static,
    P: PreparedOpening + Send + Sync + 'static,
    for<'a> D::Session<'a>: PreparedOpeningExplorer<Prepared = P>,
{
    let q = q::Query::new(q::Expr::True);
    let req = q::PageRequest::new(25).unwrap().with_total();
    let c = Cancel::default();
    if prepared {
        let p = db
            .read(&c, |s| s.prepare_opening(&q, target, Default::default()))
            .unwrap();
        let (count, stats, rows) = db
            .read(&c, |s| {
                Ok((
                    s.prepared_opening_count(&p)?,
                    s.prepared_opening_statistics(&p)?,
                    s.prepared_opening_rows(&p, &q, target, &req)?,
                ))
            })
            .unwrap();
        json!([
            count,
            stats
                .continuations
                .iter()
                .map(|(k, v)| (*k, v.count))
                .collect::<Vec<_>>(),
            rows.page
                .ids
                .iter()
                .map(|x| x.0 + offset)
                .collect::<Vec<_>>()
        ])
    } else {
        let (count, stats, rows) = db
            .read(&c, |s| {
                Ok((
                    s.opening_count(&q, target)?,
                    s.opening_statistics(&q, target)?,
                    s.opening_rows(&q, target, &req)?,
                ))
            })
            .unwrap();
        json!([
            count,
            stats
                .continuations
                .iter()
                .map(|(k, v)| (*k, v.count))
                .collect::<Vec<_>>(),
            rows.page
                .ids
                .iter()
                .map(|x| x.0 + offset)
                .collect::<Vec<_>>()
        ])
    }
}

fn bench(
    label: &str,
    arms: &[(&str, Box<dyn Fn() -> Value + '_>)],
    expected: Value,
    repeats: usize,
) -> Value {
    let mut samples = vec![Vec::new(); arms.len()];
    for (name, f) in arms {
        assert_eq!(f(), expected, "{label} {name} warmup");
    }
    for r in 0..repeats {
        for j in 0..arms.len() {
            let i = if r % 2 == 0 {
                (j + r / 2) % arms.len()
            } else {
                (arms.len() - 1 - j + r / 2) % arms.len()
            };
            let t = Instant::now();
            let out = (arms[i].1)();
            let ns = t.elapsed().as_nanos() as u64;
            assert_eq!(out, expected, "{label} {}", arms[i].0);
            samples[i].push(ns);
        }
    }
    json!({
        "workload": label,
        "expected": expected,
        "arms": arms.iter().enumerate().map(|(i, (name, _))| {
            let mut s = samples[i].clone();
            s.sort_unstable();
            let p95 = s[((s.len() * 95).div_ceil(100)).saturating_sub(1).min(s.len() - 1)];
            json!({"name": name, "samples_ns": samples[i], "median_ns": s[s.len() / 2], "p95_ns": p95})
        }).collect::<Vec<_>>()
    })
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n: u64 = args[1].parse().unwrap();
    let cbpath = Path::new(&args[2]);
    let root = Path::new(&args[3]);
    std::fs::create_dir_all(root).unwrap();
    let c = Cancel::default();

    let t = Instant::now();
    let cb = cbvault::bridge::Database::open(cbpath).unwrap();
    let cb_open = t.elapsed().as_nanos() as u64;

    // Build PlyByte Compact
    let t = Instant::now();
    let compact_path = root.join("compact.pb");
    let compact = plybyte::NativeDatabase::create_profile(
        &compact_path,
        plybyte::ProfileOptions::COMPACT,
        Default::default(),
    )
    .unwrap();
    let report = plybyte::native_import::import_chessbase(
        &compact,
        cbpath,
        plybyte::records::Eligibility::Games,
        256,
        &c,
    )
    .unwrap();
    assert_eq!(report.committed, n);
    let compact_build = t.elapsed().as_nanos() as u64;

    // Build PlyByte Adaptive (V7 default) via prepare_profile_copy
    let adaptive_path = root.join("adaptive.pb");
    let t = Instant::now();
    compact
        .prepare_profile_copy(
            report.snapshot,
            &adaptive_path,
            plybyte::ProfileOptions::ADAPTIVE,
            Default::default(),
            &c,
        )
        .unwrap();
    let adaptive_index = t.elapsed().as_nanos() as u64;
    let adaptive =
        plybyte::NativeDatabase::open_read_only(&adaptive_path, Default::default()).unwrap();

    // Build PlyByte ExtendedAdaptive via prepare_profile_copy
    let extended_path = root.join("extended.pb");
    let t = Instant::now();
    compact
        .prepare_profile_copy(
            report.snapshot,
            &extended_path,
            plybyte::ProfileOptions::EXTENDED_ADAPTIVE,
            Default::default(),
            &c,
        )
        .unwrap();
    let extended_index = t.elapsed().as_nanos() as u64;
    let extended =
        plybyte::NativeDatabase::open_read_only(&extended_path, Default::default()).unwrap();

    // Export identical canonical games from PlyByte Compact into ScidVault 0.3.0 SI4
    // (SI4 represents plain game records without ChessBase supplemental attributes).
    let scid_dir = root.join("scidvault-030");
    let t = Instant::now();
    let mut records_buf = Vec::with_capacity(n as usize);
    compact
        .read(&c, |s| {
            s.visit(|r| {
                let attributes = plybyte::records::RecordAttributes::authored(&r.game)?;
                records_buf.push(plybyte::records::PlayableRecord {
                    game: r.game,
                    attributes,
                });
                Ok(())
            })
        })
        .unwrap();
    let exported =
        scidvault::si4_export::create(&scid_dir, records_buf.into_iter().map(Ok), &c).unwrap();
    assert_eq!(exported, n);
    let scid_build = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    let scid =
        scidvault::Database::open(&scid_dir.join("database.si4"), Default::default(), &c).unwrap();
    let scid_open = t.elapsed().as_nanos() as u64;

    let all = q::Query::new(q::Expr::True);
    let rating = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Rating {
            side: PlayerSide::White,
            kind: RatingKind::ELO,
            min: Some(2800),
            max: None,
        },
    )));
    let rootpos = q::ExactPosition::from_board(&Board::startpos());
    let e4_board = {
        let mut b = Board::startpos();
        b.play(Move::quiet(
            Square::from_coords(4, 1),
            Square::from_coords(4, 3),
        ))
        .unwrap();
        b
    };
    let e4pos = q::ExactPosition::from_board(&e4_board);
    let pos_root = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(rootpos.clone())),
            q::Window::new(1, 1, 1, MoveNumbering::Fen, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )));
    let pos_e4 = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(e4pos.clone())),
            q::Window::new(1, 65535, 1, MoveNumbering::Fen, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )));

    let mut results = Vec::new();
    for (label, query, ids) in [
        ("all", all, (1..=n).collect::<Vec<_>>()),
        (
            "white_elo_2800",
            rating,
            (0..n)
                .filter(|i| 2100 + i % 801 >= 2800)
                .map(|i| i + 1)
                .collect(),
        ),
        ("exact_root", pos_root, (1..=n).collect()),
        (
            "exact_e4",
            pos_e4,
            (0..n).filter(|i| i % 101 != 0).map(|i| i + 1).collect(),
        ),
    ] {
        let expected = json!([ids.len(), ids.iter().take(25).collect::<Vec<_>>()]);
        let arms: Vec<(&str, Box<dyn Fn() -> Value>)> = vec![
            ("cbvault-0.9.1", Box::new(|| page_query(&cb, &query, 0))),
            ("scidvault-0.3.0", Box::new(|| page_query(&scid, &query, 1))),
            (
                "plybyte-compact",
                Box::new(|| page_query(&compact, &query, 0)),
            ),
            (
                "plybyte-adaptive",
                Box::new(|| page_query(&adaptive, &query, 0)),
            ),
            (
                "plybyte-extended",
                Box::new(|| page_query(&extended, &query, 0)),
            ),
        ];
        results.push(bench(label, &arms, expected, 30));
    }

    let rare = (0..n).filter(|i| i % 101 == 0).count() as u64;
    let e4 = Move::quiet(Square::from_coords(4, 1), Square::from_coords(4, 3)).word();
    let f3 = Move::quiet(Square::from_coords(5, 1), Square::from_coords(5, 2)).word();
    let mut expected_buckets = vec![(Some(e4), n - rare), (Some(f3), rare)];
    expected_buckets.sort();
    let expected = json!([n, expected_buckets, (1..=25).collect::<Vec<_>>()]);
    for prepared in [false, true] {
        let arms: Vec<(&str, Box<dyn Fn() -> Value>)> = vec![
            (
                "cbvault-0.9.1",
                Box::new(|| opening(&cb, &rootpos, prepared, 0)),
            ),
            (
                "scidvault-0.3.0",
                Box::new(|| opening(&scid, &rootpos, prepared, 1)),
            ),
            (
                "plybyte-compact",
                Box::new(|| opening(&compact, &rootpos, prepared, 0)),
            ),
            (
                "plybyte-adaptive",
                Box::new(|| opening(&adaptive, &rootpos, prepared, 0)),
            ),
            (
                "plybyte-extended",
                Box::new(|| opening(&extended, &rootpos, prepared, 0)),
            ),
        ];
        results.push(bench(
            if prepared {
                "root_prepared_including_preparation"
            } else {
                "root_ordinary"
            },
            &arms,
            expected.clone(),
            30,
        ));
    }
    println!(
        "{}",
        json!({
            "corpus": "synthetic short mainlines; identical canonical games across CBVault 0.9.1, ScidVault 0.3.0 SI4, and PlyByte 0.3.0 Compact/Adaptive/ExtendedAdaptive; exact count + first 25 ordered IDs; continuation count parity",
            "games": n,
            "samples": 30,
            "build_ns": {
                "compact": compact_build,
                "adaptive_index": adaptive_index,
                "extended_index": extended_index,
                "scidvault_si4_export": scid_build
            },
            "open_ns": {
                "cbvault": cb_open,
                "scidvault": scid_open
            },
            "results": results
        })
    );
}
