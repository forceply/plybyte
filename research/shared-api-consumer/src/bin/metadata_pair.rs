//! Native shared-query consumer: complete memberships, sorted pages and
//! exact totals over the same public source, with verified source ID mapping.
use cbvault::bridge::Database;
use cbvault::query::native_expression::{contracts as cq, MetadataSession};
use plybyte::{native_query as q, Cancel, IndexOptions, NativeDatabase, NativeOptions};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};
fn text(
    field: q::TextField,
    value: &str,
    mode: plybyte::metadata::TextMatch,
) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field,
        mode,
        value: value.into(),
    }))
}
fn number(field: q::NumberField, min: Option<u32>, max: Option<u32>) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
        field,
        min,
        max,
    }))
}
fn missing(field: q::Field) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Missing(field)))
}
fn main() {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(a.len(), 2, "source.2cbh native.pb");
    let source = Path::new(&a[0]);
    let cb = Database::open(source).unwrap();
    let session = MetadataSession::new(&cb).unwrap();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        Path::new(&a[1]),
        IndexOptions::PERSONAL,
        NativeOptions {
            map_bytes: 8usize * 1024 * 1024 * 1024,
            max_read_age: Duration::from_secs(1800),
        },
    )
    .unwrap();
    let import = plybyte::native_import::import_chessbase(
        &db,
        source,
        plybyte::records::RecordScope::Games,
        128,
        &c,
    )
    .unwrap();
    assert_eq!(import.committed, cb.game_count().unwrap());
    let map = db
        .read(&c, |s| {
            let mut map = BTreeMap::new();
            s.visit(|r| {
                assert_eq!(r.attributes.kind, plybyte::records::RecordKind::Game);
                let id = r.game.header.id;
                let src = r
                    .attributes
                    .source_record
                    .expect("verified source identity");
                assert!(map.insert(id.0, src.0).is_none());
                Ok(())
            })?;
            Ok(map)
        })
        .unwrap();
    assert_eq!(map.len() as u64, import.committed);
    assert!(map
        .values()
        .copied()
        .collect::<Vec<_>>()
        .windows(2)
        .all(|p| p[0] < p[1]));
    let t = plybyte::metadata::TextMatch::Contains;
    let event = text(q::TextField::Event, "rated", t);
    let site = text(q::TextField::Site, "lichess", t);
    let missing_rating = missing(q::Field::Number(q::NumberField::WhiteElo));
    let year = number(q::NumberField::Year, Some(2015), Some(2026));
    let rating = number(q::NumberField::WhiteElo, Some(1800), Some(2300));
    let eco = text(q::TextField::Eco, "B", plybyte::metadata::TextMatch::Prefix);
    let cases = [
        ("all", q::Expr::True, q::Sort::Id),
        ("event", event.clone(), q::Sort::Id),
        ("site", site.clone(), q::Sort::Id),
        ("event-site-or", event.clone().or(site.clone()), q::Sort::Id),
        (
            "nested",
            year.clone()
                .and(rating.clone().or(missing_rating.clone()))
                .and(eco.clone().negate()),
            q::Sort::Id,
        ),
        ("missing-rating", missing_rating, q::Sort::Id),
        (
            "missing-site",
            missing(q::Field::Text(q::TextField::Site)),
            q::Sort::Id,
        ),
        (
            "player",
            text(
                q::TextField::White,
                "a",
                plybyte::metadata::TextMatch::Prefix,
            ),
            q::Sort::Id,
        ),
        ("year-sort", year, q::Sort::YearDescending),
        ("rating-sort", rating, q::Sort::WhiteEloDescending),
        ("eco", eco, q::Sort::Id),
    ];
    let mut reports = serde_json::Map::new();
    for (name, expr, sort) in cases {
        let query = q::Query::new(expr).with_sort(sort);
        // Compile-time nominal identity, no translation or serialization.
        let common: &cq::Query = &query;
        let first = q::PageRequest::new(50).unwrap().with_total();
        let mut times_cb = Vec::new();
        let mut times_pb = Vec::new();
        for round in 0..3 {
            let mut cb_first = None;
            let mut pb_first = None;
            for cb_arm in if round % 2 == 0 {
                [true, false]
            } else {
                [false, true]
            } {
                let start = Instant::now();
                if cb_arm {
                    let p = session
                        .page(common, &first, q::Cancellation::default())
                        .unwrap();
                    times_cb.push(start.elapsed().as_secs_f64() * 1000.);
                    cb_first = Some(p);
                } else {
                    let p = db
                        .read(&c, |s| s.shared_metadata_page(&query, &first))
                        .unwrap();
                    times_pb.push(start.elapsed().as_secs_f64() * 1000.);
                    pb_first = Some(p);
                }
            }
            let (a, b) = (cb_first.unwrap(), pb_first.unwrap());
            assert_eq!(a.exact_total, b.exact_total, "{name} first-page total");
            assert_eq!(
                a.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
                b.ids.iter().map(|id| map[&id.0]).collect::<Vec<_>>(),
                "{name} first-page order"
            );
        }
        let mut expected = Vec::new();
        let mut request = q::PageRequest::new(1000).unwrap().with_total();
        let mut count = None;
        loop {
            let p = session
                .page(common, &request, q::Cancellation::default())
                .unwrap();
            if count.is_none() {
                count = p.exact_total;
            }
            expected.extend(p.ids.into_iter().map(|id| id.0));
            let Some(cursor) = p.next else {
                break;
            };
            request = q::PageRequest::new(1000).unwrap().after(cursor);
        }
        assert_eq!(count, Some(expected.len() as u64));
        let actual = db
            .read(&c, |s| {
                let mut request = q::PageRequest::new(1000).unwrap().with_total();
                let mut ids = Vec::new();
                let mut total = None;
                loop {
                    let p = s.shared_metadata_page(&query, &request)?;
                    if total.is_none() {
                        total = p.exact_total;
                    }
                    ids.extend(p.ids.into_iter().map(|id| map[&id.0]));
                    let Some(cursor) = p.next else {
                        break;
                    };
                    request = q::PageRequest::new(1000).unwrap().after(cursor);
                }
                assert_eq!(total, Some(ids.len() as u64));
                Ok(ids)
            })
            .unwrap();
        assert_eq!(actual, expected, "{name} complete ordered membership");
        let mut hash = Sha256::new();
        for id in &actual {
            hash.update(id.to_be_bytes());
        }
        reports.insert(name.into(),serde_json::json!({"count":actual.len(),"membership_sha256":format!("{:x}",hash.finalize()),"cbvault_first_page_ms":times_cb,"plybyte_first_page_ms":times_pb}));
    }
    assert_eq!(
        db.read(&c, |s| s.verify()).unwrap() as u64,
        import.committed
    );
    db.close();
    println!(
        "{}",
        serde_json::json!({"complete":true,"records":import.committed,"queries":reports})
    );
}
