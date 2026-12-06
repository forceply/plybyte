//! Physical developer-preview comparison using the public API, not a laboratory engine.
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
fn report(db: &NativeDatabase, compact: &Path, c: &Cancel) -> Result<serde_json::Value> {
    let t = Instant::now();
    let mut hash = HashWriter(Sha256::new());
    let (records, tables) = db.read(c, |s| {
        s.export_records(&mut hash)?;
        Ok((s.count()?, s.table_bytes()?))
    })?;
    let export_ms = t.elapsed().as_millis();
    let logical = format!("{:x}", hash.0.finalize());
    let t = Instant::now();
    let compacted = db.compact_copy(compact)?;
    let compact_ms = t.elapsed().as_millis();
    let q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    };
    let metadata = Query {
        filter: Filter::Text {
            field: Field::EitherPlayer,
            mode: TextMatch::Prefix,
            value: "A".into(),
        },
        position: None,
        sort: Sort::Id,
    };
    let f = advanced::FragmentQuery {
        look_for: advanced::parse_fragment("Pd4")?,
        ..Default::default()
    };
    let p = PageRequest {
        limit: 25,
        after: None,
        exact_total: true,
    };
    let mut results = serde_json::Map::new();
    for repeat in 0..3 {
        let t = Instant::now();
        let a = db.read(c, |s| s.page(&q, &p))?;
        let exact_ms = t.elapsed().as_secs_f64() * 1000.;
        let t = Instant::now();
        let b = db.read(c, |s| s.aggregate(&q))?;
        let aggregate_ms = t.elapsed().as_secs_f64() * 1000.;
        let t = Instant::now();
        let m = db.read(c, |s| s.page(&metadata, &p))?;
        let metadata_ms = t.elapsed().as_secs_f64() * 1000.;
        let t = Instant::now();
        let g = db.read(c, |s| {
            s.fragment_page(
                &f,
                &Filter::All,
                &advanced::Criteria::default(),
                Occurrences::FirstPerGame,
                &p,
            )
        })?;
        let fragment_ms = t.elapsed().as_secs_f64() * 1000.;
        // Exclude source-local generation cursors from cross-preset comparison.
        let semantic = serde_json::json!({"exact":[a.rows,a.exact_total],"opening":b.into_iter().collect::<Vec<_>>(),"metadata":[m.rows,m.exact_total],"fragment":[g.rows,g.exact_total]});
        let digest = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&semantic).map_err(|e| Error::Io(e.to_string()))?)
        );
        results.insert(repeat.to_string(),serde_json::json!({"exact_ms":exact_ms,"aggregate_ms":aggregate_ms,"metadata_ms":metadata_ms,"fragment_ms":fragment_ms,"query_sha256":digest}));
    }
    Ok(
        serde_json::json!({"records":records,"logical_sha256":logical,"table_bytes":tables,"allocated_bytes":db.allocated_bytes(),"compacted_bytes":compacted,"export_ms":export_ms,"compact_ms":compact_ms,"queries":results}),
    )
}
fn opening_starts() -> std::result::Result<Vec<Start>, Box<dyn std::error::Error>> {
    use gigachess::{san::san_to_move, Board};
    let initial = Board::startpos();
    let mut starts = vec![Start::Standard];
    for mv in initial.legal_moves() {
        let mut b = initial;
        b.play(mv).map_err(|_| "legal first move")?;
        starts.push(Start::Board96(
            b.to_board96()
                .map_err(|e| format!("opening fixture Board96: {e:?}"))?
                .to_vec(),
        ));
    }
    for san in ["e4", "d4", "c4", "Nf3"] {
        let mut b = initial;
        let mv = san_to_move(&b, san).ok_or("registered opening move")?;
        b.play(mv).map_err(|_| "legal opening move")?;
        for mv in b.legal_moves() {
            let mut reply = b;
            reply.play(mv).map_err(|_| "legal reply")?;
            starts.push(Start::Board96(
                reply
                    .to_board96()
                    .map_err(|e| format!("opening fixture Board96: {e:?}"))?
                    .to_vec(),
            ));
        }
    }
    assert_eq!(starts.len(), 101);
    for start in &starts {
        start.board()?;
    }
    Ok(starts)
}

