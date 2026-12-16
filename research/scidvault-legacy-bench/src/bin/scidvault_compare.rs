//! ScidVault 0.2.0 benchmark comparator.
//!
//! ScidVault 0.2.0 pins ChessDB 0.4.0 and GigaChess 0.5.1, so it cannot share
//! a binary with the current ChessDB 0.5.0 / GigaChess 0.6.0 comparators.
//! This standalone harness preserves the published driver comparison until
//! ScidVault publishes a driver compatible with the current contracts.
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
use std::{hint::black_box, io::BufReader, path::Path, time::Instant};

const ROOT: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";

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

fn bench(label: &str, name: &str, f: &dyn Fn() -> Value, expected: Value, repeats: usize) -> Value {
    assert_eq!(f(), expected, "{label} {name} warmup");
    let mut samples = Vec::new();
    for _ in 0..repeats {
        let t = Instant::now();
        let out = f();
        samples.push(t.elapsed().as_nanos() as u64);
        assert_eq!(out, expected, "{label} {name}");
    }
    let mut sorted = samples.clone();
    sorted.sort_unstable();
    json!({
        "workload": label,
        "expected": expected,
        "arms": [{"name": name, "samples_ns": samples, "median_ns": sorted[sorted.len() / 2]}]
    })
}

fn synthetic(n: u64, root: &Path) -> Value {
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
        let f = || page_query(&sc, &query, 1);
        results.push(bench(label, "scidvault", &f, expected, 15));
    }
    let rare = (0..n).filter(|i| i % 101 == 0).count() as u64;
    let e4 = Move::quiet(Square::from_coords(4, 1), Square::from_coords(4, 3)).word();
    let f3 = Move::quiet(Square::from_coords(5, 1), Square::from_coords(5, 2)).word();
    let mut expected_buckets = vec![(Some(e4), n - rare), (Some(f3), rare)];
    expected_buckets.sort();
    let expected = json!([n, expected_buckets, (1..=25).collect::<Vec<_>>()]);
    for prepared in [false, true] {
        let f = || opening(&sc, &rootpos, prepared, 1);
        results.push(bench(
            if prepared {
                "root_prepared_including_preparation"
            } else {
                "root_ordinary"
            },
            "scidvault",
            &f,
            expected.clone(),
            15,
        ));
    }
    json!({
        "engine": "scidvault",
        "corpus": "synthetic short mainlines; independent canonical SI4 counterpart; exact count + first 25 ordered IDs; continuation count parity",
        "games": n,
        "samples": 15,
        "build_ns": sc_build,
        "open_ns": sc_open,
        "results": results
    })
}

fn page<D>(db: &D, query: &q::Query, req: &q::PageRequest, c: &Cancel) -> q::Page
where
    D: Database,
    for<'a> D::Session<'a>: QueryPages,
{
    db.read(c, |s| {
        QueryPages::page(s, query, req, q::Cancellation::default())
    })
    .unwrap()
}

fn output(p: &q::Page, offset: u64) -> Value {
    json!([
        p.exact_total.unwrap(),
        p.ids.iter().map(|id| id.0 + offset).collect::<Vec<_>>()
    ])
}

fn pos(fen: &str) -> q::Query {
    let b = Start::Fen {
        fen: fen.into(),
        chess960: false,
    }
    .board()
    .unwrap();
    let p = q::PositionSearch::new(
        q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(&b))),
        q::Window::new(1, 65535, 1, MoveNumbering::Fen, q::VariationScope::Mainline).unwrap(),
    )
    .unwrap();
    q::Query::new(q::Expr::atom(q::RecordAtom::Exists(p)))
}

fn run<D>(db: &D, offset: u64, oracle: &Value) -> Value
where
    D: Database,
    for<'a> D::Session<'a>: QueryPages,
{
    let event = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Text {
            field: q::TextField::Event,
            mode: chessdb::text::TextMatch::Exact,
            value: "Event07".into(),
        },
    )));
    let workloads = [
        ("all", q::Query::new(q::Expr::True)),
        ("event", event),
        ("root", pos(ROOT)),
        ("e4", pos(E4)),
    ];
    let mut results = serde_json::Map::new();
    let req = q::PageRequest::new(25).unwrap().with_total();
    let c = Cancel::default();
    for (label, q) in workloads {
        assert_eq!(
            output(&page(db, &q, &req, &c), offset),
            oracle[label],
            "{label} warmup"
        );
        let mut samples = Vec::new();
        for _ in 0..15 {
            let t = Instant::now();
            let p = black_box(page(db, black_box(&q), &req, &c));
            samples.push(t.elapsed().as_nanos() as u64);
            assert_eq!(output(&p, offset), oracle[label], "{label} parity");
        }
        results.insert(
            label.into(),
            json!({"output":oracle[label],"samples_ns":samples}),
        );
    }
    json!(results)
}

fn pgn(path: &Path, oracle: &Value) -> Value {
    let c = Cancel::default();
    let t = Instant::now();
    let db = scidvault::Database::open(path, Default::default(), &c).unwrap();
    let open = t.elapsed().as_nanos() as u64;
    json!({"engine": "scidvault", "open_ns": open, "results": run(&db, 1, oracle)})
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a.get(1).map(String::as_str) == Some("synthetic") {
        let n: u64 = a[2].parse().unwrap();
        let root = Path::new(&a[3]);
        std::fs::create_dir_all(root).unwrap();
        println!("{}", synthetic(n, root));
    } else {
        assert_eq!(a.get(1).map(String::as_str), Some("scidvault"));
        let path = Path::new(&a[2]);
        let oracle: Value =
            serde_json::from_reader(BufReader::new(std::fs::File::open(&a[3]).unwrap())).unwrap();
        println!("{}", pgn(path, &oracle));
    }
}
