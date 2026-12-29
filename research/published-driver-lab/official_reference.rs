// Benchmark-only adapter: actual PlyByte APIs on the same PGN.
use chessdb::{
    query::{self as q, QueryPages},
    read::Database,
    record::{Cancel, Start},
    MoveNumbering,
};
use serde_json::{json, Value};
use std::{hint::black_box, io::BufReader, path::Path, time::Instant};
const ROOT: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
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
// Batched timing for sub-microsecond operations. Keep native count,
// canonical count, scoped page and fresh scope page distinct. Never use
// JSON conversion, import, open, or oracle comparison in the timed loop.
fn micro(db: &plybyte::NativeDatabase, oracle: &Value) -> Value {
    const BATCH: usize = 1024;
    const REPEATS: usize = 30;
    let c = Cancel::default();
    let query = q::Query::new(q::Expr::True);
    let req = q::PageRequest::new(25).unwrap().with_total();
    let expected = oracle["all"][0].as_u64().unwrap();
    let mut result = serde_json::Map::new();
    for mode in [
        "scoped_native_count",
        "scoped_canonical_count",
        "scoped_page",
        "fresh_scope_native_count",
        "fresh_scope_page",
    ] {
        let mut samples = Vec::new();
        for _ in 0..REPEATS {
            let elapsed = if mode.starts_with("scoped_") {
                db.read(&c, |s| {
                    assert_eq!(s.count()?, expected);
                    assert_eq!(s.shared_query_count(&query)?, expected);
                    assert_eq!(
                        output(&s.shared_query_page(&query, &req)?, 0),
                        oracle["all"]
                    );
                    let t = Instant::now();
                    for _ in 0..BATCH {
                        match mode {
                            "scoped_native_count" => {
                                black_box(black_box(s).count()?);
                            }
                            "scoped_canonical_count" => {
                                black_box(black_box(s).shared_query_count(black_box(&query))?);
                            }
                            _ => {
                                drop(black_box(
                                    black_box(s).shared_query_page(black_box(&query), &req)?,
                                ));
                            }
                        }
                    }
                    Ok(t.elapsed().as_nanos() as u64)
                })
                .unwrap()
            } else {
                let t = Instant::now();
                for _ in 0..BATCH {
                    if mode == "fresh_scope_native_count" {
                        black_box(db.read(&c, |s| s.count()).unwrap());
                    } else {
                        drop(black_box(page(db, black_box(&query), &req, &c)));
                    }
                }
                t.elapsed().as_nanos() as u64
            };
            samples.push(elapsed);
        }
        let value = if mode.ends_with("page") {
            oracle["all"].clone()
        } else {
            json!(expected)
        };
        result.insert(
            mode.into(),
            json!({"output":value,"batch":BATCH,"batch_samples_ns":samples}),
        );
    }
    json!(result)
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let mode = &a[1];
    let path = Path::new(&a[2]);
    let c = Cancel::default();
    let oracle: Value = serde_json::from_reader(std::fs::File::open(&a[3]).unwrap()).unwrap();
    let t = Instant::now();
    if mode == "scidvault" {
        let db = scidvault::Database::open(path, Default::default(), &c).unwrap();
        let open = t.elapsed().as_nanos() as u64;
        println!(
            "{}",
            json!({"engine":"scidvault","engine_version":"0.3.1","open_ns":open,"results":run(&db,1,&oracle)})
        );
        return;
    }
    let db =
        plybyte::NativeDatabase::create(path, plybyte::ProfileOptions::COMPACT, Default::default())
            .unwrap();
    let r = db
        .import_pgn(BufReader::new(std::fs::File::open(&a[4]).unwrap()), 256, &c)
        .unwrap();
    assert_eq!(r.committed, oracle["all"][0].as_u64().unwrap());
    let import = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    match mode.as_str() {
        "compact" => {}
        "balanced" => {
            db.set_profile(r.snapshot, plybyte::ProfileOptions::BALANCED, &c)
                .unwrap();
        }
        "extended" => {
            db.set_profile(r.snapshot, plybyte::ProfileOptions::EXTENDED, &c)
                .unwrap();
        }

        other => panic!("unknown pgn_compare mode: {other}"),
    }
    let index = t.elapsed().as_nanos() as u64;
    drop(db);
    let t = Instant::now();
    let db = plybyte::NativeDatabase::open(path, Default::default()).unwrap();
    let open = t.elapsed().as_nanos() as u64;
    println!(
        "{}",
        json!({"engine":mode,"import_ns":import,"index_ns":index,"open_ns":open,"results":run(&db,0,&oracle),"micro":micro(&db,&oracle)})
    );
}
