#![cfg(feature = "native")]
use plybyte::*;
use std::{io::Cursor as Input, path::PathBuf};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scratch() -> Scratch {
    let p = std::env::temp_dir().join(format!(
        "plybyte-preview-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&p).unwrap();
    Scratch(p)
}
fn opts() -> NativeOptions {
    NativeOptions {
        map_bytes: 64 * 1024 * 1024,
        ..Default::default()
    }
}
const PGN: &str = r#"[Event "Test"]
[Site "Site"]
[Date "2024.01.??"]
[White "Alpha"]
[Black "Beta"]
[Result "*"]

1. e4 {main comment} (1. d4 d5 {variation comment}) e5 2. Nf3 Nc6 *

[Event "Other"]
[White "Gamma"]
[Black "Beta"]
[Result "*"]

1. d4 d5 2. c4 *
"#;
fn query() -> Query {
    Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    }
}
fn req() -> PageRequest {
    PageRequest {
        limit: 1,
        after: None,
        exact_total: true,
    }
}
#[allow(clippy::type_complexity)]
fn observations(
    db: &NativeDatabase,
) -> (
    Vec<Row>,
    Vec<Row>,
    std::collections::BTreeMap<Option<MoveWord>, OpeningStats>,
    Vec<(GameId, Vec<Hit>)>,
    Vec<records::PlayableRecord>,
) {
    db.read(&Cancel::default(), |s| {
        let q = query();
        let mut rows = vec![];
        let mut page = req();
        loop {
            let p = s.page(&q, &page)?;
            assert_eq!(p.exact_total, Some(2));
            rows.extend(p.rows);
            page.after = p.next;
            if page.after.is_none() {
                break;
            }
        }
        let q2 = Query {
            filter: Filter::Text {
                field: Field::EitherPlayer,
                mode: TextMatch::Prefix,
                value: "Al".into(),
            },
            position: None,
            sort: Sort::YearDescending,
        };
        let metadata = s.page(&q2, &req())?.rows;
        let q3 = advanced::FragmentQuery {
            look_for: advanced::parse_fragment("Pd4")?,
            scope: Scope::AllVariations,
            ..Default::default()
        };
        let mut hits = vec![];
        s.fragment(
            &q3,
            &Filter::All,
            &advanced::Criteria::default(),
            Occurrences::All,
            |id, h| {
                hits.push((id, h));
                Ok(())
            },
        )?;
        let mut games = vec![];
        s.visit(|g| {
            games.push(g);
            Ok(())
        })?;
        assert_eq!(s.verify()?, 2);
        Ok((rows, metadata, s.aggregate(&q)?, hits, games))
    })
    .unwrap()
}
#[test]
fn preview_workflow_all_index_combinations() {
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let root = scratch();
    let path = root.0.join("db");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, IndexOptions::COMPACT, opts()).unwrap();
    let report = db.import_pgn(Input::new(PGN), 1, &c).unwrap();
    assert_eq!(report.committed, 2);
    let baseline = observations(&db);
    assert_eq!(baseline.0.len(), 2);
    assert_eq!(baseline.1.len(), 1);
    assert_eq!(baseline.3.len(), 2);
    assert!(!baseline.4[0].game.line.moves[0].alternatives.is_empty());
    let first = db.read(&c, |s| s.page(&query(), &req())).unwrap();
    let old_cursor = first.next.unwrap();
    for mask in [1, 2, 4, 3, 5, 6, 7, 0] {
        let indexes = IndexOptions {
            metadata: mask & 1 != 0,
            exact_positions: mask & 2 != 0,
            advanced_search: mask & 4 != 0,
        };
        let sid = db.snapshot_id().unwrap();
        db.set_indexes(sid, indexes, &c).unwrap();
        assert_eq!(db.read(&c, |s| Ok(s.indexes())).unwrap(), indexes);
        assert_eq!(observations(&db), baseline);
        assert!(db
            .read(&c, |s| s.page(
                &query(),
                &PageRequest {
                    after: Some(old_cursor.clone()),
                    ..req()
                }
            ))
            .is_err());
        let b = db.read(&c, |s| s.table_bytes()).unwrap();
        for (name, on) in [
            ("secondary", indexes.metadata),
            ("position-index", indexes.exact_positions),
            ("fragment-summary", indexes.advanced_search),
        ] {
            assert_eq!(b[name] > 0, on);
        }
    }
    db.set_indexes(db.snapshot_id().unwrap(), IndexOptions::REFERENCE, &c)
        .unwrap();
    let sid = db.snapshot_id().unwrap();
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(db
        .set_indexes(sid, IndexOptions::COMPACT, &cancelled)
        .is_err());
    assert_eq!(db.snapshot_id().unwrap(), sid);
    let mut r = baseline.4[0].clone();
    r.game.line.moves[0]
        .annotation
        .after
        .push("new comment".into());
    assert!(db
        .commit(
            sid,
            vec![
                Mutation::ReplaceRecord(r.clone()),
                Mutation::Delete(GameId(9999))
            ],
            &c
        )
        .is_err());
    assert_eq!(observations(&db), baseline);
    let (sid, _) = db
        .commit(sid, vec![Mutation::ReplaceRecord(r.clone())], &c)
        .unwrap();
    assert_eq!(db.read(&c, |s| s.record(GameId(1))).unwrap(), r);
    let (sid, ids) = db
        .commit(
            sid,
            vec![
                Mutation::Delete(GameId(2)),
                Mutation::InsertRecord(baseline.4[1].clone()),
            ],
            &c,
        )
        .unwrap();
    assert_eq!(ids, vec![GameId(3)]);
    db.rebuild_indexes(sid, &c).unwrap();
    db.reclaim_dictionary(db.snapshot_id().unwrap(), &c)
        .unwrap();
    let mut exported = vec![];
    db.read(&c, |s| s.export_records(&mut exported)).unwrap();
    let compact = root.0.join("compact");
    db.compact_copy(&compact).unwrap();
    db.close();
    let ro = NativeDatabase::open_read_only(&compact, opts()).unwrap();
    assert_eq!(ro.read(&c, |s| s.verify()).unwrap(), 2);
    assert!(ro
        .commit(
            ro.snapshot_id().unwrap(),
            vec![Mutation::Delete(GameId(1))],
            &c
        )
        .is_err());
    let mut copied = vec![];
    ro.read(&c, |s| s.export_records(&mut copied)).unwrap();
    assert_eq!(copied, exported);
    ro.close();
    let dest =
        NativeDatabase::create(&root.0.join("imported"), IndexOptions::PERSONAL, opts()).unwrap();
    assert_eq!(
        dest.import_records(Input::new(&exported), 2, &c)
            .unwrap()
            .committed,
        2
    );
    let mut records = vec![];
    dest.read(&c, |s| {
        s.visit(|r| {
            records.push(r);
            Ok(())
        })
    })
    .unwrap();
    let expected: Vec<records::PlayableRecord> = std::str::from_utf8(&exported)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    for (a, b) in records.iter().zip(expected) {
        let mut b = b;
        b.game.header.id = a.game.header.id;
        assert_eq!(a, &b);
    }
    dest.close();
}
#[test]
fn partial_import_reports_durable_prefix() {
    let root = scratch();
    let db = NativeDatabase::create(&root.0.join("db"), IndexOptions::COMPACT, opts()).unwrap();
    let c = Cancel::default();
    let report = db
        .import_pgn(
            Input::new(format!("{PGN}\n[White \"Bad\"]\n\n1. Zzz *")),
            1,
            &c,
        )
        .unwrap_err();
    assert_eq!(report.progress.committed, 2);
    assert_eq!(db.read(&c, |s| s.count()).unwrap(), 2);
    db.close();
}

