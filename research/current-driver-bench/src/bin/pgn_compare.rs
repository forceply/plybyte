// Benchmark-only adapter: actual PlyByte/ScidVault APIs on the same PGN.
use chessdb::{
    query::{self as q, QueryPages},
    read::Database,
    record::{Cancel, Start},
    MoveNumbering,
};
use serde_json::{json, Value};
use std::{io::BufReader, path::Path, time::Instant};
const ROOT: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
fn page<D>(db: &D, q: &q::Query, offset: u64) -> Value
where
    D: Database,
    for<'a> D::Session<'a>: QueryPages,
{
    db.read(&Cancel::default(), |s| {
        let p = QueryPages::page(
            s,
            q,
            &q::PageRequest::new(25).unwrap().with_total(),
            q::Cancellation::default(),
        )?;
        Ok(json!([
            p.exact_total.unwrap(),
            p.ids.iter().map(|id| id.0 + offset).collect::<Vec<_>>()
        ]))
    })
    .unwrap()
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
    for (label, q) in workloads {
        assert_eq!(page(db, &q, offset), oracle[label], "{label} warmup");
        let mut samples = Vec::new();
        for _ in 0..15 {
            let t = Instant::now();
            let p = page(db, &q, offset);
            samples.push(t.elapsed().as_nanos() as u64);
            assert_eq!(p, oracle[label], "{label} parity");
        }
        results.insert(
            label.into(),
            json!({"output":oracle[label],"samples_ns":samples}),
        );
    }
    json!(results)
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let mode = &a[1];
    let path = Path::new(&a[2]);
    let c = Cancel::default();
    let oracle: Value = serde_json::from_reader(std::fs::File::open(&a[3]).unwrap()).unwrap();
    if mode == "scidvault" {
        let t = Instant::now();
        let db = scidvault::Database::open(path, Default::default(), &c).unwrap();
        let open = t.elapsed().as_nanos() as u64;
        println!(
            "{}",
            json!({"engine":mode,"open_ns":open,"results":run(&db,1,&oracle)})
        );
    } else {
        let options = if mode == "compact" {
            plybyte::IndexOptions::COMPACT
        } else {
            assert_eq!(mode, "reference");
            plybyte::IndexOptions::REFERENCE
        };
        let t = Instant::now();
        let db = plybyte::NativeDatabase::create(
            path,
            plybyte::IndexOptions::COMPACT,
            Default::default(),
        )
        .unwrap();
        let r = db
            .import_pgn(BufReader::new(std::fs::File::open(&a[4]).unwrap()), 256, &c)
            .unwrap();
        assert_eq!(r.committed, oracle["all"][0].as_u64().unwrap());
        let import = t.elapsed().as_nanos() as u64;
        let t = Instant::now();
        db.set_indexes(r.snapshot, options, &c).unwrap();
        let index = t.elapsed().as_nanos() as u64;
        drop(db);
        let t = Instant::now();
        let db = plybyte::NativeDatabase::open(path, Default::default()).unwrap();
        let open = t.elapsed().as_nanos() as u64;
        println!(
            "{}",
            json!({"engine":mode,"import_ns":import,"index_ns":index,"open_ns":open,"results":run(&db,0,&oracle)})
        );
    }
}
