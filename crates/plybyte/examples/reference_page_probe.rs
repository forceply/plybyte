//! Reproducible paired metadata-page probe; no private input required.
//! create <new-file> <pgn-file>; measure <existing-file>
use plybyte::research::*;
use plybyte::*;
use sha2::{Digest, Sha256};
use std::{fs::File, io::BufReader, path::Path, time::Instant};
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().collect::<Vec<_>>();
    let path = Path::new(args.get(2).ok_or("database path")?);
    let c = Cancel::default();
    let options = NativeOptions::default();
    if args[1] == "create" {
        if path.exists() {
            return Err("database already exists".into());
        }
        let db = NativeDatabase::create_research_indexed(path, IndexOptions::COMPACT, options)?;
        let input = BufReader::new(File::open(args.get(3).ok_or("PGN input")?)?);
        let report = db.import_pgn(input, 256, &c)?;
        db.set_indexes(report.snapshot, IndexOptions::REFERENCE, &c)?;
        println!(
            "{}",
            serde_json::json!({"created":report.committed,"snapshot":db.snapshot_id()?})
        );
        db.close();
        return Ok(());
    }
    if args[1] != "measure" {
        return Err("expected create or measure".into());
    }
    let db = NativeDatabase::open_read_only(path, options)?;
    let q = Query {
        filter: Filter::All,
        position: None,
        sort: Sort::Id,
    };
    let p = PageRequest {
        limit: 20,
        after: None,
        exact_total: false,
    };
    let count = db.read(&c, |s| s.count())?;
    assert!(count > 40);
    let first = db.read(&c, |s| s.page(&q, &p))?;
    let cursor = first.next.clone().expect("next page");
    let counted = PageRequest {
        exact_total: true,
        ..p.clone()
    };
    let next = PageRequest {
        after: Some(cursor),
        ..p.clone()
    };
    let exact = Query {
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        ..q.clone()
    };
    let sorted = Query {
        sort: Sort::YearDescending,
        ..q.clone()
    };
    let filtered = Query {
        filter: Filter::Text {
            field: Field::EitherPlayer,
            mode: TextMatch::Contains,
            value: "Player0000".into(),
        },
        ..q.clone()
    };
    let mut reports = Vec::new();
    for (name, query, request) in [
        ("first_count_free", &q, &p),
        ("first_counted", &q, &counted),
        ("next_count_free", &q, &next),
        ("exact_count_free", &exact, &p),
        ("sorted_count_free", &sorted, &p),
        ("filtered_count_free", &filtered, &p),
    ] {
        let expected = db.read(&c, |s| s.page(query, request))?;
        let diag = db.read(&c, |s| s.explain(query))?;
        let mut times = Vec::new();
        for _ in 0..7 {
            let t = Instant::now();
            let page = db.read(&c, |s| s.page(query, request))?;
            times.push(t.elapsed().as_nanos() as u64);
            assert_eq!(page, expected);
        }
        let mut sorted_times = times.clone();
        sorted_times.sort_unstable();
        reports.push(
            serde_json::json!({"workload":name,"query":query,"request":request,
          "diagnostics":diag,"median_ns":sorted_times[3],"samples_ns":times,
          "digest":format!("{:x}",Sha256::digest(serde_json::to_vec(&expected)?)),
          "rows":expected.rows.len(),"exact_total":expected.exact_total}),
        );
    }
    assert_eq!(
        db.read(&c, |s| s.page(&q, &counted))?.exact_total,
        Some(count)
    );
    println!(
        "{}",
        serde_json::json!({"count":count,"snapshot":db.snapshot_id()?,
        "runtime":NativeDatabase::runtime_version(),"samples":reports})
    );
    db.close();
    Ok(())
}