#[test]
fn staged_index_generation_preserves_source_and_rejects_staleness() {
    let root = scratch();
    let source =
        NativeDatabase::create(&root.0.join("source"), IndexOptions::COMPACT, opts()).unwrap();
    let c = Cancel::default();
    source.import_pgn(Input::new(PGN), 1, &c).unwrap();
    let old = source.snapshot_id().unwrap();
    let baseline = observations(&source);
    let candidate = root.0.join("candidate");
    let next = source
        .prepare_indexed_copy(old, &candidate, IndexOptions::REFERENCE, opts(), &c)
        .unwrap();
    assert_eq!(source.snapshot_id().unwrap(), old);
    assert_eq!(
        source.read(&c, |s| Ok(s.indexes())).unwrap(),
        IndexOptions::COMPACT
    );
    let copy = NativeDatabase::open_read_only(&candidate, opts()).unwrap();
    assert_eq!(copy.snapshot_id().unwrap(), next);
    assert_eq!(
        copy.read(&c, |s| Ok(s.indexes())).unwrap(),
        IndexOptions::REFERENCE
    );
    assert_eq!(observations(&copy), baseline);
    copy.close();
    source.set_indexes(old, IndexOptions::PERSONAL, &c).unwrap();
    let rejected = root.0.join("stale");
    assert_eq!(
        source.prepare_indexed_copy(old, &rejected, IndexOptions::REFERENCE, opts(), &c),
        Err(Error::Conflict)
    );
    assert!(!rejected.exists());
    source.close();
}

