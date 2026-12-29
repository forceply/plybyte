//! Paired public API listing probe, same verified native database for both executables.
//! Input fixture is the existing public native benchmark corpus; no app or private data.
use chessdb::{query as q, text::TextMatch};
use plybyte::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{hint::black_box, path::Path, time::Instant};
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn build(path: &Path, source: &Path, profile: ProfileOptions, expected: u64) -> Result<()> {
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::create(path, profile, NativeOptions::default())?;
    let create_ns = ns(t);
    let t = Instant::now();
    let report = plybyte::native_import::import_chessbase(
        &db,
        source,
        records::Eligibility::GamesAndAnalysis,
        256,
        &c,
    )
    .map_err(|e| Error::Invalid(e.to_string()))?;
    let import_ns = ns(t);
    assert_eq!(report.committed, expected);
    let t = Instant::now();
    db.read(&c, |s| {
        assert_eq!(s.verify()? as u64, expected);
        Ok(())
    })?;
    let verify_ns = ns(t);
    let allocated_bytes = db.allocated_bytes();
    db.close();
    let file_bytes = std::fs::metadata(path).unwrap().len();
    println!(
        "{}",
        json!({"records":expected,"create_ns":create_ns,"import_ns":import_ns,"verify_ns":verify_ns,"allocated_bytes":allocated_bytes,"file_bytes":file_bytes,"coverage":report.coverage})
    );
    Ok(())
}
fn measure(path: &Path, expected: u64, repetitions: usize) -> Result<()> {
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::open_read_only(path, NativeOptions::default())?;
    let open_ns = ns(t);
    assert_eq!(db.read(&c, |s| s.count())?, expected);
    let all = q::Query::new(q::Expr::True).with_eligibility(q::Eligibility::GamesAndAnalysis);
    let games = q::Query::new(q::Expr::True).with_eligibility(q::Eligibility::Games);
    let name = |field| {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field,
            mode: TextMatch::Contains,
            value: "Player0000".into(),
        }))
    };
    let filtered = q::Query::new(name(q::TextField::White).or(name(q::TextField::Black)))
        .with_eligibility(q::Eligibility::GamesAndAnalysis);
    let free = q::PageRequest::new(20).unwrap();
    let counted = free.clone().with_total();
    let first = db.read(&c, |s| s.shared_query_page(&all, &counted))?;
    assert_eq!(first.exact_total, Some(expected));
    let next = counted.clone().after(first.next.unwrap());
    let cases = [
        ("all_free", all.clone(), free.clone()),
        ("all_counted", all.clone(), counted.clone()),
        ("all_count", all.clone(), q::PageRequest::count_only()),
        ("all_next_counted", all.clone(), next),
        ("games_counted", games, counted.clone()),
        ("union_name_filter", filtered, free.clone()),
        (
            "union_year_order",
            all.with_sort(q::Sort::YearDescending),
            free,
        ),
    ];
    let mut cells = Vec::new();
    for (name, query, request) in cases {
        let run = || {
            db.read(&c, |s| {
                let m = s.shared_query_page_measured(&query, &request)?;
                let ids = m.page.ids.iter().map(|i| GameId(i.0)).collect::<Vec<_>>();
                let headers = s.headers(&ids)?;
                Ok((m.page, headers, m.diagnostics.eligible_headers))
            })
        };
        let t = Instant::now();
        let a = run()?;
        let first_ns = ns(t);
        let mut samples = Vec::new();
        for _ in 0..repetitions {
            let t = Instant::now();
            let r = black_box(run()?);
            samples.push(ns(t));
            assert_eq!(r, a);
        }
        // Candidate and baseline use the same physical generation, so page IDs,
        // totals, cursor and full ordered header payload must match exactly.
        let cursor =
            a.0.next
                .as_ref()
                .map(|c| c.encode().expect("verified cursor"));
        let output = json!([a.0.ids, a.0.exact_total, cursor, a.1]);
        let sha = format!("{:x}", Sha256::digest(serde_json::to_vec(&output).unwrap()));
        cells.push(json!({"label":name,"ids":a.0.ids,"total":a.0.exact_total,"more":a.0.next.is_some(),"digest":sha,"eligible_headers":a.2,"first_ns":first_ns,"samples_ns":samples}));
    }
    let t = Instant::now();
    db.close();
    let close_ns = ns(t);
    println!(
        "{}",
        json!({"records":expected,"open_ns":open_ns,"close_ns":close_ns,"cells":cells})
    );
    Ok(())
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    match a[1].as_str() {
        "build" => {
            let profile = match a[4].as_str() {
                "compact" => ProfileOptions::COMPACT,
                "balanced" => ProfileOptions::BALANCED,
                "extended" => ProfileOptions::EXTENDED,
                _ => panic!("invalid profile"),
            };
            build(
                Path::new(&a[2]),
                Path::new(&a[3]),
                profile,
                a[5].parse().unwrap(),
            )
        }
        "measure" => measure(
            Path::new(&a[2]),
            a[3].parse().unwrap(),
            a[4].parse().unwrap(),
        ),
        _ => panic!("expected build or measure"),
    }
}
