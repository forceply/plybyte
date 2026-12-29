//! Process-isolated real-corpus comparison. Native ChessDB methods only;
//! no foreign implementation code and no speculative timings.
use chessdb::{
    metadata::{PlayerSide, RatingKind},
    query::{self as q, QueryPages},
    read::{
        Database, OpeningCount, OpeningRows, OpeningStatistics, PreparedOpening,
        PreparedOpeningExplorer, RecordRead, SearchCount,
    },
    record::{records::PlayableRecord, Cancel, GameId, Start},
    MoveNumbering,
};
use pgnvault_core::{policy::NullMovePolicy, replay::ReplayConfig, writer::CanonicalWriterConfig};
use pgnvault_driver::{
    disk_index::{build_disk_index, DiskIndexConfig, DiskIndexedPgnDatabase},
    interchange::{read_pgn_games, write_pgn_game, PgnInterchangeConfig},
    PgnDatabase,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    hint::black_box,
    io::{BufReader, BufWriter, Write},
    path::Path,
    time::Instant,
};
#[cfg(feature = "cbvault-current")]
#[path = "../../crates/plybyte-cli/src/cbvault_import.rs"]
mod cbvault_import;
const ROOT: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos().try_into().unwrap()
}
fn exact(fen: &str) -> q::ExactPosition {
    q::ExactPosition::from_board(
        &Start::Fen {
            fen: fen.into(),
            chess960: false,
        }
        .board()
        .unwrap(),
    )
}
fn position(fen: &str) -> q::Query {
    q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(exact(fen))),
            q::Window::new(1, 65535, 1, MoveNumbering::Fen, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )))
}
fn elo() -> q::Query {
    q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Rating {
            side: PlayerSide::White,
            kind: RatingKind::ELO,
            min: Some(2500),
            max: None,
        },
    )))
}
fn named(term: &str) -> q::Query {
    let side = |field| {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field,
            mode: chessdb::text::TextMatch::Contains,
            value: term.into(),
        }))
    };
    q::Query::new(side(q::TextField::White).or(side(q::TextField::Black)))
}
fn mainline_hash(h: &mut Sha256, g: &chessdb::record::Game) {
    h.update(g.start.board().unwrap().to_board96().unwrap());
    h.update((g.line.moves.len() as u64).to_le_bytes());
    for n in &g.line.moves {
        h.update(n.word.to_le_bytes());
    }
}
fn file_bytes(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).unwrap().len();
    }
    fs::read_dir(path)
        .unwrap()
        .map(|e| file_bytes(&e.unwrap().path()))
        .sum()
}
#[cfg(any(feature = "legacy-cbvault", feature = "cbvault-current"))]
fn cs_family_bytes(path: &Path) -> u64 {
    // All source family files in its directory, including annotations and
    // auxiliary indexes; no package overhead or unrelated files.
    let base = path.file_stem().unwrap().to_string_lossy();
    let parent = path.parent().unwrap();
    let modern = path.extension().and_then(|v| v.to_str()) == Some("2cbh");
    fs::read_dir(parent)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file() && e.path().file_stem().is_some_and(|s| s == base.as_ref()))
        .filter(|e| {
            let path = e.path();
            let ext = path.extension().and_then(|v| v.to_str()).unwrap_or("");
            let modern_ext = ext.starts_with('2') || ext.ends_with('2');
            // The public archive contains both format families in the same
            // directory. Count their files separately; shared .ini belongs
            // to the classic family, so it is not double counted.
            modern_ext == modern
        })
        .map(|e| e.metadata().unwrap().len())
        .sum()
}
fn sample<T: PartialEq + std::fmt::Debug>(
    repeats: usize,
    mut run: impl FnMut() -> T,
) -> (T, Vec<u64>, u64) {
    // First query on a newly opened handle; OS page cache is uncontrolled.
    let t = Instant::now();
    let expected = run();
    let first = ns(t);
    let mut raw = Vec::with_capacity(repeats);
    for _ in 0..repeats {
        let t = Instant::now();
        let out = black_box(run());
        raw.push(ns(t));
        assert_eq!(out, expected, "same-arm repeat mismatch");
    }
    (expected, raw, first)
}
fn run<D, P>(db: &D, expected: u64, repeats: usize) -> Value
where
    D: Database,
    P: PreparedOpening + Send + Sync + 'static,
    for<'a> D::Session<'a>: QueryPages
        + SearchCount
        + OpeningStatistics
        + OpeningRows
        + OpeningCount
        + RecordRead
        + PreparedOpeningExplorer<Prepared = P>,
{
    let c = Cancel::default();
    let all = q::Query::new(q::Expr::True);
    // Establish source-local identities in canonical record order. Never assume
    // a CBH/2CBH/PGN/SI4 physical slot offset or compare native IDs directly.
    eprintln!("phase=query-catalogue records={expected}");
    let first_start = Instant::now();
    let first_page = db
        .read(&c, |s| {
            QueryPages::page(
                s,
                &all,
                &q::PageRequest::new(25).unwrap().with_total(),
                q::Cancellation::default(),
            )
        })
        .unwrap();
    let first_ready_query_ns = ns(first_start);
    assert_eq!(first_page.exact_total, Some(expected));
    let catalogue_start = Instant::now();
    let ids: Vec<GameId> = db
        .read(&c, |s| {
            let n = s.query_count(&all)?;
            assert_eq!(n, expected);
            let mut ids = Vec::new();
            let mut req = q::PageRequest::new(1000).unwrap();
            loop {
                let p = QueryPages::page(s, &all, &req, q::Cancellation::default())?;
                ids.extend(p.ids);
                match p.next {
                    Some(x) => req = q::PageRequest::new(1000).unwrap().after(x),
                    None => break,
                }
            }
            assert_eq!(ids.len() as u64, n);
            assert!(ids.windows(2).all(|w| w[0] < w[1]));
            Ok(ids)
        })
        .unwrap();
    let catalogue_ns = ns(catalogue_start);
    let ordinal = |id: GameId| ids.binary_search(&id).unwrap() as u64 + 1;
    let req = q::PageRequest::new(25).unwrap().with_total();
    let mut query_results = serde_json::Map::new();
    let (count, samples, first) = sample(repeats, || db.read(&c, |s| s.query_count(&all)).unwrap());
    assert_eq!(count, expected);
    query_results.insert(
        "all_count_only".into(),
        json!({"output":count,"first_after_catalogue_ns":first,"samples_ns":samples}),
    );
    let (page, samples, first) = sample(repeats, || {
        db.read(&c, |s| {
            QueryPages::page(
                s,
                &all,
                &q::PageRequest::new(25).unwrap(),
                q::Cancellation::default(),
            )
            .map(|p| p.ids)
        })
        .unwrap()
    });
    assert_eq!(page, first_page.ids);
    query_results.insert("all_free_page".into(),json!({"output":page.into_iter().map(ordinal).collect::<Vec<_>>(),"first_after_catalogue_ns":first,"samples_ns":samples}));
    let first_cursor = db
        .read(&c, |s| {
            QueryPages::page(s, &all, &req, q::Cancellation::default())
        })
        .unwrap()
        .next;
    if let Some(cursor) = first_cursor {
        let right = q::PageRequest::new(25).unwrap().after(cursor).with_total();
        let (next, samples, first) = sample(repeats, || {
            db.read(&c, |s| {
                QueryPages::page(s, &all, &right, q::Cancellation::default())
                    .map(|p| (p.exact_total, p.ids))
            })
            .unwrap()
        });
        query_results.insert("all_second_counted".into(),json!({"output":[next.0,next.1.into_iter().map(ordinal).collect::<Vec<_>>()],"first_after_catalogue_ns":first,"samples_ns":samples}));
    }
    let sampled = (0..32)
        .map(|i| ids[(i * (ids.len() - 1)) / 31])
        .collect::<Vec<_>>();
    let (sampled_digest, samples, first) = sample(repeats, || {
        db.read(&c, |s| {
            let mut h = Sha256::new();
            let mut scratch = Default::default();
            for id in &sampled {
                let r = s.read_record(*id, &mut scratch)?.record;
                mainline_hash(&mut h, &r.game);
            }
            Ok(format!("{:x}", h.finalize()))
        })
        .unwrap()
    });
    query_results.insert(
        "random_game_read_32_spread".into(),
        json!({"output":sampled_digest,"first_after_catalogue_ns":first,"samples_ns":samples}),
    );

    for (label, q) in [
        ("all", all.clone()),
        ("white_elo_2500", elo()),
        ("root", position(ROOT)),
        ("e4", position(E4)),
        ("named_known_contains", named("smith")),
        (
            "named_absent_contains",
            named("__forceply_absent_bench_20261229__"),
        ),
        (
            "white_elo_2500_and_e4",
            q::Query::new(
                elo()
                    .expression()
                    .clone()
                    .and(position(E4).expression().clone()),
            ),
        ),
    ] {
        let (out, samples, first) = sample(repeats, || {
            db.read(&c, |s| {
                let p = QueryPages::page(s, &q, &req, q::Cancellation::default())?;
                Ok((p.exact_total.unwrap(), p.ids))
            })
            .unwrap()
        });
        assert!(out.0 <= expected);
        query_results.insert(
            label.into(),
            json!({
                "output":[out.0,out.1.into_iter().map(ordinal).collect::<Vec<_>>()],
                "first_after_catalogue_ns":first,"samples_ns":samples
            }),
        );
    }
    eprintln!("phase=opening-query");
    for (label, target) in [("opening_root", exact(ROOT)), ("opening_e4", exact(E4))] {
        let (out, samples, first) = sample(repeats, || {
            db.read(&c, |s| {
                let n = s.opening_count(&all, &target)?;
                let stat = s.opening_statistics(&all, &target)?;
                let rows = s.opening_rows(&all, &target, &req)?;
                assert_eq!(n, stat.total);
                assert_eq!(rows.page.exact_total, Some(n));
                Ok((n, stat.continuations, rows.page.ids))
            })
            .unwrap()
        });
        let (ordinary_count, ordinary_stats, ordinary_ids) = out;
        let ordinary = json!([
            ordinary_count,
            ordinary_stats
                .iter()
                .map(|(m, a)| (*m, a.count))
                .collect::<Vec<_>>(),
            ordinary_ids.into_iter().map(ordinal).collect::<Vec<_>>()
        ]);
        query_results.insert(
            label.into(),
            json!({"output":ordinary,"first_after_catalogue_ns":first,"samples_ns":samples}),
        );
        let t = Instant::now();
        let prepared = match db.read(&c, |s| s.prepare_opening(&all, &target, Default::default())) {
            Ok(p) => p,
            Err(e)
                if chessdb::read::ClassifiedError::kind(&e)
                    == chessdb::read::ErrorKind::ResourceLimit =>
            {
                eprintln!("phase=prepared-opening-resource-limit {label}");
                query_results.insert(format!("{label}_prepared"),json!({"status":"resource-limit","preparation_ns":ns(t),"limits":{"retained_bytes":64*1024*1024,"working_bytes":128*1024*1024,"matches":16_000_000}}));
                continue;
            }
            Err(e) => panic!("unexpected prepared opening error {label}: {e:?}"),
        };
        let prep_ns = ns(t);
        let (out, samples, first) = sample(repeats, || {
            db.read(&c, |s| {
                let n = s.prepared_opening_count(&prepared)?;
                let stat = s.prepared_opening_statistics(&prepared)?;
                let rows = s.prepared_opening_rows(&prepared, &all, &target, &req)?;
                assert_eq!(n, stat.total);
                assert_eq!(rows.page.exact_total, Some(n));
                Ok((n, stat.continuations, rows.page.ids))
            })
            .unwrap()
        });
        assert_eq!(
            ordinary_stats, out.1,
            "ordinary/prepared full aggregate mismatch"
        );
        let prepared_output = json!([
            out.0,
            out.1.iter().map(|(m, a)| (*m, a.count)).collect::<Vec<_>>(),
            out.2.into_iter().map(ordinal).collect::<Vec<_>>()
        ]);
        assert_eq!(
            ordinary, prepared_output,
            "ordinary/prepared opening mismatch"
        );
        query_results.insert(format!("{label}_prepared"),json!({
            "output":prepared_output,"first_after_preparation_ns":first,
            "preparation_ns":prep_ns,"retained_bytes":prepared.retained_bytes(),"samples_ns":samples
        }));
    }
    // Full zero-sampling starting position + exact mainline moves digest.
    // This deliberately does NOT claim identical annotations or metadata
    // between formats. Read/write time below is record materialization, not
    // raw source-byte scan; it includes full owned record decode.
    eprintln!("phase=complete-decode");
    let mut h = Sha256::new();
    let t = Instant::now();
    let plies = db
        .read(&c, |s| {
            let mut p = 0u64;
            let mut scratch = Default::default();
            for id in ids {
                let r = s.read_record(id, &mut scratch)?.record;
                mainline_hash(&mut h, &r.game);
                p += r.game.line.moves.len() as u64;
            }
            Ok(p)
        })
        .unwrap();
    json!({"queries":query_results,"first_open_counted_page_ns":first_ready_query_ns,"catalogue_ns":catalogue_ns,"all_records_mainline_decode_ns":ns(t),
        "plies":plies,"mainline_sha256":format!("{:x}",h.finalize()),
        "game_count":expected, "scope":"All starting Board96 plus exact mainline moves, no sampling; query totals, first 25 IDs mapped to canonical ordinal, opening totals/continuation counts/first 25 IDs. No full annotation/metadata equivalence implied."})
}
#[derive(Default)]
struct HashSink {
    hash: Sha256,
    bytes: u64,
}
impl Write for HashSink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.hash.update(b);
        self.bytes += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn file_export(path: &Path, expected: u64, write: impl FnOnce(&mut BufWriter<File>)) -> Value {
    let t = Instant::now();
    let mut out = BufWriter::new(
        File::options()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap(),
    );
    write(&mut out);
    out.flush().unwrap();
    let wall_ns = ns(t);
    let t = Instant::now();
    out.get_ref().sync_all().unwrap();
    let sync_ns = ns(t);
    drop(out);
    // Separate untimed reparse proving output count and exact complete mainline digest.
    let mut h = Sha256::new();
    let mut plies = 0u64;
    let count = read_pgn_games(
        BufReader::new(File::open(path).unwrap()),
        &PgnInterchangeConfig::strict_canonical_interchange(),
        &Cancel::default(),
        |game| {
            mainline_hash(&mut h, &game);
            plies += game.line.moves.len() as u64;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(count, expected);
    json!({"write_flush_ns":wall_ns,"additional_file_fsync_ns":sync_ns,
       "bytes":file_bytes(path),"mainline_sha256":format!("{:x}",h.finalize()),"plies":plies,
       "game_count":count})
}
#[cfg(feature = "cbvault-current")]
fn projected_file_export(
    path: &Path,
    expected: u64,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), chessdb::record::Error>,
) -> Value {
    let t = Instant::now();
    let mut out = BufWriter::new(
        File::options()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap(),
    );
    if let Err(e) = write(&mut out) {
        return json!({"status":"unsupported-or-error","error":format!("{e:?}"),"scope":"canonical typed Game projection, not full native supplemental attributes"});
    }
    out.flush().unwrap();
    let wall = ns(t);
    let t = Instant::now();
    out.get_ref().sync_all().unwrap();
    let sync = ns(t);
    drop(out);
    let mut digest = Sha256::new();
    let mut bytes = 0u64;
    let mut f = BufReader::new(File::open(path).unwrap());
    let mut b = vec![0u8; 1024 * 1024];
    loop {
        let n = std::io::Read::read(&mut f, &mut b).unwrap();
        if n == 0 {
            break;
        }
        digest.update(&b[..n]);
        bytes += n as u64;
    }
    let mut h = Sha256::new();
    let mut plies = 0u64;
    let count = read_pgn_games(
        BufReader::new(File::open(path).unwrap()),
        &PgnInterchangeConfig::strict_canonical_interchange(),
        &Cancel::default(),
        |g| {
            mainline_hash(&mut h, &g);
            plies += g.line.moves.len() as u64;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(count, expected);
    json!({"status":"complete","scope":"canonical typed Game projection, not full native supplemental attributes","write_flush_ns":wall,"fsync_ns":sync,"bytes":bytes,"pgn_sha256":format!("{:x}",digest.finalize()),"mainline_sha256":format!("{:x}",h.finalize()),"plies":plies,"game_count":count})
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 6, "MODE SOURCE WORKDIR EXACT_GAME_COUNT REPEATS");
    let mode = &a[1];
    let source = Path::new(&a[2]);
    let work = Path::new(&a[3]);
    let n: u64 = a[4].parse().unwrap();
    let repeats: usize = a[5].parse().unwrap();
    assert!(n > 0 && repeats >= 3);
    fs::create_dir_all(work).unwrap();
    eprintln!("phase=begin arm={mode} exact_records={n}");
    let c = Cancel::default();
    let mut report = json!({"engine":mode});
    #[cfg(feature = "current")]
    let native_options = plybyte::NativeOptions {
        map_bytes: 64usize * 1024 * 1024 * 1024,
        ..Default::default()
    };
    match mode.as_str() {
        #[cfg(feature = "current")]
        "pgn-stream" => {
            let mut h = Sha256::new();
            let mut sink = HashSink::default();
            let mut write_ns = 0u64;
            let mut plies = 0u64;
            let t = Instant::now();
            let count = read_pgn_games(
                BufReader::new(File::open(source).unwrap()),
                &PgnInterchangeConfig::strict_canonical_interchange(),
                &c,
                |game| {
                    mainline_hash(&mut h, &game);
                    plies += game.line.moves.len() as u64;
                    let t = Instant::now();
                    write_pgn_game(
                        &game,
                        &mut sink,
                        &CanonicalWriterConfig::default(),
                        NullMovePolicy::AllowAnalysis,
                        &c,
                    )?;
                    write_ns += ns(t);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(count, n);
            let combined = ns(t);
            report["measurements"] = json!({"game_count":count,"plies":plies,
                "mainline_sha256":format!("{:x}",h.finalize()),
                "canonical_bytes":sink.bytes,"canonical_sha256":format!("{:x}",sink.hash.finalize()),
                "combined_stream_ns":combined,"write_to_hash_sink_ns":write_ns,
                "read_and_digest_excluding_write_ns":combined-write_ns,
                "source_bytes":file_bytes(source),"scope":"Bounded complete typed Game stream; writer to SHA256 counting sink; no durable database build."});
            report["stream_file_copy"] = file_export(&work.join("export.pgn"), n, |out| {
                read_pgn_games(
                    BufReader::new(File::open(source).unwrap()),
                    &PgnInterchangeConfig::strict_canonical_interchange(),
                    &c,
                    |game| {
                        write_pgn_game(
                            &game,
                            &mut *out,
                            &CanonicalWriterConfig::default(),
                            NullMovePolicy::AllowAnalysis,
                            &c,
                        )
                    },
                )
                .unwrap();
            });
        }
        #[cfg(feature = "current")]
        "pgn-resident" => {
            let t = Instant::now();
            let db = PgnDatabase::from_bytes(fs::read(source).unwrap(), ReplayConfig::compact())
                .unwrap();
            report["open_and_ingest_ns"] = json!(ns(t));
            report["stored_bytes"] = json!(file_bytes(source));
            report["measurements"] = run(&db, n, repeats);
            fs::write(
                work.join("checkpoint.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
            report["canonical_file_export"] = file_export(&work.join("export.pgn"), n, |out| {
                db.export_canonical_to_writer(db.snapshot(), CanonicalWriterConfig::default(), out)
                    .unwrap();
            });
        }
        #[cfg(feature = "current")]
        "pgn-disk" => {
            let side = work.join("source.pvidx");
            assert!(!side.exists(), "benchmark requires fresh sidecar");
            let cfg = DiskIndexConfig::default();
            let t = Instant::now();
            let stats = build_disk_index(source, &side, &cfg, &c).unwrap();
            report["index_build_ns"] = json!(ns(t));
            assert_eq!(stats.records, n);
            let t = Instant::now();
            let db = DiskIndexedPgnDatabase::open(source, &side, cfg.replay_config, &c).unwrap();
            report["open_ns"] = json!(ns(t));
            report["stored_bytes"] = json!(file_bytes(source) + file_bytes(&side));
            report["index_bytes"] = json!(stats.index_bytes);
            report["peak_scratch_bytes"] = json!(stats.peak_scratch_bytes);
            report["measurements"] = run(&db, n, repeats);
            fs::write(
                work.join("checkpoint.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
        }
        #[cfg(any(feature = "legacy-cbvault", feature = "cbvault-current"))]
        "cbvault" => {
            let t = Instant::now();
            let db = cbvault::bridge::Database::open(source).unwrap();
            report["open_ns"] = json!(ns(t));
            report["stored_bytes"] = json!(cs_family_bytes(source));
            report["measurements"] = run(&db, n, repeats);
            fs::write(
                work.join("checkpoint.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
            #[cfg(feature = "cbvault-current")]
            {
                report["canonical_projected_game_export"] =
                    projected_file_export(&work.join("export.pgn"), n, |out| {
                        let mut count = 0u64;
                        cbvault::logical::stream_playable_records(
                            source,
                            chessdb::record::records::Eligibility::Games,
                            &c,
                            |r| {
                                write_pgn_game(
                                    &r.record.game,
                                    &mut *out,
                                    &CanonicalWriterConfig::default(),
                                    NullMovePolicy::AllowAnalysis,
                                    &c,
                                )?;
                                count += 1;
                                Ok(())
                            },
                        )?;
                        assert_eq!(count, n);
                        Ok(())
                    });
            }
        }
        #[cfg(any(feature = "legacy-cbvault", feature = "cbvault-current"))]
        "cbvault-stage" => {
            let out_path = work.join("source.jsonl");
            let mut out = BufWriter::new(
                File::options()
                    .create_new(true)
                    .write(true)
                    .open(&out_path)
                    .unwrap(),
            );
            let mut coverage = cbvault::logical::NativeCoverage::default();
            let t = Instant::now();
            let mut count = 0u64;
            let mut digest = Sha256::new();
            let catalogue = cbvault::logical::stream_playable_records(
                source,
                chessdb::record::records::Eligibility::Games,
                &c,
                |r| {
                    mainline_hash(&mut digest, &r.record.game);
                    coverage.accumulate(&r.coverage);
                    serde_json::to_writer(&mut out, &r.record)
                        .map_err(|e| chessdb::record::Error::Io(e.to_string()))?;
                    out.write_all(b"\n")
                        .map_err(|e| chessdb::record::Error::Io(e.to_string()))?;
                    count += 1;
                    Ok(())
                },
            )
            .unwrap();
            out.flush().unwrap();
            let elapsed = ns(t);
            let t = Instant::now();
            out.get_ref().sync_all().unwrap();
            assert_eq!(count, n);
            report["stage"] = json!({"records":count,"mainline_sha256":format!("{:x}",digest.finalize()),"bytes":file_bytes(&out_path),"decode_serialize_flush_ns":elapsed,"fsync_ns":ns(t),"coverage":coverage,"catalogue":catalogue});
        }
        #[cfg(feature = "current")]
        "scidvault-existing" | "scidvault-existing-capacity" => {
            let mut options = scidvault::Options::default();
            if mode == "scidvault-existing-capacity" {
                assert_eq!(source.extension().and_then(|v| v.to_str()), Some("si5"));
                let t = Instant::now();
                let default_open = match scidvault::Database::open(source, options, &c) {
                    Ok(_) => "admitted",
                    Err(e) if chessdb::read::ClassifiedError::kind(&e) == chessdb::read::ErrorKind::ResourceLimit => "resource-limit",
                    Err(e) => panic!("unexpected default SI5 open error: {e:?}"),
                };
                report["default_open"] = json!({"status":default_open,"elapsed_ns":ns(t)});
                options.si5 = scidvault::Si5Limits::capacity();
                report["capacity_policy"] = json!({"index_bytes":options.si5.index_bytes,"raw_name_bytes":options.si5.raw_name_bytes,"name_spans":options.si5.name_spans,"span_bytes":options.si5.span_bytes,"body_bytes":options.si5.body_bytes});
            }
            let t = Instant::now();
            let db = scidvault::Database::open(source, options, &c).unwrap();
            report["open_ns"] = json!(ns(t));
            report["stored_bytes"] = json!(file_bytes(source.parent().unwrap()));
            fs::write(work.join("checkpoint.json"), serde_json::to_vec(&report).unwrap()).unwrap();
            report["measurements"] = run(&db, n, repeats);
            fs::write(work.join("checkpoint.json"), serde_json::to_vec(&report).unwrap()).unwrap();
        }
        #[cfg(feature = "current")]
        "scidvault" => {
            // Same PGN corpus projected into authored records for separate
            // fresh SI4 export. Keep this preparation and export costs visible.
            let dst = work.join("scid");
            let t = Instant::now();
            let (tx, rx) = std::sync::mpsc::sync_channel(128);
            let source_path = source.to_owned();
            let worker = std::thread::spawn(move || {
                let producer_cancel = Cancel::default();
                let result = read_pgn_games(
                    BufReader::new(File::open(source_path).unwrap()),
                    &PgnInterchangeConfig::strict_canonical_interchange(),
                    &producer_cancel,
                    |game| {
                        let attributes =
                            chessdb::record::records::RecordAttributes::authored(&game)?;
                        tx.send(Ok(PlayableRecord { game, attributes }))
                            .map_err(|_| chessdb::record::Error::Cancelled)?;
                        Ok(())
                    },
                );
                if let Err(ref e) = result {
                    let _ = tx.send(Err(e.clone()));
                }
                result
            });
            let exported = scidvault::si4_export::create(&dst, rx.into_iter(), &c).unwrap();
            let count = worker.join().unwrap().unwrap();
            assert_eq!(count, n);
            report["streamed_si4_parse_and_export_ns"] = json!(ns(t));
            assert_eq!(exported, n);
            let t = Instant::now();
            let db = scidvault::Database::open(&dst.join("database.si4"), Default::default(), &c)
                .unwrap();
            report["open_ns"] = json!(ns(t));
            report["stored_bytes"] = json!(file_bytes(&dst));
            report["measurements"] = run(&db, n, repeats);
            fs::write(
                work.join("checkpoint.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
        }
        #[cfg(feature = "current")]
        "compact" | "balanced" | "extended" | "compact-export-capacity" => {
            let profile = match mode.as_str() {
                "compact" | "compact-export-capacity" => plybyte::ProfileOptions::COMPACT,
                "balanced" => plybyte::ProfileOptions::BALANCED,
                "extended" => plybyte::ProfileOptions::EXTENDED,
                _ => panic!("unknown mode {mode}"),
            };
            let dst = work.join("data.pbyte");
            let t = Instant::now();
            let db = plybyte::NativeDatabase::create(
                &dst,
                plybyte::ProfileOptions::COMPACT,
                native_options,
            )
            .unwrap();
            eprintln!("phase=import");
            let snapshot = match source.extension().and_then(|v| v.to_str()) {
                #[cfg(feature = "cbvault-current")]
                Some("cbh" | "2cbh") => {
                    let r = cbvault_import::import_chessbase(
                        &db,
                        source,
                        plybyte::records::Eligibility::Games,
                        256,
                        &c,
                    )
                    .unwrap();
                    assert_eq!(r.committed, n);
                    report["coverage"] = json!(r.coverage);
                    report["catalogue"] = json!(r.catalogue);
                    r.snapshot
                }
                Some("jsonl") => {
                    let r = db
                        .import_records(BufReader::new(File::open(source).unwrap()), 256, &c)
                        .unwrap();
                    assert_eq!(r.committed, n);
                    r.snapshot
                }
                Some("pgn") => {
                    let r = db
                        .import_pgn_with_progress(
                            BufReader::new(File::open(source).unwrap()),
                            256,
                            &c,
                            |p| {
                                if p.committed % 256000 == 0 {
                                    eprintln!("phase=import durable_records={}", p.committed);
                                }
                                Ok(())
                            },
                        )
                        .unwrap();
                    assert_eq!(r.committed, n);
                    r.snapshot
                }
                _ => panic!("unsupported source"),
            };
            report["create_and_import_ns"] = json!(ns(t));
            report["durable_records"] = json!(n);
            fs::write(
                work.join("checkpoint.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
            eprintln!("phase=profile-build records={n}");
            let t = Instant::now();
            if profile != plybyte::ProfileOptions::COMPACT {
                db.set_profile(snapshot, profile, &c).unwrap();
            }
            report["profile_build_ns"] = json!(ns(t));
            fs::write(
                work.join("checkpoint.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
            if n <= 1_000_000 {
                let compact_copy = work.join("distribution.pbyte");
                let t = Instant::now();
                db.compact_copy(&compact_copy).unwrap();
                report["distribution_compact_copy_ns"] = json!(ns(t));
                report["distribution_compacted_bytes"] = json!(file_bytes(&compact_copy));
            }
            eprintln!("phase=reopen");
            db.close();
            let t = Instant::now();
            let export_only = mode == "compact-export-capacity";
            let open_options = if export_only {
                assert_eq!(n, 10_000_000);
                report["export_read_policy"] = json!({"mode":"explicit offline read-only snapshot lease","default_seconds":native_options.max_read_age.as_secs(),"effective_seconds":900});
                plybyte::NativeOptions { max_read_age: std::time::Duration::from_secs(900), ..native_options }
            } else { native_options };
            let db = plybyte::NativeDatabase::open_read_only(&dst, open_options).unwrap();
            report["open_ns"] = json!(ns(t));
            report["stored_bytes"] = json!(file_bytes(&dst));
            if !export_only { report["measurements"] = run(&db, n, repeats); }
            fs::write(
                work.join("checkpoint.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
            #[cfg(feature = "cbvault-current")]
            if matches!(
                source.extension().and_then(|v| v.to_str()),
                Some("cbh" | "2cbh")
            ) {
                report["canonical_projected_game_export"] =
                    projected_file_export(&work.join("export.pgn"), n, |out| {
                        db.read(&c, |s| {
                            s.visit(|r| {
                                write_pgn_game(
                                    &r.game,
                                    &mut *out,
                                    &CanonicalWriterConfig::default(),
                                    NullMovePolicy::AllowAnalysis,
                                    &c,
                                )
                            })
                        })
                    });
            }
            if source.extension().and_then(|v| v.to_str()) == Some("pgn") {
                eprintln!("phase=canonical-export");
                report["canonical_file_export"] = file_export(&work.join("export.pgn"), n, |out| {
                    db.read(&c, |s| s.export_pgn(out)).unwrap();
                });
            }
        }
        _ => panic!("unsupported arm {mode}"),
    }
    println!("{}", report);
}