#[test]
fn mixed_reads_imports_edits_and_cancellation() {
    use std::{
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Barrier,
        },
        time::{Duration, Instant},
    };
    let root = scratch();
    let db = NativeDatabase::create(&root.0.join("mixed"), IndexOptions::PERSONAL, opts()).unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 1, &c).unwrap();
    let template = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let start = Barrier::new(5);
    let done = AtomicBool::new(false);
    let completed = AtomicUsize::new(0);
    let deadline = Instant::now() + Duration::from_secs(45);
    std::thread::scope(|scope| {
        let mut readers = vec![];
        for _ in 0..4 {
            readers.push(scope.spawn(|| {
                start.wait();
                while !done.load(Ordering::Acquire) {
                    assert!(Instant::now() < deadline, "reader deadline");
                    match db.read(&c, |s| {
                        let n = s.count()?;
                        let first = s.page(&query(), &req())?;
                        assert_eq!(first.exact_total, Some(n));
                        let record = s.record(GameId(1))?;
                        assert_eq!(record.game.header.id, GameId(1));
                        std::thread::yield_now();
                        assert_eq!(s.count()?, n);
                        Ok(())
                    }) {
                        Ok(()) => {
                            completed.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(Error::Busy) => std::thread::yield_now(),
                        Err(e) => panic!("reader error {e}"),
                    }
                }
            }));
        }
        start.wait();
        // Read operations remain short. One writer imports bounded batches
        // and edits while reader threads pin independent snapshots.
        let mut sid = db.snapshot_id().unwrap();
        let write_result = (|| -> Result<()> {
            for i in 0..96 {
                let mut r = template.clone();
                r.game.line.moves[0]
                    .annotation
                    .after
                    .push(format!("revision {i}"));
                let changes = if i < 32 {
                    (0..4)
                        .map(|_| Mutation::InsertRecord(r.clone()))
                        .collect::<Vec<_>>()
                } else if i < 64 {
                    vec![Mutation::ReplaceRecord(r)]
                } else {
                    vec![Mutation::Delete(GameId(3 + (i - 64) as u64))]
                };
                loop {
                    assert!(Instant::now() < deadline, "writer deadline");
                    match db.commit(sid, changes.clone(), &c) {
                        Ok((next, _)) => {
                            sid = next;
                            break;
                        }
                        Err(Error::Busy) => std::thread::sleep(Duration::from_millis(1)),
                        Err(e) => return Err(e),
                    }
                }
            }
            Ok(())
        })();
        done.store(true, Ordering::Release);
        for r in readers {
            r.join().unwrap();
        }
        write_result.unwrap();
    });
    assert!(completed.load(Ordering::Relaxed) >= 4);
    assert_eq!(db.read(&c, |s| s.verify()).unwrap(), 98);
    let local_cancel = Cancel::default();
    assert_eq!(
        db.read(&local_cancel, |s| {
            local_cancel.cancel();
            s.page(&query(), &req())
        }),
        Err(Error::Cancelled)
    );
    let sid = db.snapshot_id().unwrap();
    db.read(&c, |_| {
        assert_eq!(
            db.set_indexes(sid, IndexOptions::REFERENCE, &c),
            Err(Error::Busy)
        );
        Ok(())
    })
    .unwrap();
    assert_eq!(db.snapshot_id().unwrap(), sid);
    db.set_indexes(sid, IndexOptions::REFERENCE, &c).unwrap();
    assert_eq!(db.read(&c, |s| s.verify()).unwrap(), 98);
    db.close();
}