// Time only configuration, not seed restoration or verification. The
// full-rebuild control uses the same source and exact cache codec.
fn adaptive_report(db: &NativeDatabase, starts: &[Start], c: &Cancel) -> Result<serde_json::Value> {
    let mut rows = serde_json::Map::new();
    for (label, initial, desired) in [
        ("retain", &starts[..81], &starts[..81]),
        ("drop", starts, &starts[..81]),
        ("add", &starts[..81], starts),
        ("replace", &starts[..81], &starts[20..]),
    ] {
        let mut samples = Vec::new();
        for repeat in 0..3 {
            let mut pair = serde_json::Map::new();
            let mut expected = None;
            for reuse in if repeat % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                db.configure_opening_cache(db.snapshot_id()?, initial, c)?;
                let start = Instant::now();
                let sid = db.snapshot_id()?;
                if reuse {
                    db.update_opening_cache_selection(sid, desired, c)?;
                } else {
                    db.configure_opening_cache(sid, desired, c)?;
                }
                let elapsed = start.elapsed().as_secs_f64() * 1000.;
                let (digest, table_bytes) = db.read(c, |s| {
                    assert_eq!(s.opening_cache_count()?, desired.len());
                    let mut hash = Sha256::new();
                    for position in desired {
                        for scope in [Scope::Mainline, Scope::AllVariations] {
                            for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                                let q = Query {
                                    filter: Filter::All,
                                    position: Some(PositionQuery {
                                        position: Position::Exact(position.clone()),
                                        scope,
                                        occurrences,
                                    }),
                                    sort: Sort::Id,
                                };
                                assert_eq!(s.explain(&q)?["independent_opening_cache"], true);
                                let stats = s.aggregate(&q)?.into_iter().collect::<Vec<_>>();
                                hash.update(
                                    serde_json::to_vec(&stats)
                                        .map_err(|e| Error::Io(e.to_string()))?,
                                );
                            }
                        }
                    }
                    Ok((format!("{:x}", hash.finalize()), s.table_bytes()?))
                })?;
                if let Some(prior) = &expected {
                    assert_eq!(prior, &digest);
                }
                expected = Some(digest.clone());
                pair.insert(if reuse { "reuse" } else { "rebuild" }.into(),
                    serde_json::json!({"elapsed_ms":elapsed,"query_sha256":digest,"table_bytes":table_bytes}));
            }
            samples.push(serde_json::Value::Object(pair));
        }
        rows.insert(label.into(),serde_json::json!({"initial_keys":initial.len(),"desired_keys":desired.len(),"samples":samples}));
    }
    let records = db.read(c, |s| s.verify())?;
    Ok(serde_json::json!({"complete":true,"records":records,"cases":rows}))
}

