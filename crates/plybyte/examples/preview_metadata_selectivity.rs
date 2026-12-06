//! Compare real native secondary tables and complete ordered query results.
use plybyte::*;
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

struct HashWriter(Sha256);
impl Write for HashWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn text(field: Field, mode: TextMatch, value: &str) -> Filter {
    Filter::Text {
        field,
        mode,
        value: value.into(),
    }
}
fn measure(db: &NativeDatabase, c: &Cancel) -> Result<serde_json::Value> {
    let queries = [
        ("player", text(Field::EitherPlayer, TextMatch::Prefix, "a")),
        ("event", text(Field::Event, TextMatch::Prefix, "rated")),
        ("site", text(Field::Site, TextMatch::Exact, "lichess.org")),
        ("eco", text(Field::Eco, TextMatch::Prefix, "b")),
        (
            "year",
            Filter::Year {
                min: 2015,
                max: 2025,
            },
        ),
        (
            "elo",
            Filter::EloBoth {
                min: 1800,
                max: 2300,
            },
        ),
        ("result", Filter::Result(GameResult::WhiteWin)),
        (
            "and",
            Filter::And(vec![
                text(Field::EitherPlayer, TextMatch::Prefix, "a"),
                Filter::Year {
                    min: 2015,
                    max: 2025,
                },
            ]),
        ),
        (
            "or",
            Filter::Or(vec![
                text(Field::EitherPlayer, TextMatch::Prefix, "a"),
                Filter::Result(GameResult::Draw),
            ]),
        ),
        (
            "not",
            Filter::Not(Box::new(text(Field::Eco, TextMatch::Prefix, "b"))),
        ),
    ];
    let mut results = serde_json::Map::new();
    for (name, filter) in queries {
        let query = Query {
            filter,
            position: None,
            sort: Sort::Id,
        };
        let request = PageRequest {
            limit: 50,
            after: None,
            exact_total: true,
        };
        let mut samples = Vec::new();
        let mut expected = None;
        for _ in 0..3 {
            let start = Instant::now();
            let page = db.read(c, |s| s.page(&query, &request))?;
            samples.push(start.elapsed().as_secs_f64() * 1000.);
            let h = serde_json::to_vec(&(page.rows, page.exact_total))
                .map_err(|e| Error::Io(e.to_string()))?;
            let digest = format!("{:x}", Sha256::digest(h));
            if let Some(prior) = &expected {
                assert_eq!(prior, &digest);
            }
            expected = Some(digest);
        }
        let (count, membership) = db.read(c, |s| {
            let mut cursor = None;
            let mut count = 0u64;
            let mut hash = Sha256::new();
            loop {
                let page = s.page(
                    &query,
                    &PageRequest {
                        limit: 1000,
                        after: cursor,
                        exact_total: false,
                    },
                )?;
                for row in page.rows {
                    hash.update(row.header.id.0.to_be_bytes());
                    count += 1;
                }
                cursor = page.next;
                if cursor.is_none() {
                    break;
                }
            }
            let total = s.page(&query, &request)?.exact_total;
            assert_eq!(total, Some(count));
            Ok((count, format!("{:x}", hash.finalize())))
        })?;
        let explain = db.read(c, |s| s.explain(&query))?;
        results.insert(name.into(), serde_json::json!({"samples_ms":samples,"first_page_sha256":expected,"count":count,"membership_sha256":membership,"explain":explain}));
    }
    Ok(serde_json::Value::Object(results))
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    if a.len() != 4 {
        return Err("source.2cbh db compact-copy compact|metadata".into());
    }
    let c = Cancel::default();
    let db = NativeDatabase::create(
        Path::new(&a[1]),
        IndexOptions::COMPACT,
        NativeOptions {
            map_bytes: 8usize * 1024 * 1024 * 1024,
            max_read_age: Duration::from_secs(1800),
        },
    )?;
    let start = Instant::now();
    let import = plybyte::native_import::import_chessbase(
        &db,
        Path::new(&a[0]),
        records::RecordScope::GamesAndAnalysis,
        128,
        &c,
    )?;
    let import_ms = start.elapsed().as_secs_f64() * 1000.;
    let start = Instant::now();
    if a[3] == "metadata" {
        db.set_indexes(
            db.snapshot_id()?,
            IndexOptions {
                metadata: true,
                ..IndexOptions::COMPACT
            },
            &c,
        )?;
    } else if a[3] != "compact" {
        return Err("unknown index mode".into());
    }
    let build_ms = start.elapsed().as_secs_f64() * 1000.;
    let mut h = HashWriter(Sha256::new());
    let (count, table_bytes) = db.read(&c, |s| {
        s.export_records(&mut h)?;
        Ok((s.verify()?, s.table_bytes()?))
    })?;
    assert_eq!(count, import.committed as usize);
    let queries = measure(&db, &c)?;
    let compact_bytes = db.compact_copy(Path::new(&a[2]))?;
    db.close();
    println!(
        "{}",
        serde_json::json!({"complete":true,"records":count,"logical_sha256":format!("{:x}",h.0.finalize()),"table_bytes":table_bytes,"compacted_bytes":compact_bytes,"import_ms":import_ms,"build_ms":build_ms,"queries":queries})
    );
    Ok(())
}