#[test]
fn independent_opening_cache_is_transactional_and_optional() {
    let root = scratch();
    let db =
        NativeDatabase::create(&root.0.join("openings"), IndexOptions::COMPACT, opts()).unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 1, &c).unwrap();
    let mut queries = vec![];
    for scope in [Scope::Mainline, Scope::AllVariations] {
        for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
            let mut q = query();
            q.position.as_mut().unwrap().scope = scope;
            q.position.as_mut().unwrap().occurrences = occurrences;
            queries.push(q);
        }
    }
    let results = |db: &NativeDatabase| {
        db.read(&c, |s| {
            queries
                .iter()
                .map(|q| s.aggregate(q))
                .collect::<Result<Vec<_>>>()
        })
        .unwrap()
    };
    let baseline = results(&db);
    let sid = db
        .configure_opening_cache(
            db.snapshot_id().unwrap(),
            &[Start::Standard, Start::Standard],
            &c,
        )
        .unwrap();
    assert_eq!(db.read(&c, |s| s.opening_cache_count()).unwrap(), 1);
    assert_eq!(results(&db), baseline);
    assert!(
        db.read(&c, |s| s.explain(&queries[0])).unwrap()["independent_opening_cache"]
            .as_bool()
            .unwrap()
    );
    let mut filtered = queries[0].clone();
    filtered.filter = Filter::Text {
        field: Field::White,
        mode: TextMatch::Exact,
        value: "Alpha".into(),
    };
    assert!(
        !db.read(&c, |s| s.explain(&filtered)).unwrap()["independent_opening_cache"]
            .as_bool()
            .unwrap()
    );
    let r = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let mut edited = r.clone();
    edited.game.header.white_elo = Some(2400);
    // Failed multi-operation writes do not change the cache or generation.
    assert!(db
        .commit(
            sid,
            vec![
                Mutation::ReplaceRecord(edited.clone()),
                Mutation::Delete(GameId(9999))
            ],
            &c
        )
        .is_err());
    assert_eq!(results(&db), baseline);
    // Import, replace, delete and old-reader MVCC.
    let (next, _) = db
        .read(&c, |s| {
            let result = db.commit(
                sid,
                vec![
                    Mutation::ReplaceRecord(edited.clone()),
                    Mutation::InsertRecord(r.clone()),
                ],
                &c,
            )?;
            assert_eq!(s.aggregate(&queries[0])?, baseline[0]);
            assert_eq!(s.id(), sid);
            Ok(result)
        })
        .unwrap();
    let (next, _) = db
        .commit(next, vec![Mutation::Delete(GameId(2))], &c)
        .unwrap();
    let cached = results(&db);
    assert_ne!(cached, baseline);
    assert_eq!(db.read(&c, |s| s.verify()).unwrap(), 2);
    let next = db.set_indexes(next, IndexOptions::PERSONAL, &c).unwrap();
    assert_eq!(db.read(&c, |s| s.opening_cache_count()).unwrap(), 1);
    assert_eq!(results(&db), cached);
    let compact = root.0.join("copy");
    db.compact_copy(&compact).unwrap();
    let copy = NativeDatabase::open_read_only(&compact, opts()).unwrap();
    assert_eq!(results(&copy), cached);
    assert_eq!(copy.read(&c, |s| s.opening_cache_count()).unwrap(), 1);
    copy.close();
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(db.configure_opening_cache(next, &[], &cancelled).is_err());
    assert_eq!(db.read(&c, |s| s.opening_cache_count()).unwrap(), 1);
    db.configure_opening_cache(next, &[], &c).unwrap();
    assert_eq!(db.read(&c, |s| s.opening_cache_count()).unwrap(), 0);
    assert_eq!(results(&db), cached);
    db.close();
}