fn exploration_starts() -> std::result::Result<Vec<Start>, Box<dyn std::error::Error>> {
    use gigachess::{san::san_to_move, Board};
    let mut starts = vec![Start::Standard];
    for line in [
        "e4 e5 Nf3 Nc6 Bb5 a6",
        "e4 c5 Nf3 d6 d4 cxd4",
        "d4 d5 c4 e6 Nc3 Nf6",
        "c4 e5 Nc3 Nf6 g3 d5",
    ] {
        let mut board = Board::startpos();
        for san in line.split_whitespace() {
            let mv = san_to_move(&board, san).ok_or("opening trace move")?;
            board.play(mv).map_err(|_| "opening trace legality")?;
            starts.push(Start::Board96(
                board
                    .to_board96()
                    .map_err(|e| format!("opening trace Board96: {e:?}"))?
                    .to_vec(),
            ));
        }
    }
    Ok(starts)
}
fn frequency_report(db: &NativeDatabase, trace: &[Start], c: &Cancel) -> Result<serde_json::Value> {
    let explicit = opening_starts().map_err(|e| Error::Io(e.to_string()))?;
    let policy = OpeningCachePolicy {
        max_ply: 12,
        max_positions: 1024,
        max_payload_bytes: 2 * 1024 * 1024,
    };
    let mut arms = serde_json::Map::new();
    let mut reference = None;
    for name in ["fallback", "explicit101", "frequent"] {
        let t = Instant::now();
        let mut payload_bytes = None;
        if name == "explicit101" {
            db.configure_opening_cache(db.snapshot_id()?, &explicit, c)?;
        } else if name == "frequent" {
            let built = db.configure_frequent_opening_cache(db.snapshot_id()?, policy, c)?;
            assert!(built.payload_bytes <= policy.max_payload_bytes);
            assert!(built.positions <= policy.max_positions);
            payload_bytes = Some(built.payload_bytes);
        }
        let configure_ms = t.elapsed().as_secs_f64() * 1000.;
        let mut hashes = Vec::new();
        let mut rows = Vec::new();
        for (i, position) in trace.iter().enumerate() {
            for scope in [Scope::Mainline, Scope::AllVariations] {
                for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                    let q = Query {
                        filter: Filter::All,
                        position: Some(PositionQuery {
                            position: Position::Exact(position.clone()),
                            scope,
                            occurrences,
                        }),
                        sort: Sort::Id,
                    };
                    let mut times = Vec::new();
                    let mut hash = String::new();
                    for _ in 0..3 {
                        let t = Instant::now();
                        let stats = db.read(c, |s| s.aggregate(&q))?;
                        times.push(t.elapsed().as_secs_f64() * 1000.);
                        let digest = format!(
                            "{:x}",
                            Sha256::digest(
                                serde_json::to_vec(&stats.into_iter().collect::<Vec<_>>())
                                    .map_err(|e| Error::Io(e.to_string()))?
                            )
                        );
                        if !hash.is_empty() {
                            assert_eq!(hash, digest);
                        }
                        hash = digest;
                    }
                    let cached = db.read(c, |s| s.explain(&q))?["independent_opening_cache"]
                        .as_bool()
                        .unwrap_or(false);
                    rows.push(serde_json::json!({"trace_position":i,"scope":scope,"occurrences":occurrences,"cached":cached,"samples_ms":times,"query_sha256":hash}));
                    hashes.push(hash);
                }
            }
        }
        if let Some(expected) = &reference {
            assert_eq!(expected, &hashes);
        } else {
            reference = Some(hashes);
        }
        let (positions, table_bytes) =
            db.read(c, |s| Ok((s.opening_cache_count()?, s.table_bytes()?)))?;
        arms.insert(name.into(),serde_json::json!({"configure_ms":configure_ms,"positions":positions,"payload_bytes":payload_bytes,"table_bytes":table_bytes,"queries":rows}));
    }
    Ok(
        serde_json::json!({"complete":true,"records":db.read(c,|s|s.verify())?,"max_ply":policy.max_ply,"max_positions":policy.max_positions,"max_payload_bytes":policy.max_payload_bytes,"arms":arms}),
    )
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    if a.len() != 5 {
        return Err("source.2cbh database compact-copy preset fresh|transition".into());
    }
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let source = Path::new(&a[0]);
    let path = Path::new(&a[1]);
    let compact = Path::new(&a[2]);
    let indexes = match a[3].to_str() {
        Some("compact" | "opening" | "adaptive" | "frequency") => IndexOptions::COMPACT,
        Some("metadata") => IndexOptions {
            metadata: true,
            ..IndexOptions::COMPACT
        },
        Some("summaries") => IndexOptions {
            advanced_search: true,
            ..IndexOptions::COMPACT
        },
        Some("personal") => IndexOptions::PERSONAL,
        Some("reference") => IndexOptions::REFERENCE,
        _ => return Err("preset".into()),
    };
    let opts = NativeOptions {
        map_bytes: 32usize * 1024 * 1024 * 1024,
        max_read_age: Duration::from_secs(1800),
    };
    let c = Cancel::default();
    let t = Instant::now();
    let db = if a[4] == "fresh" {
        let db = NativeDatabase::create(path, indexes, opts)?;
        let r = plybyte::native_import::import_chessbase(
            &db,
            source,
            records::RecordScope::GamesAndAnalysis,
            128,
            &c,
        )?;
        eprintln!("durably imported {} records", r.committed);
        db
    } else if a[4] == "transition" {
        let db = NativeDatabase::open(path, opts)?;
        db.set_indexes(db.snapshot_id()?, indexes, &c)?;
        db
    } else {
        return Err("mode".into());
    };
    let index_or_import_ms = t.elapsed().as_millis();
    if a[3] == "frequency" {
        let result = frequency_report(&db, &exploration_starts()?, &c)?;
        db.close();
        println!("{result}");
        return Ok(());
    }
    if a[3] == "adaptive" {
        let result = adaptive_report(&db, &opening_starts()?, &c)?;
        db.close();
        println!("{result}");
        return Ok(());
    }
    let cache_started = Instant::now();
    let starts = if a[3] == "opening" {
        opening_starts()?
    } else {
        Vec::new()
    };
    if !starts.is_empty() {
        let sid = db.snapshot_id()?;
        db.configure_opening_cache(sid, &starts, &c)?;
        assert_eq!(db.read(&c, |s| s.opening_cache_count())?, starts.len());
    }
    let opening_build_ms = if starts.is_empty() {
        0
    } else {
        cache_started.elapsed().as_millis()
    };
    let build_ms = index_or_import_ms + opening_build_ms;
    let result = report(&db, compact, &c)?;
    let writable_file_bytes = std::fs::metadata(path)?.len();
    db.close();
    println!(
        "{}",
        serde_json::json!({"preset":a[3].to_string_lossy(),"mode":a[4].to_string_lossy(),"build_ms":build_ms,"index_or_import_ms":index_or_import_ms,"opening_build_ms":opening_build_ms,"opening_positions":starts.len(),"writable_file_bytes":writable_file_bytes,"measurement":result})
    );
    Ok(())
}
