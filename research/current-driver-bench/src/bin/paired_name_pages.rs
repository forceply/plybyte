//! Paired public API either-player contains probe, same verified native database for both executables.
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
    use std::io::BufReader;
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::create(
        path,
        ProfileOptions::COMPACT,
        NativeOptions {
            max_read_age: std::time::Duration::from_secs(1800),
            ..Default::default()
        },
    )?;
    let create_ns = ns(t);
    let t = Instant::now();
    let r = db
        .import_pgn(
            BufReader::new(std::fs::File::open(source).unwrap()),
            256,
            &c,
        )
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let import_ns = ns(t);
    assert_eq!(r.committed, expected);
    let t = Instant::now();
    if profile != ProfileOptions::COMPACT {
        db.set_profile(r.snapshot, profile, &c)?;
    }
    let index_ns = ns(t);
    let t = Instant::now();
    db.read(&c, |s| {
        assert_eq!(s.verify()? as u64, expected);
        Ok(())
    })?;
    let verify_ns = ns(t);
    let allocated_bytes = db.allocated_bytes();
    db.close();
    println!(
        "{}",
        json!({"records":expected,"create_ns":create_ns,"import_ns":import_ns,"index_ns":index_ns,"verify_ns":verify_ns,"allocated_bytes":allocated_bytes})
    );
    Ok(())
}
fn export(source: &Path, dest: &Path, expected: u64) -> Result<()> {
    use std::io::{BufWriter, Write};
    let db = cbvault::bridge::Database::open(source).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut buf = cbvault::bridge::GameBuf::new();
    let mut out = BufWriter::new(std::fs::File::create_new(dest).unwrap());
    let mut n = 0;
    for h in db.headers() {
        let id = h.unwrap().id;
        let text = db.game_pgn_with(id, &mut buf, true).unwrap();
        out.write_all(text.trim_end().as_bytes()).unwrap();
        out.write_all(b"\n\n").unwrap();
        n += 1;
    }
    out.flush().unwrap();
    assert_eq!(n, expected);
    Ok(())
}
fn measure(path: &Path, expected: u64, repetitions: usize) -> Result<()> {
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::open_read_only(path, NativeOptions::default())?;
    let open_ns = ns(t);
    assert_eq!(db.read(&c, |s| s.count())?, expected);
    let all = q::Query::new(q::Expr::True).with_eligibility(q::Eligibility::GamesAndAnalysis);
    let first_name = db.read(&c, |s| {
        let p = s.shared_query_page(&all, &q::PageRequest::new(1).unwrap())?;
        let h = s.header(GameId(p.ids[0].0))?;
        Ok(h.white.name.expect("public corpus first white name"))
    })?;
    let leaf = |field, value: &str| {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field,
            mode: TextMatch::Contains,
            value: value.to_owned(),
        }))
    };
    let either = |value: &str| {
        q::Query::new(leaf(q::TextField::White, value).or(leaf(q::TextField::Black, value)))
            .with_eligibility(q::Eligibility::GamesAndAnalysis)
    };
    let free = q::PageRequest::new(20).unwrap();
    let counted = free.clone().with_total();
    let known = either(&first_name);
    let broad = either("a");
    let absent = either("__forceply_no_such_name_20261229__");
    let first = db.read(&c, |s| s.shared_query_page(&broad, &counted))?;
    assert!(first.exact_total.is_some_and(|n| n > 20));
    let next = counted.clone().after(first.next.unwrap());
    let single = q::Query::new(leaf(q::TextField::White, &first_name))
        .with_eligibility(q::Eligibility::GamesAndAnalysis);
    let other =
        q::Query::new(leaf(q::TextField::White, &first_name).or(leaf(q::TextField::Black, "a")))
            .with_eligibility(q::Eligibility::GamesAndAnalysis);
    let cases = [
        ("either_absent_free", absent, free.clone()),
        ("either_known_free", known.clone(), free.clone()),
        ("either_known_counted", known, counted.clone()),
        ("either_broad_free", broad.clone(), free.clone()),
        ("either_broad_counted", broad.clone(), counted.clone()),
        ("either_broad_next_counted", broad, next),
        ("single_guard", single, counted.clone()),
        ("different_needles_guard", other, counted.clone()),
        ("all_guard", all.clone(), counted),
        ("year_guard", all.with_sort(q::Sort::YearDescending), free),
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
        "export" => export(Path::new(&a[2]), Path::new(&a[3]), a[4].parse().unwrap()),
        "measure" => measure(
            Path::new(&a[2]),
            a[3].parse().unwrap(),
            a[4].parse().unwrap(),
        ),
        _ => panic!("expected build or measure"),
    }
}