#[test]
fn practical_progress_batch_and_borrowed_mainline() {
    let root = scratch();
    let db =
        NativeDatabase::create(&root.0.join("practical"), IndexOptions::PERSONAL, opts()).unwrap();
    let c = Cancel::default();
    let mut events = Vec::new();
    let report = db
        .import_pgn_with_progress(Input::new(PGN), 1, &c, |p| {
            // The callback sees an already committed generation, without a write transaction.
            assert_eq!(db.snapshot_id()?, p.snapshot);
            assert_eq!(db.read(&c, |s| s.count())?, p.committed);
            events.push(p);
            Ok(())
        })
        .unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[1], report);
    let cursor = db
        .read(&c, |s| {
            let ids: Vec<_> = (0..2401)
                .map(|i| GameId(if i % 3 == 0 { 2 } else { 1 }))
                .collect();
            let expected: Vec<_> = ids.iter().map(|&id| s.header(id).unwrap()).collect();
            assert_eq!(s.headers(&ids)?, expected);
            assert_eq!(s.headers(&[])?, Vec::<Header>::new());
            assert_eq!(s.headers(&[GameId(9999)]), Err(Error::NotFound));
            assert!(matches!(
                s.headers(&vec![GameId(1); 10001]),
                Err(Error::Invalid(_))
            ));
            let g = s.game(GameId(1))?;
            let v = s.mainline(GameId(1))?;
            assert_eq!(v.start(), &g.start);
            assert_eq!(
                v.moves().collect::<Vec<_>>(),
                g.line.moves.iter().map(|n| n.word).collect::<Vec<_>>()
            );
            assert_eq!(v.len(), g.line.moves.len());
            assert!(!v.is_empty());
            Ok(s.page(&query(), &req())?.next.unwrap())
        })
        .unwrap();
    let cancelled = Cancel::default();
    let failed = db
        .import_pgn_with_progress(Input::new(PGN), 1, &cancelled, |p| {
            assert_eq!(p.committed, 1);
            cancelled.cancel();
            cancelled.check()
        })
        .unwrap_err();
    assert_eq!(failed.progress.committed, 1);
    assert_eq!(failed.error, Error::Cancelled);
    assert_eq!(db.snapshot_id().unwrap(), failed.progress.snapshot);
    db.read(&c, |s| {
        assert_eq!(s.count()?, 3);
        assert_eq!(
            s.page(
                &query(),
                &PageRequest {
                    after: Some(cursor),
                    ..req()
                }
            ),
            Err(Error::StaleCursor)
        );
        Ok(())
    })
    .unwrap();
    // Cancellation inside the visitor stops further ordered delivery.
    let cancel = Cancel::default();
    let mut visited = 0;
    let result = db.read(&cancel, |s| {
        s.visit_headers(&vec![GameId(1); 512], |_| {
            visited += 1;
            cancel.cancel();
            Ok(())
        })
    });
    assert_eq!(result, Err(Error::Cancelled));
    assert_eq!(visited, 1);
    db.close();
}

