use chessdb::{
    metadata::{PlayerSide, RatingKind},
    query::{self as q, QueryPages},
    read::{
        Database, OpeningCount, OpeningRows, OpeningStatistics, PreparedOpening,
        PreparedOpeningExplorer, SearchCount,
    },
    record::{
        records::{PlayableRecord, RecordAttributes},
        Annotation, Cancel, Entity, Fact, Game, Header, Line, Node, Start,
    },
    GameId, MoveNumbering,
};
use gigachess::{Board, Move, Square};
use serde_json::{json, Value};
use std::{path::Path, time::Instant};

// Independently authored counterpart of the pinned CBVault fixture recipe.
// Only common query fields are claimed equivalent; this is not a conversion test.
fn record(i: u64, n: u64) -> PlayableRecord {
    let names = (n / 10).clamp(100, 100_000);
    let name = |i| Entity {
        id: None,
        name: Some(format!("Player{i:06} First")),
    };
    let word =
        |a, b, c, d| Move::quiet(Square::from_coords(a, b), Square::from_coords(c, d)).word();
    let moves = if i % 101 == 0 {
        vec![
            word(5, 1, 5, 2),
            word(4, 6, 4, 4),
            word(6, 1, 6, 3),
            word(3, 7, 7, 3),
        ]
    } else {
        vec![word(4, 1, 4, 3), word(4, 6, 4, 4)]
    };
    let game = Game {
        header: Header {
            id: GameId(i + 1),
            white: name(i % names),
            black: name((i * 17 + 9) % names),
            event: Entity {
                id: None,
                name: Some(format!("Event{:02}", i % 20)),
            },
            site: Entity {
                id: None,
                name: Some("City".into()),
            },
            date: chessdb::metadata::PartialDate {
                year: 2025,
                month: Some(1),
                day: Some(1),
            },
            white_elo: Fact::Value((2100 + i % 801) as u32),
            black_elo: Fact::Value((2100 + (i * 7) % 801) as u32),
            result: Fact::Value(chessdb::metadata::Score::Draw),
            eco: None,
            round: None,
            tags: Default::default(),
            mainline_plies: moves.len() as u32,
        },
        start: Start::Standard,
        line: Line {
            initial_comments: vec![],
            moves: moves
                .into_iter()
                .map(|word| Node {
                    word,
                    annotation: Annotation {
                        before: vec![],
                        after: vec![],
                        nags: vec![],
                    },
                    alternatives: vec![],
                })
                .collect(),
        },
    };
    let attributes = RecordAttributes::authored(&game).unwrap();
    PlayableRecord { game, attributes }
}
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
    json!({"workload":label,"expected":expected,"arms":arms.iter().enumerate().map(|(i,(name,_))|{let mut s=samples[i].clone();s.sort_unstable();json!({"name":name,"samples_ns":samples[i],"median_ns":s[s.len()/2]})}).collect::<Vec<_>>()})
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n: u64 = args[1].parse().unwrap();
    let cbpath = Path::new(&args[2]);
    let root = Path::new(&args[3]);
    std::fs::create_dir_all(root).unwrap();
    let c = Cancel::default();
    let t = Instant::now();
    let scdir = root.join("scid");
    assert_eq!(
        scidvault::si4_export::create(&scdir, (0..n).map(|i| Ok(record(i, n))), &c).unwrap(),
        n
    );
    let sc_build = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    let sc =
        scidvault::Database::open(&scdir.join("database.si4"), Default::default(), &c).unwrap();
    let sc_open = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    let cb = cbvault::bridge::Database::open(cbpath).unwrap();
    let cb_open = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    let path = root.join("compact.pb");
    let compact =
        plybyte::NativeDatabase::create(&path, plybyte::IndexOptions::COMPACT, Default::default())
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
    let t = Instant::now();
    let path2 = root.join("reference.pb");
    let reference =
        plybyte::NativeDatabase::create(&path2, plybyte::IndexOptions::COMPACT, Default::default())
            .unwrap();
    let report = plybyte::native_import::import_chessbase(
        &reference,
        cbpath,
        plybyte::records::Eligibility::Games,
        256,
        &c,
    )
    .unwrap();
    assert_eq!(report.committed, n);
    let ref_import = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    reference
        .set_indexes(report.snapshot, plybyte::IndexOptions::REFERENCE, &c)
        .unwrap();
    let ref_index = t.elapsed().as_nanos() as u64;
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
    let pos = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(rootpos.clone())),
            q::Window::new(1, 1, 1, MoveNumbering::Fen, q::VariationScope::Mainline).unwrap(),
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
        ("exact_root", pos, (1..=n).collect()),
    ] {
        let expected = json!([ids.len(), ids.iter().take(25).collect::<Vec<_>>()]);
        let arms: Vec<(&str, Box<dyn Fn() -> Value>)> = vec![
            ("cbvault", Box::new(|| page_query(&cb, &query, 1))),
            ("scidvault", Box::new(|| page_query(&sc, &query, 1))),
            (
                "plybyte-compact",
                Box::new(|| page_query(&compact, &query, 0)),
            ),
            (
                "plybyte-reference",
                Box::new(|| page_query(&reference, &query, 0)),
            ),
        ];
        results.push(bench(label, &arms, expected, 15));
    }
    let rare = (0..n).filter(|i| i % 101 == 0).count() as u64;
    let e4 = Move::quiet(Square::from_coords(4, 1), Square::from_coords(4, 3)).word();
    let f3 = Move::quiet(Square::from_coords(5, 1), Square::from_coords(5, 2)).word();
    let mut expected_buckets = vec![(Some(e4), n - rare), (Some(f3), rare)];
    expected_buckets.sort();
    let expected = json!([n, expected_buckets, (1..=25).collect::<Vec<_>>()]);
    for prepared in [false, true] {
        let arms: Vec<(&str, Box<dyn Fn() -> Value>)> = vec![
            ("cbvault", Box::new(|| opening(&cb, &rootpos, prepared, 1))),
            (
                "scidvault",
                Box::new(|| opening(&sc, &rootpos, prepared, 1)),
            ),
            (
                "plybyte-compact",
                Box::new(|| opening(&compact, &rootpos, prepared, 0)),
            ),
            (
                "plybyte-reference",
                Box::new(|| opening(&reference, &rootpos, prepared, 0)),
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
            15,
        ));
    }
    println!(
        "{}",
        json!({"corpus":"synthetic short mainlines; independent canonical SI4 counterpart; exact count + first 25 ordered IDs; continuation count parity","games":n,"samples":15,"build_ns":{"scid":sc_build,"compact":compact_build,"reference_import":ref_import,"reference_index":ref_index},"open_ns":{"cb":cb_open,"scid":sc_open},"results":results})
    );
}
