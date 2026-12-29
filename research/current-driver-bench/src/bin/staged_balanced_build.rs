//! Public-fixture construction experiment using only existing 0.3.0 APIs.
use chessdb::{
    query as q,
    read::{OpeningCount, OpeningRows, OpeningStatistics},
    text::TextMatch,
    MoveNumbering,
};
use plybyte::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};
struct Hash(Sha256);
impl Write for Hash {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn hash(db: &NativeDatabase, c: &Cancel) -> Result<String> {
    let mut h = Hash(Sha256::new());
    db.read(c, |s| s.export_records(&mut h))?;
    Ok(format!("{:x}", h.0.finalize()))
}
fn owned_size(p: &Path) -> u64 {
    let lock = match fs::metadata(format!("{}-lock", p.display())) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(e) => panic!("lock metadata: {e}"),
    };
    fs::metadata(p).unwrap().len() + lock
}
fn opts() -> NativeOptions {
    NativeOptions {
        max_read_age: Duration::from_secs(1800),
        ..Default::default()
    }
}
fn export(source: &Path, dest: &Path, expected: u64) -> Result<()> {
    let db = cbvault::bridge::Database::open(source).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut buf = cbvault::bridge::GameBuf::new();
    let mut out = BufWriter::new(File::create_new(dest).unwrap());
    let mut n = 0;
    for h in db.headers() {
        let id = h.unwrap().id;
        let t = db.game_pgn_with(id, &mut buf, true).unwrap();
        out.write_all(t.trim_end().as_bytes()).unwrap();
        out.write_all(b"\n\n").unwrap();
        n += 1;
    }
    out.flush().unwrap();
    assert_eq!(n, expected);
    Ok(())
}
fn projection(db: &NativeDatabase, c: &Cancel) -> Result<Value> {
    let all = q::Query::new(q::Expr::True).with_eligibility(q::Eligibility::GamesAndAnalysis);
    let games = q::Query::new(q::Expr::True);
    let name = |field| {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field,
            mode: TextMatch::Contains,
            value: "Player0000".into(),
        }))
    };
    let nameq = q::Query::new(name(q::TextField::White).or(name(q::TextField::Black)))
        .with_eligibility(q::Eligibility::GamesAndAnalysis);
    let b = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    }
    .board()?;
    let e4 = q::ExactPosition::from_board(&b);
    let exact = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(e4.clone())),
            q::Window::new(
                1,
                u16::MAX,
                1,
                MoveNumbering::Relative,
                q::VariationScope::Mainline,
            )
            .unwrap(),
        )
        .unwrap(),
    )));
    let req = q::PageRequest::new(20).unwrap().with_total();
    db.read(c, |s| {
        let mut results = Vec::new();
        for (label, query) in [
            ("all", all.clone()),
            ("year", all.with_sort(q::Sort::YearDescending)),
            ("name", nameq),
            ("e4", exact),
        ] {
            let page = s.shared_query_page(&query, &req)?;
            let ids = page.ids.iter().map(|i| GameId(i.0)).collect::<Vec<_>>();
            let headers = s.headers(&ids)?;
            let next = if let Some(cursor) = page.next {
                let p = s.shared_query_page(&query, &req.clone().after(cursor))?;
                let ids = p.ids.iter().map(|i| GameId(i.0)).collect::<Vec<_>>();
                Some(json!([
                    p.ids,
                    p.exact_total,
                    s.headers(&ids)?,
                    p.next.is_some()
                ]))
            } else {
                None
            };
            results.push(json!([label, page.ids, page.exact_total, headers, next]));
        }
        for (label, target) in [
            (
                "root",
                q::ExactPosition::from_board(&Start::Standard.board()?),
            ),
            ("e4", e4),
        ] {
            let n = s.opening_count(&games, &target)?;
            let stat = s.opening_statistics(&games, &target)?;
            let rows = s.opening_rows(&games, &target, &req)?;
            assert_eq!(n, stat.total);
            assert_eq!(rows.page.exact_total, Some(n));
            results.push(json!([
                label,
                n,
                stat.continuations
                    .iter()
                    .map(|(m, s)| (
                        m,
                        s.count,
                        s.white_wins,
                        s.black_wins,
                        s.draws,
                        s.both_lost,
                        s.unfinished,
                        s.unscored,
                        s.rating_sum,
                        s.rating_count
                    ))
                    .collect::<Vec<_>>(),
                rows.page.ids,
                rows.page.exact_total
            ]));
        }
        Ok(json!(results))
    })
}
fn build(mode: &str, source: &Path, path: &Path, compact: &Path, expected: u64) -> Result<()> {
    let c = Cancel::default();
    let staged = mode == "staged";
    assert!(staged || mode == "direct");
    let t = Instant::now();
    let db = NativeDatabase::create(
        path,
        if staged {
            ProfileOptions::COMPACT
        } else {
            ProfileOptions::BALANCED
        },
        opts(),
    )?;
    let create_ns = ns(t);
    let t = Instant::now();
    let r = db
        .import_pgn(BufReader::new(File::open(source).unwrap()), 256, &c)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let import_ns = ns(t);
    assert_eq!(r.committed, expected);
    let imported_bytes = owned_size(path);
    let t = Instant::now();
    if staged {
        db.set_profile(r.snapshot, ProfileOptions::BALANCED, &c)?;
    }
    let index_ns = ns(t);
    let before_compact_bytes = owned_size(path);
    let t = Instant::now();
    assert_eq!(db.read(&c, |s| s.verify())? as u64, expected);
    let verify_ns = ns(t);
    let logical = hash(&db, &c)?;
    let query = projection(&db, &c)?;
    let t = Instant::now();
    db.compact_copy(compact)?;
    let compact_ns = ns(t);
    let compact_copy_bytes = owned_size(compact);
    db.close();
    let t = Instant::now();
    let reopened = NativeDatabase::open_read_only(compact, opts())?;
    assert_eq!(reopened.profile()?, ProfileOptions::BALANCED);
    assert_eq!(hash(&reopened, &c)?, logical);
    assert_eq!(projection(&reopened, &c)?, query);
    let reopen_verify_ns = ns(t);
    reopened.close();
    let compact_bytes = owned_size(compact);
    let peak_scratch_bytes = before_compact_bytes + compact_copy_bytes.max(compact_bytes);
    println!(
        "{}",
        json!({"mode":mode,"records":expected,"create_ns":create_ns,"import_ns":import_ns,"index_ns":index_ns,"verify_ns":verify_ns,"compact_ns":compact_ns,"reopen_verify_ns":reopen_verify_ns,"imported_bytes":imported_bytes,"before_compact_bytes":before_compact_bytes,"compact_bytes":compact_bytes,"peak_scratch_bytes":peak_scratch_bytes,"logical_sha256":logical,"query_sha256":format!("{:x}",Sha256::digest(serde_json::to_vec(&query).unwrap())),"query_outputs":query})
    );
    Ok(())
}
fn rollback(source: &Path, path: &Path, expected: u64) -> Result<()> {
    let c = Cancel::default();
    let db = NativeDatabase::create(path, ProfileOptions::COMPACT, opts())?;
    let r = db
        .import_pgn(BufReader::new(File::open(source).unwrap()), 256, &c)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    assert_eq!(r.committed, expected);
    let logical = hash(&db, &c)?;
    let early = Cancel::default();
    early.cancel();
    assert!(matches!(
        db.set_profile(r.snapshot, ProfileOptions::BALANCED, &early),
        Err(Error::Cancelled)
    ));
    let delayed = Cancel::with_deadline(Instant::now() + Duration::from_millis(5));
    assert!(matches!(
        db.set_profile(r.snapshot, ProfileOptions::BALANCED, &delayed),
        Err(Error::Cancelled)
    ));
    assert_eq!(db.snapshot_id()?, r.snapshot);
    assert_eq!(db.profile()?, ProfileOptions::COMPACT);
    assert_eq!(hash(&db, &c)?, logical);
    assert_eq!(db.read(&c, |s| s.verify())? as u64, expected);
    db.close();
    let db = NativeDatabase::open(path, opts())?;
    assert_eq!(db.snapshot_id()?, r.snapshot);
    assert_eq!(db.profile()?, ProfileOptions::COMPACT);
    let sid = db.set_profile(r.snapshot, ProfileOptions::BALANCED, &c)?;
    assert_ne!(sid, r.snapshot);
    assert_eq!(hash(&db, &c)?, logical);
    assert_eq!(db.read(&c, |s| s.verify())? as u64, expected);
    db.close();
    println!(
        "{}",
        json!({"cancel_before":true,"cancel_during":true,"reopen_rollback":true,"retry_verified":true,"logical_sha256":logical})
    );
    Ok(())
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    match a[1].as_str() {
        "export" => export(Path::new(&a[2]), Path::new(&a[3]), a[4].parse().unwrap()),
        "rollback" => rollback(Path::new(&a[2]), Path::new(&a[3]), a[4].parse().unwrap()),
        "direct" | "staged" => build(
            &a[1],
            Path::new(&a[2]),
            Path::new(&a[3]),
            Path::new(&a[4]),
            a[5].parse().unwrap(),
        ),
        _ => panic!("unknown mode"),
    }
}