#[test]
fn advanced_count_free_pages_seek_and_preserve_counted_results() {
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(&root.0.join("seek"), IndexOptions::PERSONAL, opts()).unwrap();
    db.import_pgn(Input::new(PGN.repeat(40)), 16, &c).unwrap();
    let sid = db.snapshot_id().unwrap();
    db.commit(
        sid,
        vec![
            Mutation::Delete(GameId(2)),
            Mutation::Delete(GameId(7)),
            Mutation::Delete(GameId(39)),
        ],
        &c,
    )
    .unwrap();
    let q = advanced::FragmentQuery {
        look_for: advanced::parse_fragment("Pe2").unwrap(),
        ..Default::default()
    };
    let m = advanced::Criteria::default();
    let mut old_cursor = None;
    for indexes in [
        IndexOptions::COMPACT,
        IndexOptions::PERSONAL,
        IndexOptions::REFERENCE,
    ] {
        db.set_indexes(db.snapshot_id().unwrap(), indexes, &c)
            .unwrap();
        db.read(&c, |s| {
            let mut expected = vec![];
            s.fragment(&q, &Filter::All, &m, Occurrences::FirstPerGame, |id, h| {
                expected.push((id, h));
                Ok(())
            })?;
            assert_eq!(expected.len(), 77);
            let mut req = PageRequest {
                limit: 5,
                after: None,
                exact_total: false,
            };
            let mut actual = vec![];
            loop {
                let (page, d) = s.fragment_page_explained(
                    &q,
                    &Filter::All,
                    &m,
                    Occurrences::FirstPerGame,
                    &req,
                )?;
                assert_eq!(page.exact_total, None);
                assert!(
                    d.candidates <= 6,
                    "count-free broad page scanned {}",
                    d.candidates
                );
                assert_eq!(d.summary_ranges, 0);
                assert!(page.rows.len() <= 5);
                let counted = s.fragment_page(
                    &q,
                    &Filter::All,
                    &m,
                    Occurrences::FirstPerGame,
                    &PageRequest {
                        exact_total: true,
                        ..req.clone()
                    },
                )?;
                assert_eq!(counted.rows, page.rows);
                assert_eq!(counted.exact_total, Some(77));
                assert_eq!(counted.next, page.next);
                actual.extend(page.rows.into_iter().map(|r| (r.header.id, r.hits)));
                req.after = page.next;
                if req.after.is_none() {
                    break;
                }
                if old_cursor.is_none() {
                    old_cursor = req.after.clone();
                }
            }
            assert_eq!(actual, expected);
            // Summary pruning and metadata-first selection also stop safely.
            let q2 = advanced::FragmentQuery {
                look_for: advanced::parse_fragment("Pd4")?,
                scope: Scope::AllVariations,
                ..Default::default()
            };
            let filter = Filter::Text {
                field: Field::White,
                mode: TextMatch::Exact,
                value: "Alpha".into(),
            };
            let p = PageRequest {
                limit: 3,
                after: None,
                exact_total: false,
            };
            let a = s.fragment_page(&q2, &filter, &m, Occurrences::All, &p)?;
            let b = s.fragment_page(
                &q2,
                &filter,
                &m,
                Occurrences::All,
                &PageRequest {
                    exact_total: true,
                    ..p
                },
            )?;
            assert_eq!(a.rows, b.rows);
            assert_eq!(a.next, b.next);
            Ok(())
        })
        .unwrap();
    }
    let old = old_cursor.unwrap();
    assert!(matches!(
        db.read(&c, |s| s.fragment_page(
            &q,
            &Filter::All,
            &m,
            Occurrences::FirstPerGame,
            &PageRequest {
                limit: 5,
                after: Some(old),
                exact_total: false
            }
        )),
        Err(Error::StaleCursor)
    ));
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(matches!(
        db.read(&cancelled, |s| s.fragment_page(
            &q,
            &Filter::All,
            &m,
            Occurrences::FirstPerGame,
            &req()
        )),
        Err(Error::Cancelled)
    ));
    db.close();
}

#[test]
fn borrowed_opening_aggregation_matches_complete_occurrences() {
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("opening-borrow"),
        IndexOptions::COMPACT,
        opts(),
    )
    .unwrap();
    let mut corpus = PGN.to_owned();
    corpus.push_str("\n[Event \"Repeat\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2400\"]\n[BlackElo \"2300\"]\n[Result \"1/2-1/2\"]\n\n1. Nf3 Nf6 2. Ng1 Ng8 3. Nf3 Nf6 4. Ng1 Ng8 1/2-1/2\n");
    db.import_pgn(Input::new(corpus), 2, &c).unwrap();
    for indexes in [
        IndexOptions::COMPACT,
        IndexOptions::PERSONAL,
        IndexOptions::REFERENCE,
    ] {
        db.set_indexes(db.snapshot_id().unwrap(), indexes, &c)
            .unwrap();
        db.read(&c, |s| {
            for start in [
                Start::Standard,
                Start::Fen {
                    fen: "rnbqkb1r/pppppppp/5n2/8/8/5N2/PPPPPPPP/RNBQKB1R w KQkq - 2 2".into(),
                    chess960: false,
                },
            ] {
                for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                    for filter in [
                        Filter::All,
                        Filter::And(vec![
                            Filter::Text {
                                field: Field::White,
                                mode: TextMatch::Exact,
                                value: "Alpha".into(),
                            },
                            Filter::EloBoth {
                                min: 2200,
                                max: 2600,
                            },
                        ]),
                    ] {
                        let q = Query {
                            filter,
                            position: Some(PositionQuery {
                                position: Position::Exact(start.clone()),
                                scope: Scope::Mainline,
                                occurrences,
                            }),
                            sort: Sort::Id,
                        };
                        let page = s.page(
                            &q,
                            &PageRequest {
                                limit: 100,
                                after: None,
                                exact_total: true,
                            },
                        )?;
                        assert!(page.next.is_none());
                        let mut expected =
                            std::collections::BTreeMap::<Option<MoveWord>, OpeningStats>::new();
                        for row in page.rows {
                            for h in row.hits {
                                let v = expected.entry(h.next).or_default();
                                v.count += 1;
                                match row.header.result {
                                    GameResult::WhiteWin => v.white_wins += 1,
                                    GameResult::BlackWin => v.black_wins += 1,
                                    GameResult::Draw => v.draws += 1,
                                    GameResult::Unfinished => v.unfinished += 1,
                                    GameResult::Unknown => v.unknown += 1,
                                }
                                for rating in [row.header.white_elo, row.header.black_elo]
                                    .into_iter()
                                    .flatten()
                                {
                                    v.rating_sum += u64::from(rating);
                                    v.rating_count += 1;
                                }
                            }
                        }
                        assert_eq!(s.aggregate(&q)?, expected);
                    }
                }
            }
            Ok(())
        })
        .unwrap();
    }
    db.close();
}

#[test]
fn reference_opening_planner_preserves_rare_postings_and_common_root_replay() {
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("opening-cost"),
        IndexOptions::REFERENCE,
        opts(),
    )
    .unwrap();
    let common = "[White \"Other\"]\n[Black \"Opponent\"]\n[Result \"*\"]\n\n1. e4 *\n\n";
    let rare = "[White \"Target\"]\n[Black \"Opponent\"]\n[Result \"*\"]\n\n1. Nf3 *\n\n";
    let corpus = common.repeat(80) + rare;
    db.import_pgn(Input::new(corpus), 16, &c).unwrap();
    db.read(&c, |s| {
        let filter = Filter::Text {
            field: Field::White,
            mode: TextMatch::Exact,
            value: "Target".into(),
        };
        let q = Query {
            filter,
            position: Some(PositionQuery {
                position: Position::Exact(Start::Standard),
                scope: Scope::Mainline,
                occurrences: Occurrences::FirstPerGame,
            }),
            sort: Sort::Id,
        };
        assert_eq!(
            s.explain(&q)?["aggregate_strategy"],
            "borrowed-mainline-aggregate"
        );
        let stats = s.aggregate(&q)?;
        assert_eq!(stats.values().map(|v| v.count).sum::<u64>(), 1);
        let mut deep = q.clone();
        deep.position.as_mut().unwrap().position = Position::Exact(Start::Fen {
            fen: "rnbqkbnr/pppppppp/8/8/8/5N2/PPPPPPPP/RNBQKB1R b KQkq - 1 1".into(),
            chess960: false,
        });
        assert_eq!(s.explain(&deep)?["aggregate_strategy"], "exact-postings");
        assert_eq!(s.aggregate(&deep)?[&None].count, 1);
        let mut repeated = q;
        repeated.position.as_mut().unwrap().occurrences = Occurrences::All;
        assert_eq!(
            s.explain(&repeated)?["aggregate_strategy"],
            "exact-postings"
        );
        assert_eq!(s.aggregate(&repeated)?, stats);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn scope_only_projection_keeps_imported_and_authored_record_eligibility() {
    use plybyte::records::{RecordKind, RecordScope};
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("scope-projection"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let mut record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    record.attributes.kind = RecordKind::Analysis;
    record.attributes.annotator = Some("Independent analysis".into());
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::ReplaceRecord(record)],
        &c,
    )
    .unwrap();
    let q = advanced::FragmentQuery {
        look_for: advanced::parse_fragment("Pe2").unwrap(),
        ..Default::default()
    };
    db.read(&c, |s| {
        for (scope, expected) in [
            (RecordScope::Games, vec![GameId(2)]),
            (RecordScope::Analysis, vec![GameId(1)]),
            (RecordScope::GamesAndAnalysis, vec![GameId(1), GameId(2)]),
        ] {
            let m = advanced::Criteria {
                scope,
                ..Default::default()
            };
            let (p, d) = s.fragment_page_explained(
                &q,
                &Filter::All,
                &m,
                Occurrences::FirstPerGame,
                &PageRequest { limit: 3, ..req() },
            )?;
            assert_eq!(
                p.rows.iter().map(|r| r.header.id).collect::<Vec<_>>(),
                expected
            );
            assert_eq!(p.exact_total, Some(expected.len() as u64));
            assert_eq!(d.headers, 0);
            assert_eq!(d.header_projections, expected.len() as u64);
            let mut ids = vec![];
            s.fragment(&q, &Filter::All, &m, Occurrences::FirstPerGame, |id, _| {
                ids.push(id);
                Ok(())
            })?;
            assert_eq!(ids, expected);
        }
        assert_eq!(s.verify()?, 2);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn projected_variation_search_keeps_branch_identity_and_scope() {
    let root = scratch();
    let c = Cancel::default();
    let db =
        NativeDatabase::create(&root.0.join("variations"), IndexOptions::PERSONAL, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let q = advanced::FragmentQuery {
        look_for: advanced::parse_fragment("Pe2").unwrap(),
        scope: Scope::AllVariations,
        ..Default::default()
    };
    db.read(&c, |s| {
        let m = advanced::Criteria::default();
        let (page, d) = s.fragment_page_explained(
            &q,
            &Filter::All,
            &m,
            Occurrences::All,
            &PageRequest {
                limit: 5,
                after: None,
                exact_total: true,
            },
        )?;
        assert_eq!(page.exact_total, Some(2));
        assert_eq!(d.headers, 0);
        assert_eq!(d.header_projections, 2);
        assert_eq!(d.branchless_replays, 1);
        assert_eq!(d.branched_replays, 1);
        assert!(page.rows[0].hits.iter().any(|h| !h.variation.is_empty()));
        assert!(page.rows[1].hits.iter().all(|h| h.variation.is_empty()));
        Ok(())
    })
    .unwrap();
    db.close();
}
