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
fn borrowed_variations_match_owned_tree_and_stop_on_cancel() {
    let root = scratch();
    let db =
        NativeDatabase::create(&root.0.join("variations"), IndexOptions::COMPACT, opts()).unwrap();
    let c = Cancel::default();
    let pgn = "[Result \"*\"]\n\n1. e4 (1. d4 d5 (1... Nf6) 2. c4) (1. Nf3 d5) e5 2. Nf3 *\n";
    db.import_pgn(Input::new(pgn), 1, &c).unwrap();
    db.read(&c, |s| {
        let g = s.game(GameId(1))?;
        fn collect(l: &Line, path: &mut Vec<u32>, out: &mut Vec<(Vec<u32>, Vec<MoveWord>)>) {
            for (i, n) in l.moves.iter().enumerate() {
                for (j, alt) in n.alternatives.iter().enumerate() {
                    path.extend([i as u32, j as u32]);
                    out.push((path.clone(), alt.moves.iter().map(|m| m.word).collect()));
                    collect(alt, path, out);
                    path.truncate(path.len() - 2);
                }
            }
        }
        let mut expected = Vec::new();
        collect(&g.line, &mut Vec::new(), &mut expected);
        let mut actual = Vec::new();
        s.visit_variations(GameId(1), |p, v| {
            assert_eq!(v.len(), v.moves().len());
            actual.push((p.to_vec(), v.moves().collect()));
            Ok(())
        })?;
        assert_eq!(actual, expected);
        assert_eq!(actual.len(), 3);
        assert_eq!(
            s.visit_variations(GameId(9999), |_, _| Ok(())),
            Err(Error::NotFound)
        );
        Ok(())
    })
    .unwrap();
    let cancel = Cancel::default();
    let mut visited = 0;
    assert_eq!(
        db.read(&cancel, |s| s.visit_variations(GameId(1), |_, _| {
            visited += 1;
            cancel.cancel();
            Ok(())
        })),
        Err(Error::Cancelled)
    );
    assert_eq!(visited, 1);
    db.close();
}

#[test]
fn native_capabilities_distinguish_mode_and_coverage() {
    let root = scratch();
    let path = root.0.join("capabilities");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, IndexOptions::COMPACT, opts()).unwrap();
    let a = db.capabilities(&c).unwrap();
    assert!(a.writable && a.advanced_search && a.borrowed_mainline && a.borrowed_variations);
    assert!(a.borrowed_annotations && !a.online_map_resize);
    assert_eq!(a.independent_process_sharing, !cfg!(windows));
    assert!(a.durable_import_progress);
    assert_eq!(a.format_revision, 6);
    assert_eq!(a.map_bytes, opts().map_bytes);
    assert_eq!(a.indexes, IndexOptions::COMPACT);
    assert_eq!(a.opening_cache_positions, 0);
    let sid = db
        .set_indexes(a.snapshot, IndexOptions::PERSONAL, &c)
        .unwrap();
    let b = db.capabilities(&c).unwrap();
    assert_eq!(b.snapshot, sid);
    assert_eq!(b.indexes, IndexOptions::PERSONAL);
    db.close();
    let db = NativeDatabase::open_read_only(&path, opts()).unwrap();
    let ro = db.capabilities(&c).unwrap();
    assert_eq!(ro.snapshot, sid);
    assert_eq!(ro.indexes, b.indexes);
    assert!(!ro.writable && !ro.durable_import_progress);
    assert!(ro.advanced_search);
    db.close();
}

#[test]
fn durable_mutation_receipts_recover_original_outcome() {
    let root = scratch();
    let path = root.0.join("receipts");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, IndexOptions::PERSONAL, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let initial = db.snapshot_id().unwrap();
    let record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let key = MutationKey([1; 16]);
    let other = MutationKey([2; 16]);
    let batch = vec![
        Mutation::InsertRecord(record.clone()),
        Mutation::InsertRecord(record.clone()),
    ];
    assert_eq!(db.read(&c, |s| s.mutation_receipt(key)).unwrap(), None);

    // A failure after an insertion must roll back both the record and receipt.
    assert!(db
        .commit_idempotent(
            initial,
            other,
            vec![
                Mutation::InsertRecord(record.clone()),
                Mutation::Delete(GameId(9999))
            ],
            &c
        )
        .is_err());
    assert_eq!(db.snapshot_id().unwrap(), initial);
    assert_eq!(db.read(&c, |s| s.mutation_receipt(other)).unwrap(), None);
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert_eq!(
        db.commit_idempotent(initial, other, batch.clone(), &cancelled),
        Err(Error::Cancelled)
    );
    assert_eq!(db.read(&c, |s| s.mutation_receipt(other)).unwrap(), None);

    let receipt = db
        .commit_idempotent(initial, key, batch.clone(), &c)
        .unwrap();
    assert_eq!(receipt.inserted, vec![GameId(3), GameId(4)]);
    assert_eq!(receipt.snapshot.generation, initial.generation + 1);
    assert_eq!(
        db.commit_idempotent(initial, key, batch.clone(), &c)
            .unwrap(),
        receipt
    );
    assert_eq!(db.snapshot_id().unwrap(), receipt.snapshot);
    assert_eq!(db.read(&c, |s| s.count()).unwrap(), 4);
    assert_eq!(
        db.commit_idempotent(initial, key, vec![Mutation::Delete(GameId(1))], &c),
        Err(Error::Conflict)
    );
    assert_eq!(
        db.commit_idempotent(receipt.snapshot, key, batch.clone(), &c),
        Err(Error::Conflict)
    );
    assert_eq!(
        db.commit_idempotent(initial, other, batch.clone(), &c),
        Err(Error::Conflict)
    );

    let next = db
        .commit(receipt.snapshot, vec![Mutation::Delete(GameId(3))], &c)
        .unwrap()
        .0;
    assert_eq!(
        db.read(&c, |s| s.mutation_receipt(key)).unwrap(),
        Some(receipt.clone())
    );
    db.rebuild_indexes(next, &c).unwrap();
    let final_snapshot = db.snapshot_id().unwrap();
    db.close();

    let db = NativeDatabase::open(&path, opts()).unwrap();
    assert_eq!(
        db.commit_idempotent(initial, key, batch, &c).unwrap(),
        receipt
    );
    assert_eq!(db.snapshot_id().unwrap(), final_snapshot);
    let compact = root.0.join("compact-receipts");
    db.compact_copy(&compact).unwrap();
    db.close();
    let ro = NativeDatabase::open_read_only(&compact, opts()).unwrap();
    assert_eq!(
        ro.read(&c, |s| s.mutation_receipt(key)).unwrap(),
        Some(receipt)
    );
    assert_eq!(ro.read(&c, |s| s.verify()).unwrap(), 3);
    ro.close();
}

// The same test executable is used as an independent native process. No
// private APIs, shared environment handle or application receipt file.
#[test]
fn receipt_crash_worker() {
    let Some(root) = std::env::var_os("PLYBYTE_RECEIPT_CRASH_FIXTURE") else {
        return;
    };
    let root = PathBuf::from(root);
    let db = NativeDatabase::open(&root.join("db"), opts()).unwrap();
    let c = Cancel::default();
    let expected = db.snapshot_id().unwrap();
    let template = db.read(&c, |s| s.record(GameId(1))).unwrap();
    db.commit_idempotent(
        expected,
        MutationKey([42; 16]),
        vec![Mutation::InsertRecord(template)],
        &c,
    )
    .unwrap();
    // This marker deliberately contains no outcome or allocated ID.
    // The parent kills this process while its database handle is still open.
    std::fs::write(root.join("committed"), b"").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(60));
    panic!("parent did not terminate committed worker");
}

#[test]
fn durable_receipt_survives_process_death_before_acknowledgment() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    struct Worker(std::process::Child);
    impl Drop for Worker {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let root = scratch();
    let path = root.0.join("db");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, IndexOptions::REFERENCE, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let expected = db.snapshot_id().unwrap();
    let template = db.read(&c, |s| s.record(GameId(1))).unwrap();
    db.close();

    let mut worker = Worker(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "receipt_crash_worker", "--nocapture"])
            .env("PLYBYTE_RECEIPT_CRASH_FIXTURE", &root.0)
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    while !root.0.join("committed").exists() {
        assert!(
            worker.0.try_wait().unwrap().is_none(),
            "worker exited before commit"
        );
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "worker commit deadline"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    #[cfg(windows)]
    {
        assert!(matches!(
            NativeDatabase::open(&path, opts()),
            Err(Error::Busy)
        ));
        assert!(matches!(
            NativeDatabase::open_read_only(&path, opts()),
            Err(Error::Busy)
        ));
    }
    worker.0.kill().unwrap();
    assert!(!worker.0.wait().unwrap().success());
    drop(worker);

    let key = MutationKey([42; 16]);
    let ro = NativeDatabase::open_read_only(&path, opts()).unwrap();
    let receipt = ro
        .read(&c, |s| {
            assert_eq!(s.count()?, 3);
            assert_eq!(s.verify()?, 3);
            let receipt = s.mutation_receipt(key)?.expect("durable receipt");
            assert_eq!(receipt.snapshot, s.id());
            assert_eq!(s.record(GameId(3))?.game.line, template.game.line);
            Ok(receipt)
        })
        .unwrap();
    assert_eq!(receipt.inserted, vec![GameId(3)]);
    assert_eq!(receipt.snapshot.generation, expected.generation + 1);
    ro.close();

    let db = NativeDatabase::open(&path, opts()).unwrap();
    assert_eq!(
        db.commit_idempotent(expected, key, vec![Mutation::InsertRecord(template)], &c)
            .unwrap(),
        receipt
    );
    assert_eq!(db.snapshot_id().unwrap(), receipt.snapshot);
    assert_eq!(db.read(&c, |s| s.count()).unwrap(), 3);
    db.close();
}

#[test]
fn durable_map_full_rolls_back_mutations_and_receipt() {
    let root = scratch();
    let path = root.0.join("map-full");
    let c = Cancel::default();
    let options = NativeOptions {
        map_bytes: 2 * 1024 * 1024,
        ..opts()
    };
    let db = NativeDatabase::create(&path, IndexOptions::COMPACT, options).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let before = db.snapshot_id().unwrap();
    let template = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let mut large = template.clone();
    large
        .game
        .line
        .initial_comments
        .push("x".repeat(256 * 1024));
    let key = MutationKey([51; 16]);
    // More annotation bytes than the entire map. The initial small insertion
    // is valid and occurs before the deliberately oversized aggregate batch.
    let mut batch = vec![Mutation::InsertRecord(template.clone())];
    batch.extend((0..12).map(|_| Mutation::InsertRecord(large.clone())));
    let error = db.commit_idempotent(before, key, batch, &c).unwrap_err();
    assert!(
        matches!(error, Error::Io(ref detail) if detail.contains("MDB_MAP_FULL")),
        "expected actual native map exhaustion, got {error:?}"
    );
    assert_eq!(db.snapshot_id().unwrap(), before);
    db.read(&c, |s| {
        assert_eq!(s.count()?, 2);
        assert_eq!(s.verify()?, 2);
        assert_eq!(s.mutation_receipt(key)?, None);
        Ok(())
    })
    .unwrap();
    db.close();

    let db = NativeDatabase::open(&path, options).unwrap();
    assert_eq!(db.snapshot_id().unwrap(), before);
    assert_eq!(db.read(&c, |s| s.mutation_receipt(key)).unwrap(), None);
    let result = db
        .commit_idempotent(before, key, vec![Mutation::InsertRecord(template)], &c)
        .unwrap();
    assert_eq!(result.inserted, vec![GameId(3)]);
    assert_eq!(db.read(&c, |s| s.verify()).unwrap(), 3);
    db.close();
}

#[test]
fn durable_receipt_visibility_follows_pinned_snapshot() {
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("pinned-receipt"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let expected = db.snapshot_id().unwrap();
    let key = MutationKey([52; 16]);
    let receipt = db
        .read(&c, |old| {
            let template = old.record(GameId(1))?;
            assert_eq!(old.mutation_receipt(key)?, None);
            let committed = std::thread::scope(|scope| {
                scope
                    .spawn(|| {
                        db.commit_idempotent(
                            expected,
                            key,
                            vec![Mutation::InsertRecord(template)],
                            &c,
                        )
                    })
                    .join()
                    .unwrap()
            })?;
            // The writer used a different thread while this snapshot was pinned.
            assert_eq!(old.id(), expected);
            assert_eq!(old.count()?, 2);
            assert_eq!(old.mutation_receipt(key)?, None);
            assert!(matches!(old.record(GameId(3)), Err(Error::NotFound)));
            Ok(committed)
        })
        .unwrap();
    db.read(&c, |fresh| {
        assert_eq!(fresh.id(), receipt.snapshot);
        assert_eq!(fresh.mutation_receipt(key)?, Some(receipt));
        assert_eq!(fresh.verify()?, 3);
        Ok(())
    })
    .unwrap();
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
    use plybyte::records::{Eligibility, RecordKind};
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
            (Eligibility::Games, vec![GameId(2)]),
            (Eligibility::Analysis, vec![GameId(1)]),
            (Eligibility::GamesAndAnalysis, vec![GameId(1), GameId(2)]),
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

#[cfg(windows)]
#[test]
fn windows_public_handle_refuses_second_owner_and_releases_on_drop() {
    let root = scratch();
    let path = root.0.join("exclusive");
    let db = NativeDatabase::create(&path, IndexOptions::COMPACT, opts()).unwrap();
    assert!(matches!(
        NativeDatabase::open(&path, opts()),
        Err(Error::Busy)
    ));
    assert!(matches!(
        NativeDatabase::open_read_only(&path, opts()),
        Err(Error::Busy)
    ));
    let alias = root.0.join(".").join("exclusive");
    assert!(matches!(
        NativeDatabase::open(&alias, opts()),
        Err(Error::Busy)
    ));
    drop(db);
    let ro = NativeDatabase::open_read_only(&path, opts()).unwrap();
    assert!(matches!(
        NativeDatabase::open(&path, opts()),
        Err(Error::Busy)
    ));
    ro.close();
    NativeDatabase::open(&path, opts()).unwrap().close();
}

#[test]
fn adaptive_opening_selection_preserves_exact_fallback_and_mutations() {
    let root = scratch();
    let db =
        NativeDatabase::create(&root.0.join("adaptive"), IndexOptions::COMPACT, opts()).unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let e4 = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    };
    let d4 = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    };
    let starts = [Start::Standard, e4.clone(), d4.clone()];
    let mut queries = Vec::new();
    for start in &starts {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                let mut q = query();
                q.position = Some(PositionQuery {
                    position: Position::Exact(start.clone()),
                    scope,
                    occurrences,
                });
                queries.push(q);
            }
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
        .configure_opening_cache(db.snapshot_id().unwrap(), &starts[..2], &c)
        .unwrap();
    let next = db
        .update_opening_cache_selection(sid, &[e4.clone(), d4.clone(), d4.clone()], &c)
        .unwrap();
    assert_eq!(results(&db), baseline);
    db.read(&c, |s| {
        assert_eq!(s.opening_cache_count()?, 2);
        assert_eq!(s.verify()?, 2);
        assert_eq!(s.explain(&queries[0])?["independent_opening_cache"], false);
        assert_eq!(s.explain(&queries[4])?["independent_opening_cache"], true);
        assert_eq!(s.explain(&queries[8])?["independent_opening_cache"], true);
        Ok(())
    })
    .unwrap();
    assert_eq!(
        db.update_opening_cache_selection(sid, &starts, &c),
        Err(Error::Conflict)
    );
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert_eq!(
        db.update_opening_cache_selection(next, &starts, &cancelled),
        Err(Error::Cancelled)
    );
    assert_eq!(db.snapshot_id().unwrap(), next);
    let mut record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    record.game.header.white_elo = Some(2450);
    let (next, _) = db
        .commit(next, vec![Mutation::ReplaceRecord(record)], &c)
        .unwrap();
    let changed = results(&db);
    let next = db.update_opening_cache_selection(next, &[d4], &c).unwrap();
    assert_eq!(results(&db), changed);
    assert_eq!(db.read(&c, |s| s.opening_cache_count()).unwrap(), 1);
    let next = db.update_opening_cache_selection(next, &[], &c).unwrap();
    assert_eq!(results(&db), changed);
    assert_eq!(db.read(&c, |s| s.opening_cache_count()).unwrap(), 0);
    let _ = db
        .update_opening_cache_selection(next, &starts, &c)
        .unwrap();
    assert_eq!(results(&db), changed);
    assert_eq!(db.read(&c, |s| s.verify()).unwrap(), 2);
    db.close();
}

/// Explicit CI qualification against the frozen developer-preview CLI.
/// The old process must finish before opening a new native handle.
#[test]
fn qualify_old_writer_preserves_native_receipts() {
    let Some(old) = std::env::var_os("PLYBYTE_OLD_PREVIEW_CLI") else {
        eprintln!("old CLI qualification requires PLYBYTE_OLD_PREVIEW_CLI");
        return;
    };
    let old = PathBuf::from(old);
    let root = scratch();
    let path = root.0.join("old-writer.pb");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, IndexOptions::PERSONAL, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let expected = db.snapshot_id().unwrap();
    let record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let key = MutationKey([79; 16]);
    let receipt = db
        .commit_idempotent(
            expected,
            key,
            vec![Mutation::InsertRecord(record.clone())],
            &c,
        )
        .unwrap();
    let cached = db
        .configure_opening_cache(receipt.snapshot, &[Start::Standard], &c)
        .unwrap();
    db.close();

    let command = |args: &[&std::ffi::OsStr]| {
        let output = std::process::Command::new(&old)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "legacy command failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    fn os(s: &str) -> &std::ffi::OsStr {
        std::ffi::OsStr::new(s)
    }
    // Use only supported old public operations. The old writer has no
    // knowledge of receipt keys and must leave them untouched.
    let _ = command(&[os("delete"), path.as_os_str(), os("2")]);
    let _ = command(&[os("verify"), path.as_os_str()]);
    let copy = root.0.join("old-compact.pb");
    let _ = command(&[os("compact"), path.as_os_str(), copy.as_os_str()]);
    for path in [&path, &copy] {
        let db = NativeDatabase::open(path, opts()).unwrap();
        let sid = db.snapshot_id().unwrap();
        assert_eq!(sid.source, cached.source);
        assert_eq!(sid.generation, cached.generation + 1);
        assert_eq!(
            db.read(&c, |s| s.mutation_receipt(key)).unwrap(),
            Some(receipt.clone())
        );
        assert_eq!(db.read(&c, |s| s.verify()).unwrap(), 2);
        assert_eq!(db.read(&c, |s| s.opening_cache_count()).unwrap(), 1);
        assert_eq!(
            db.commit_idempotent(
                expected,
                key,
                vec![Mutation::InsertRecord(record.clone())],
                &c
            )
            .unwrap(),
            receipt
        );
        assert_eq!(db.snapshot_id().unwrap(), sid);
        db.close();
    }
}

/// Isolated hosted Linux volume, never the server root filesystem.
/// The configured map is larger than the entire temporary filesystem.
#[cfg(target_os = "linux")]
#[test]
fn qualify_filesystem_exhaustion_preserves_durable_prefix() {
    let Some(volume) = std::env::var_os("PLYBYTE_FAULT_VOLUME") else {
        eprintln!("filesystem qualification requires isolated PLYBYTE_FAULT_VOLUME");
        return;
    };
    let volume = PathBuf::from(volume);
    let path = volume.join("filesystem-full.pb");
    assert!(!path.exists());
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, IndexOptions::COMPACT, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let expected = db.snapshot_id().unwrap();
    let template = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let mut large = template.clone();
    large
        .game
        .line
        .initial_comments
        .push("x".repeat(1024 * 1024));
    let key = MutationKey([80; 16]);
    let changes = (0..12)
        .map(|_| Mutation::InsertRecord(large.clone()))
        .collect();
    let error = db
        .commit_idempotent(expected, key, changes, &c)
        .unwrap_err();
    eprintln!("filesystem exhaustion error: {error:?}");
    // Official 1.0.x reports a partial write as MDB_SHORT_WRITE
    // (-30772). Heed currently exposes that newer error as an OS-style
    // Other code. Require independently measured volume exhaustion in
    // this arm rather than treating any IO error as a successful test.
    let free = std::process::Command::new("df")
        .args(["-B1", "--output=avail"])
        .arg(&volume)
        .output()
        .unwrap();
    assert!(free.status.success());
    let available: u64 = String::from_utf8(free.stdout)
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .parse()
        .unwrap();
    eprintln!("available volume bytes after failed commit: {available}");
    assert!(
        matches!(error, Error::Io(ref s) if s.contains("No space left on device") || s.contains("os error 28") || (s.contains("-30772") && available < 4096)),
        "expected actual filesystem exhaustion, got {error:?}, available={available}"
    );
    // Reopen after native failure; a failed commit need not leave the
    // current environment usable. Previously committed data must survive.
    db.close();
    let db = NativeDatabase::open(&path, opts()).unwrap();
    assert_eq!(db.snapshot_id().unwrap(), expected);
    db.read(&c, |s| {
        assert_eq!(s.verify()?, 2);
        assert_eq!(s.mutation_receipt(key)?, None);
        assert_eq!(s.record(GameId(1))?, template);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn canonical_session_identity_capabilities_and_scoped_cancellation() {
    use chessdb::query as q;
    use q::{Capabilities, QuerySession};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let root = scratch();
    let c = Cancel::default();
    let db =
        NativeDatabase::create(&root.0.join("session"), IndexOptions::PERSONAL, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    db.read(&c, |s| {
        fn canonical_snapshot(session: &impl QuerySession) -> chessdb::query::Snapshot {
            session.snapshot()
        }
        let shared_id: chessdb::GameId = GameId(1);
        let native_id: GameId = shared_id;
        assert_eq!(native_id, shared_id);
        assert_eq!(canonical_snapshot(s), s.id());
        assert!(QuerySession::capabilities(s).projection(q::Projection::Ids));
        assert!(!QuerySession::capabilities(s).projection(q::Projection::AllWitnesses));
        assert!(QuerySession::witness_capabilities(s).projection(q::Projection::AllWitnesses));

        let query = q::Query::new(q::Expr::True);
        let req = q::PageRequest::new(10).unwrap().with_total();
        let page = QuerySession::page(s, &query, &req, q::Cancellation::default())?;
        assert_eq!(page.ids, vec![GameId(1), GameId(2)]);
        assert_eq!(page.exact_total, Some(2));

        // The closure starts reporting cancellation after preflight, not
        // just before the operation. Native scans must keep polling it.
        let checks = AtomicUsize::new(0);
        let cancelled = || checks.fetch_add(1, Ordering::Relaxed) >= 2;
        assert!(matches!(
            QuerySession::page(s, &query, &req, q::Cancellation(Some(&cancelled))),
            Err(Error::Cancelled)
        ));
        assert!(checks.load(Ordering::Relaxed) > 2);

        let window = q::Window::new(
            1,
            40,
            1,
            MoveNumbering::Fen,
            q::VariationScope::AllVariations,
        )
        .unwrap();
        let atom = q::BoardAtom::Fragment(q::FragmentCondition::new(
            chessdb::parse::parse_fragment("Pe4").unwrap(),
        ));
        let witnesses = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(q::Expr::atom(atom), window).unwrap(),
        )))
        .with_projection(q::Projection::AllWitnesses);
        assert!(matches!(
            QuerySession::page(s, &witnesses, &req, q::Cancellation::default()),
            Err(Error::Unsupported(_))
        ));
        let evidence =
            QuerySession::record_witnesses(s, shared_id, &witnesses, q::Cancellation::default())?
                .unwrap();
        assert!(!evidence.is_empty());
        let checks = AtomicUsize::new(0);
        let cancelled = || checks.fetch_add(1, Ordering::Relaxed) >= 2;
        assert!(matches!(
            QuerySession::record_witnesses(
                s,
                shared_id,
                &witnesses,
                q::Cancellation(Some(&cancelled))
            ),
            Err(Error::Cancelled)
        ));
        assert!(checks.load(Ordering::Relaxed) > 2);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn canonical_metadata_pairs_eco_and_stored_name_parts() {
    use chessdb::{annotation as ann, query as q};
    use q::{Expr, MetadataAtom as M, RecordAtom as R};
    let root = scratch();
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &root.0.join("portable-metadata"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let (mut a, mut b) = db
        .read(&c, |s| Ok((s.record(GameId(1))?, s.record(GameId(2))?)))
        .unwrap();
    a.game.header.white_elo = Some(2399);
    a.game.header.black_elo = Some(2401);
    a.game.header.eco = Some("B20".into());
    a.attributes.eco = Some((120, 3));
    a.attributes.moves = Some(2);
    a.attributes.names[0].last = Some("González".into());
    a.attributes.names[0].first = Some("Ana".into());
    b.game.header.white_elo = None;
    b.game.header.black_elo = Some(4800);
    b.game.header.eco = Some("B20".into());
    b.attributes.eco = None;
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::ReplaceRecord(a), Mutation::ReplaceRecord(b)],
        &c,
    )
    .unwrap();
    let meta = |m| Expr::atom(R::Metadata(m));
    let mean = meta(M::RatingPair {
        relation: q::RatingRelation::Mean,
        range: q::Range::new(2400, 2400),
    });
    let gap = meta(M::RatingPair {
        relation: q::RatingRelation::WhiteMinusBlack,
        range: q::Range::new(-2, -2),
    });
    let absolute = meta(M::RatingPair {
        relation: q::RatingRelation::AbsoluteDifference,
        range: q::Range::new(2, 2),
    });
    let eco = |lo, hi| {
        meta(M::EcoRange(q::EcoRange {
            from: q::EcoCode { code: 120, sub: lo },
            to: q::EcoCode { code: 120, sub: hi },
        }))
    };
    let last = meta(M::Text {
        field: q::TextField::WhiteLastName,
        mode: chessdb::text::TextMatch::Exact,
        value: "GONZALEZ".into(),
    });
    let first = meta(M::Text {
        field: q::TextField::WhiteFirstName,
        mode: chessdb::text::TextMatch::Exact,
        value: "ANA".into(),
    });
    let reported = meta(M::Number {
        field: q::NumberField::ReportedMainlineMoves,
        min: Some(2),
        max: Some(2),
    });
    let plies = meta(M::Number {
        field: q::NumberField::MainlinePlies,
        min: Some(4),
        max: Some(4),
    });
    let note = Expr::atom(R::Annotation(ann::Predicate::new(
        ann::Scope::Any,
        ann::Criterion::Any,
    )));
    db.read(&c, |s| {
        let eval = |e| {
            Ok::<_, Error>(
                s.shared_query_page(&q::Query::new(e), &q::PageRequest::new(10).unwrap())?
                    .ids,
            )
        };
        for expr in [
            mean.clone(),
            gap,
            absolute,
            last.and(first),
            reported.and(plies),
            eco(Some(3), Some(3)),
            eco(Some(3), Some(3)).and(note),
        ] {
            assert_eq!(eval(expr)?, vec![GameId(1)]);
        }
        assert_eq!(eval(eco(None, None))?, vec![GameId(1), GameId(2)]);
        assert!(eval(eco(Some(3), Some(3)).negate())?.is_empty());
        assert!(eval(mean.negate())?.is_empty());
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn canonical_query_uses_public_pinned_reader() {
    use plybyte::query as q;
    let root = scratch();
    let c = Cancel::default();
    let db =
        NativeDatabase::create(&root.0.join("shared"), IndexOptions::PERSONAL, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let window = q::Window::new(
        1,
        40,
        1,
        MoveNumbering::Fen,
        q::VariationScope::AllVariations,
    )
    .unwrap();
    let atom = q::BoardAtom::Fragment(q::FragmentCondition::new(
        chessdb::parse::parse_fragment("Pe4").unwrap(),
    ));
    let query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(q::Expr::atom(atom), window).unwrap(),
    )));
    db.read(&c, |s| {
        let page = s.shared_query_page(&query, &q::PageRequest::new(10).unwrap())?;
        let ordinary = advanced::FragmentQuery {
            look_for: advanced::parse_fragment("Pe4").unwrap(),
            scope: Scope::AllVariations,
            ..Default::default()
        };
        let mut expected = Vec::new();
        s.fragment(
            &ordinary,
            &Filter::All,
            &advanced::Criteria::default(),
            Occurrences::All,
            |id, _| {
                expected.push(id);
                Ok(())
            },
        )?;
        assert!(!expected.is_empty());
        assert_eq!(page.ids, expected);
        for id in page.ids {
            assert!(!s
                .shared_record_witnesses(
                    id,
                    &query.clone().with_projection(q::Projection::AllWitnesses)
                )?
                .unwrap()
                .is_empty());
        }
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_native_metadata_pages_and_borrowed_access() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-metadata"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    // Set a genuine missing Site rather than relying on PGN defaults.
    let sid = db.snapshot_id().unwrap();
    let mut record = db.read(&c, |s| s.record(GameId(2))).unwrap();
    record.game.header.site.name = None;
    record.game.header.event.name = Some("Site".into());
    db.commit(sid, vec![Mutation::ReplaceRecord(record)], &c)
        .unwrap();
    let text = |field, value: &str| {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field,
            mode: chessdb::text::TextMatch::Exact,
            value: value.into(),
        }))
    };
    let event = text(q::TextField::Event, "Site");
    let site = text(q::TextField::Site, "Site");
    let missing = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Missing(
        q::Field::Text(q::TextField::Site),
    )));
    let first = db
        .read(&c, |s| {
            let request = q::PageRequest::new(1).unwrap().with_total();
            let query = q::Query::new(event.clone().or(site.clone()));
            let first = s.shared_query_page(&query, &request)?;
            assert_eq!(first.ids, vec![chessdb::GameId(1)]);
            assert_eq!(first.exact_total, Some(2));
            let next = first.next.clone().unwrap();
            let second = s.shared_query_page(
                &query,
                &q::PageRequest::new(1)
                    .unwrap()
                    .after(next.clone())
                    .with_total(),
            )?;
            assert_eq!(second.ids, vec![chessdb::GameId(2)]);
            assert_eq!(second.exact_total, Some(2));
            assert!(second.next.is_none());
            assert!(matches!(
                s.shared_query_page(
                    &q::Query::new(q::Expr::True),
                    &q::PageRequest::new(1).unwrap().after(next.clone())
                ),
                Err(Error::Invalid(_))
            ));
            let find = q::Query::new(event.clone().and(missing));
            assert_eq!(
                s.shared_query_page(&find, &request)?.ids,
                vec![chessdb::GameId(2)]
            );
            let no = q::Query::new(site.clone().negate());
            assert!(s.shared_query_page(&no, &request)?.ids.is_empty());
            let header = BorrowedRecords::header(s, chessdb::GameId(1))?;
            assert_eq!(header.names[2], Some("Test"));
            assert_eq!(header.names[3], Some("Site"));
            let mut scratch = ();
            {
                let record = BorrowedRecords::record(s, chessdb::GameId(1), &mut scratch)?;
                assert_eq!(
                    record.mainline().collect::<Vec<_>>(),
                    s.mainline(GameId(1))?.moves().collect::<Vec<_>>()
                );
            }
            let mut variants = 0;
            BorrowedVariations::visit_variations(
                s,
                chessdb::GameId(1),
                &mut scratch,
                |path, line| {
                    assert_eq!(path, &[0, 0]);
                    assert_eq!(line.moves().count(), 2);
                    variants += 1;
                    Ok(())
                },
            )?;
            assert_eq!(variants, 1);
            Ok(next)
        })
        .unwrap();
    let sid = db.snapshot_id().unwrap();
    db.commit(sid, vec![Mutation::Delete(GameId(2))], &c)
        .unwrap();
    db.read(&c, |s| {
        let query = q::Query::new(event.or(site));
        assert_eq!(
            s.shared_query_page(&query, &q::PageRequest::new(1).unwrap().after(first)),
            Err(Error::StaleCursor)
        );
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_query_native_mainline_independent_and_simultaneous() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-replay"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Independent"]
[Result "*"]

1. e4 d5 2. exd5 Qxd5 *

[Event "Independent longer"]
[Result "*"]

1. e4 d5 2. exd5 Qxd5 3. c4 Qd8 *

[Event "No capture"]
[Result "*"]

1. e4 e5 *
"#;
    db.import_pgn(Input::new(pgn), 3, &c).unwrap();
    let w = q::Window::new(
        1,
        40,
        1,
        MoveNumbering::Relative,
        q::VariationScope::Mainline,
    )
    .unwrap();
    let e4 = q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
        chessdb::parse::parse_fragment("Pe4").unwrap(),
    )));
    let seven = q::Expr::atom(q::BoardAtom::RoleCount {
        color: gigachess::Color::White,
        role: gigachess::Role::Pawn,
        min: 7,
        max: 7,
    })
    .and(q::Expr::atom(q::BoardAtom::RoleCount {
        color: gigachess::Color::Black,
        role: gigachess::Role::Pawn,
        min: 7,
        max: 7,
    }));
    let exists = |expr| {
        q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(expr, w).unwrap(),
        ))
    };
    let independent = q::Query::new(exists(e4.clone()).and(exists(seven.clone())));
    let simultaneous = q::Query::new(exists(e4.and(seven.clone())));
    let absence = q::Query::new(exists(seven.clone()).negate());
    db.read(&c, |s| {
        let req = q::PageRequest::new(10).unwrap().with_total();
        let ids = |query: &q::Query| {
            s.shared_query_page(query, &req)
                .map(|p| p.ids.iter().map(|id| id.0).collect::<Vec<_>>())
        };
        assert_eq!(ids(&independent)?, vec![1, 2]);
        assert!(ids(&simultaneous)?.is_empty());
        assert_eq!(ids(&absence)?, vec![3]);
        let projected = independent
            .clone()
            .with_projection(q::Projection::FirstWitnessPerClause);
        let hits = s.shared_record_witnesses(GameId(1), &projected)?.unwrap();
        assert_eq!(
            hits.iter().map(|h| (h.clause, h.ply)).collect::<Vec<_>>(),
            vec![(0, 1), (1, 4)]
        );
        assert!(hits.iter().all(|h| h.borrowed().well_formed()));
        assert!(s
            .shared_record_witnesses(GameId(1), &simultaneous)?
            .is_none());
        assert_eq!(
            s.shared_record_witnesses(GameId(3), &absence)?,
            Some(vec![])
        );
        let variant = q::Window::new(
            1,
            40,
            1,
            MoveNumbering::Relative,
            q::VariationScope::AllVariations,
        )
        .unwrap();
        let unsupported = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(seven, variant).unwrap(),
        )));
        assert_eq!(ids(&unsupported)?, vec![1, 2]);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_query_native_variations_preserve_paths_and_persistence() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-variation"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let query = |piece, scope, length| {
        let w = q::Window::new(1, 40, length, MoveNumbering::Relative, scope).unwrap();
        q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
                    chessdb::parse::parse_fragment(piece).unwrap(),
                ))),
                w,
            )
            .unwrap(),
        )))
    };
    db.read(&c, |s| {
        let main = query("Pd4", q::VariationScope::Mainline, 2);
        let all = query("Pd4", q::VariationScope::AllVariations, 2);
        let req = q::PageRequest::new(10).unwrap().with_total();
        assert_eq!(
            s.shared_query_page(&main, &req)?.ids,
            vec![chessdb::GameId(2)]
        );
        assert_eq!(
            s.shared_query_page(&all, &req)?.ids,
            vec![chessdb::GameId(1), chessdb::GameId(2)]
        );
        let all = all.with_projection(q::Projection::AllWitnesses);
        let hits = s.shared_record_witnesses(GameId(1), &all)?.unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (
                &hits[0].variation,
                hits[0].ply,
                hits[0].start_ply,
                hits[0].next
            ),
            (&vec![0, 0], 2, 1, None)
        );
        let root_query = query("Pe2", q::VariationScope::AllVariations, 1)
            .with_projection(q::Projection::AllWitnesses);
        let hits = s.shared_record_witnesses(GameId(1), &root_query)?.unwrap();
        assert_eq!(
            hits.iter()
                .map(|h| (h.variation.clone(), h.ply))
                .collect::<Vec<_>>(),
            vec![
                (vec![], 0),
                (vec![0, 0], 0),
                (vec![0, 0], 1),
                (vec![0, 0], 2)
            ]
        );
        let first = root_query.with_projection(q::Projection::FirstWitnessPerClause);
        let hits = s.shared_record_witnesses(GameId(1), &first)?.unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].variation.is_empty());
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_exact_and_terminal_native_replay() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-exact-terminal"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Mate"]
[Result "0-1"]

1. f3 e5 2. g4 Qh4# 0-1

[Event "Quiet"]
[Result "*"]

1. e4 e5 *
"#;
    db.import_pgn(Input::new(pgn), 2, &c).unwrap();
    let initial = q::ExactPosition::from_board(&gigachess::Board::startpos());
    let w = q::Window::new(
        1,
        1,
        1,
        MoveNumbering::Relative,
        q::VariationScope::Mainline,
    )
    .unwrap();
    let exact = q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(q::Expr::atom(q::BoardAtom::Exact(initial)), w).unwrap(),
    ));
    let mate = q::Expr::atom(q::RecordAtom::Terminal(chessdb::metadata::Ending::Mate));
    db.read(&c, |s| {
        let req = q::PageRequest::new(10).unwrap().with_total();
        let ids = |expr| {
            s.shared_query_page(&q::Query::new(expr), &req)
                .map(|p| p.ids.iter().map(|i| i.0).collect::<Vec<_>>())
        };
        assert_eq!(ids(exact.clone())?, vec![1, 2]);
        assert_eq!(ids(exact.clone().and(mate.clone()))?, vec![1]);
        assert_eq!(ids(exact.and(mate.negate()))?, vec![2]);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_measured_resume_and_header_decision() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-measured"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    db.read(&c, |s| {
        let all = q::Query::new(q::Expr::True);
        let first = s.shared_query_page_measured(&all, &q::PageRequest::new(1).unwrap())?;
        assert_eq!(first.diagnostics.eligible_headers, 2);
        let req = q::PageRequest::new(1)
            .unwrap()
            .after(first.page.next.unwrap());
        let second = s.shared_query_page_measured(&all, &req)?;
        assert_eq!(second.page.ids, vec![chessdb::GameId(2)]);
        assert!(second.diagnostics.resumed_id_scan);
        assert_eq!(second.diagnostics.eligible_headers, 1);
        let counted = s.shared_query_page_measured(&all, &req.with_total())?;
        assert!(!counted.diagnostics.resumed_id_scan);
        assert_eq!(counted.page.exact_total, Some(2));
        let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field: q::TextField::Event,
            mode: chessdb::text::TextMatch::Exact,
            value: "never matches".into(),
        }));
        let mate = q::Expr::atom(q::RecordAtom::Terminal(chessdb::metadata::Ending::Mate));
        let measured = s.shared_query_page_measured(
            &q::Query::new(event.and(mate)),
            &q::PageRequest::new(10).unwrap().with_total(),
        )?;
        assert_eq!(measured.page.exact_total, Some(0));
        assert_eq!(measured.diagnostics.header_rejected, 2);
        assert_eq!(measured.diagnostics.replayed_records, 0);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn reference_id_pages_match_unindexed_rows_and_preserve_old_offset_cursors() {
    use sha2::{Digest, Sha256};
    let root = scratch();
    let c = Cancel::default();
    let db =
        NativeDatabase::create(&root.0.join("page.db"), IndexOptions::COMPACT, opts()).unwrap();
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let metadata = Query {
        filter: Filter::All,
        position: None,
        sort: Sort::Id,
    };
    let partial = Query {
        position: Some(PositionQuery {
            position: Position::Partial {
                masks: vec![],
                turn: Some(1),
            },
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        ..metadata.clone()
    };
    let filtered = Query {
        filter: Filter::Text {
            field: Field::EitherPlayer,
            mode: TextMatch::Contains,
            value: "Beta".into(),
        },
        ..metadata.clone()
    };
    let queries = [metadata, partial, filtered];
    let before = db
        .read(&c, |s| {
            queries
                .iter()
                .map(|q| {
                    s.page(
                        q,
                        &PageRequest {
                            limit: 1,
                            after: None,
                            exact_total: false,
                        },
                    )
                })
                .collect::<Result<Vec<_>>>()
        })
        .unwrap();
    db.set_indexes(db.snapshot_id().unwrap(), IndexOptions::REFERENCE, &c)
        .unwrap();
    db.read(&c, |s| {
        for (q, expected) in queries.iter().zip(before) {
            let p = PageRequest {
                limit: 1,
                after: None,
                exact_total: false,
            };
            assert_eq!(s.explain(q)?["page_strategy"], "ordered-scan-page");
            let first = s.page(q, &p)?;
            assert_eq!(first.rows, expected.rows);
            assert_eq!(first.exact_total, None);
            // Previous Reference fallback used offset=1, same query hash.
            let mut opaque = b"MUTPAGE1".to_vec();
            opaque.extend(Sha256::digest(serde_json::to_vec(q).unwrap()));
            opaque.extend(1u64.to_le_bytes());
            let old = Cursor {
                snapshot: s.id(),
                opaque,
            };
            assert_eq!(first.next, Some(old.clone()));
            let second = s.page(
                q,
                &PageRequest {
                    after: Some(old),
                    exact_total: true,
                    ..p
                },
            )?;
            assert_eq!(second.rows[0].header.id, GameId(2));
            assert_eq!(second.next, None);
            assert_eq!(second.exact_total, Some(2));
        }
        assert_eq!(s.explain(&query())?["page_strategy"], "exact-posting-page");
        let sorted = Query {
            position: None,
            sort: Sort::YearDescending,
            ..query()
        };
        assert_eq!(s.explain(&sorted)?["page_strategy"], "full-sorted-result");
        Ok(())
    })
    .unwrap();
}

#[test]
fn shared_opening_explorer_first_mainline_terminal_and_ranked_snapshot() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-explorer"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Repeated"]
[Date "2024.01.??"]
[WhiteElo "2100"]
[BlackElo "2000"]
[Result "1-0"]

1. Nf3 (1. e4 e5) Nf6 2. Ng1 Ng8 3. e4 1-0

[Event "Quiet"]
[Date "2024.02.??"]
[WhiteElo "2200"]
[Result "1/2-1/2"]

1. e4 e5 1/2-1/2

[Event "Terminal"]
[Date "2024.03.??"]
[BlackElo "2300"]
[Result "*"]

*
"#;
    db.import_pgn(Input::new(pgn), 3, &c).unwrap();
    let board = gigachess::Board::startpos();
    let target = q::ExactPosition::from_board(&board);
    let query = q::Query::new(q::Expr::True).with_sort(q::Sort::WhiteEloDescending);
    let req = q::PageRequest::new(1).unwrap().with_total();
    let cursor = db
        .read(&c, |s| {
            let page = s.shared_opening_page(&query, &target, &req)?;
            assert_eq!(page.total, 3);
            assert_eq!(page.page.ids, vec![chessdb::GameId(2)]);
            assert_eq!(page.rows.len(), 1);
            assert_eq!(page.rows[0].id, chessdb::GameId(2));
            assert_eq!(page.rows[0].ply, 0);

            assert_eq!(page.page.exact_total, Some(3));
            let statistics = s.shared_opening_statistics(&query, &target)?;
            assert_eq!(statistics.total, page.total);
            assert_eq!(s.shared_opening_count(&query, &target)?, page.total);
            assert_eq!(s.shared_query_count(&query)?, 3);
            let counted = s.shared_query_page(&query, &q::PageRequest::count_only())?;
            assert!(counted.ids.is_empty());
            assert!(counted.next.is_none());
            assert_eq!(counted.exact_total, Some(3));

            assert_eq!(statistics.continuations, page.continuations);
            assert!(statistics.matches(
                page.snapshot,
                &query.clone().with_sort(q::Sort::DateDescending),
                &target
            ));
            let rows = s.shared_opening_rows(&query, &target, &req)?;
            assert_eq!(rows.rows, page.rows);
            assert_eq!(rows.page, page.page);
            let id_query = query.clone().with_sort(q::Sort::Id);
            let mut all = Vec::new();
            let mut request = q::PageRequest::new(1).unwrap();
            loop {
                let rows = s.shared_opening_rows(&id_query, &target, &request)?;
                assert!(rows.page.exact_total.is_none());
                all.extend(rows.rows.into_iter().map(|r| r.id));
                if let Some(cursor) = rows.page.next {
                    request = q::PageRequest::new(1).unwrap().after(cursor);
                } else {
                    break;
                }
            }
            assert_eq!(
                all,
                vec![chessdb::GameId(1), chessdb::GameId(2), chessdb::GameId(3)]
            );

            let nf3 = s.header(GameId(1))?;
            assert_eq!(nf3.white_elo, Some(2100));
            let g1 = s.game(GameId(1))?;
            let g2 = s.game(GameId(2))?;
            let one = &page.continuations[&Some(g1.line.moves[0].word)];
            let two = &page.continuations[&Some(g2.line.moves[0].word)];
            assert_eq!(
                (one.count, one.white_wins, one.rating_sum, one.rating_count),
                (1, 1, [2100, 2000], [1, 1])
            );
            assert_eq!(
                (two.count, two.draws, two.rating_sum, two.rating_count),
                (1, 1, [2200, 0], [1, 0])
            );
            let term = &page.continuations[&None];
            assert_eq!(
                (
                    term.count,
                    term.unfinished,
                    term.rating_sum,
                    term.rating_count
                ),
                (1, 1, [0, 2300], [0, 1])
            );
            let cursor = page.page.next.clone().unwrap();
            let next = s.shared_opening_page(
                &query,
                &target,
                &q::PageRequest::new(1).unwrap().after(cursor.clone()),
            )?;
            assert_eq!(next.page.ids, vec![chessdb::GameId(1)]);
            assert_eq!(next.continuations, page.continuations);
            let mut after_e4 = board;
            after_e4
                .play_checkered(gigachess::Move::from_word(g2.line.moves[0].word))
                .unwrap();
            let other = q::ExactPosition::from_board(&after_e4);
            assert!(s
                .shared_opening_page(
                    &query,
                    &other,
                    &q::PageRequest::new(1).unwrap().after(cursor.clone())
                )
                .is_err());
            let e4 = s.shared_opening_page(&query, &other, &req)?;
            assert_eq!(e4.total, 2);
            assert_eq!(e4.rows[0].ply, 1);
            assert_eq!(e4.rows[0].next, Some(g2.line.moves[1].word));

            assert_eq!(e4.continuations[&None].white_wins, 1);
            assert_eq!(e4.continuations[&Some(g2.line.moves[1].word)].draws, 1);
            let rating = |field| {
                q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
                    field,
                    min: Some(2150),
                    max: None,
                }))
            };
            let either = q::Query::new(
                rating(q::NumberField::WhiteElo).or(rating(q::NumberField::BlackElo)),
            );
            assert_eq!(s.shared_opening_page(&either, &target, &req)?.total, 2);
            let both = q::Query::new(
                rating(q::NumberField::WhiteElo).and(rating(q::NumberField::BlackElo)),
            );
            assert_eq!(s.shared_opening_page(&both, &target, &req)?.total, 0);
            Ok(cursor)
        })
        .unwrap();
    let sid = db.snapshot_id().unwrap();
    db.commit(sid, vec![Mutation::Delete(GameId(3))], &c)
        .unwrap();
    assert!(matches!(
        db.read(&c, |s| s.shared_opening_page(
            &query,
            &target,
            &q::PageRequest::new(1).unwrap().after(cursor)
        )),
        Err(Error::StaleCursor)
    ));
    db.close();
}

#[test]
fn shared_material_independent_and_simultaneous_native() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-material"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    db.import_pgn(Input::new("[Event \"Captures\"]\n[Result \"*\"]\n\n1. e4 d5 2. exd5 Qxd5 *\n\n[Event \"Quiet\"]\n[Result \"*\"]\n\n1. e4 e5 *\n"),2,&c).unwrap();
    let side = |n| q::SideMaterial {
        pawns: Some(q::Count::exactly(n)),
        ..Default::default()
    };
    let material = q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
        white: side(7),
        black: side(7),
        ..Default::default()
    }));
    let position = q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
        chessdb::parse::parse_fragment("Pe4").unwrap(),
    )));
    let exists = |expr| {
        q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                expr,
                q::Window::new(
                    1,
                    40,
                    1,
                    MoveNumbering::Relative,
                    q::VariationScope::Mainline,
                )
                .unwrap(),
            )
            .unwrap(),
        ))
    };
    let independent = exists(material.clone()).and(exists(position.clone()));
    let simultaneous = exists(material.and(position));
    db.read(&c, |s| {
        let req = q::PageRequest::new(10).unwrap().with_total();
        assert_eq!(
            s.shared_query_page(&q::Query::new(independent.clone()), &req)?
                .ids,
            vec![chessdb::GameId(1)]
        );
        assert!(s
            .shared_query_page(&q::Query::new(simultaneous), &req)?
            .ids
            .is_empty());
        let hits = s
            .shared_record_witnesses(
                GameId(1),
                &q::Query::new(independent).with_projection(q::Projection::FirstWitnessPerClause),
            )?
            .unwrap();
        assert_eq!(
            hits.iter().map(|w| (w.clause, w.ply)).collect::<Vec<_>>(),
            vec![(1, 1), (0, 4)]
        );
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_explorer_selective_postings_equal_native_replay() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-explorer-posting"),
        IndexOptions::REFERENCE,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Repeated"]
[WhiteElo "2100"]
[BlackElo "2000"]
[Result "*"]

1. e4 Nf6 2. Nf3 Ng8 3. Ng1 *

[Event "Quiet"]
[WhiteElo "2200"]
[Result "*"]

1. e4 *

[Event "Other"]
[Result "*"]

1. d4 *

[Event "Other"]
[Result "*"]

1. c4 *

[Event "Other"]
[Result "*"]

1. Nf3 *
"#;
    db.import_pgn(Input::new(pgn), 5, &c).unwrap();
    db.read(&c, |s| {
        let g = s.game(GameId(1))?;
        let mut b = gigachess::Board::startpos();
        b.play_checkered(gigachess::Move::from_word(g.line.moves[0].word))
            .unwrap();
        let target = q::ExactPosition::from_board(&b);
        let query = q::Query::new(q::Expr::True).with_sort(q::Sort::StrongestDescending);
        let req = q::PageRequest::new(1).unwrap().with_total();
        let (indexed, used_postings, examined) =
            s.shared_opening_page_measured(&query, &target, &req)?;
        assert!(used_postings);
        assert_eq!(examined, 2);
        let replay = s.shared_opening_page_replay_control(&query, &target, &req)?;
        assert_eq!(indexed, replay);
        assert_eq!(indexed.total, 2);
        assert_eq!(s.shared_opening_count(&query, &target)?, 2);
        let (_, used_postings, examined) = s.shared_opening_page_measured(
            &query.clone().with_sort(q::Sort::Id),
            &target,
            &q::PageRequest::count_only(),
        )?;
        assert!(used_postings);
        assert_eq!(examined, 2);

        assert_eq!(indexed.rows[0].id, chessdb::GameId(2));
        assert_eq!(indexed.rows[0].ply, 1);
        assert_eq!(indexed.rows[0].next, None);
        let req = q::PageRequest::new(1)
            .unwrap()
            .after(indexed.page.next.unwrap());
        let next = s.shared_opening_page(&query, &target, &req)?;
        assert_eq!(
            next,
            s.shared_opening_page_replay_control(&query, &target, &req)?
        );
        assert_eq!(next.rows[0].ply, 1);
        assert_eq!(next.rows[0].next, Some(g.line.moves[1].word));
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_explorer_adaptive_metadata_first_preserves_exact_results() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("adaptive-explorer"),
        IndexOptions::REFERENCE,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let a = "[Event \"E4\"]\n[Date \"2000.01.01\"]\n[Result \"*\"]\n\n1. e4 *\n\n";
    let b = "[Event \"D4\"]\n[Date \"2000.01.01\"]\n[Result \"*\"]\n\n1. d4 *\n\n";
    let mut pgn = String::new();
    for i in 0..4096 {
        pgn.push_str(if i % 2 == 0 { a } else { b });
    }
    assert_eq!(
        db.import_pgn(Input::new(&pgn), 128, &c).unwrap().committed,
        4096
    );
    db.read(&c, |s| {
        let game = s.game(GameId(1))?;
        let mut board = gigachess::Board::startpos();
        board
            .play_checkered(gigachess::Move::from_word(game.line.moves[0].word))
            .unwrap();
        let target = q::ExactPosition::from_board(&board);
        let req = q::PageRequest::new(10).unwrap().with_total();
        let all = q::Query::new(q::Expr::True);
        let (indexed, used, examined) = s.shared_opening_page_measured(&all, &target, &req)?;
        assert!(used);
        assert_eq!(examined, 2048);
        assert_eq!(
            indexed,
            s.shared_opening_page_replay_control(&all, &target, &req)?
        );
        let only_recent = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
            q::MetadataAtom::Number {
                field: q::NumberField::Year,
                min: Some(2020),
                max: None,
            },
        )));
        let (filtered, used, examined) =
            s.shared_opening_page_measured(&only_recent, &target, &req)?;
        assert!(!used);
        assert_eq!(examined, 4096);
        assert_eq!(filtered.total, 0);
        assert_eq!(
            filtered,
            s.shared_opening_page_replay_control(&only_recent, &target, &req)?
        );
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn shared_root_fast_path_respects_custom_starts_and_wire_cursor() {
    use plybyte::query as q;
    let root = scratch();
    let db = NativeDatabase::create(&root.0.join("custom-root"), IndexOptions::PERSONAL, opts())
        .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Standard"]
[Result "*"]

1. e4 *

[Event "Custom root"]
[SetUp "1"]
[FEN "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 20"]
[Result "*"]

20. d4 *

[Event "Other start"]
[SetUp "1"]
[FEN "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"]
[Result "*"]

1... e5 *
"#;
    assert_eq!(db.import_pgn(Input::new(pgn), 3, &c).unwrap().committed, 3);
    let target = q::ExactPosition::from_board(&gigachess::Board::startpos());
    let query = q::Query::new(q::Expr::True);
    let bytes = db
        .read(&c, |s| {
            assert_ne!(s.game(GameId(2))?.start, Start::Standard);
            let req = q::PageRequest::new(1).unwrap().with_total();
            let auto = s.shared_opening_page(&query, &target, &req)?;
            assert_eq!(
                auto,
                s.shared_opening_page_replay_control(&query, &target, &req)?
            );
            assert_eq!(auto.total, 2);
            assert_eq!(auto.rows[0].id, chessdb::GameId(1));
            assert_eq!(auto.rows[0].ply, 0);
            assert_eq!(s.shared_opening_count(&query, &target)?, 2);
            let bytes = auto.page.next.unwrap().encode().unwrap();
            let sid = s.id();
            let cursor = q::Cursor::decode(
                &bytes,
                q::Snapshot {
                    source: sid.source,
                    generation: sid.generation,
                },
                &query,
                Some(&target),
            )
            .unwrap();
            let next = s.shared_opening_rows(
                &query,
                &target,
                &q::PageRequest::new(1).unwrap().after(cursor),
            )?;
            assert_eq!(next.rows[0].id, chessdb::GameId(2));
            assert_eq!(next.rows[0].ply, 0);
            assert!(next.page.next.is_none());
            Ok(bytes)
        })
        .unwrap();
    db.commit(
        db.snapshot_id().unwrap(),
        vec![Mutation::Delete(GameId(3))],
        &c,
    )
    .unwrap();
    let sid = db.snapshot_id().unwrap();
    assert_eq!(
        q::Cursor::decode(
            &bytes,
            q::Snapshot {
                source: sid.source,
                generation: sid.generation
            },
            &query,
            Some(&target)
        ),
        Err(q::QueryError::StaleCursor)
    );
    db.close();
}

#[test]
fn shared_annotation_scope_absence_and_combined_queries() {
    use plybyte::query::{
        self as q,
        annotation::{Criterion, Kind, Predicate, Scope},
    };
    let root = scratch();
    let db = NativeDatabase::create(
        &root.0.join("shared-annotations"),
        IndexOptions::PERSONAL,
        opts(),
    )
    .unwrap();
    let c = Cancel::default();
    let pgn = r#"[Event "Annotated"]
[Result "*"]

{root note} 1. e4 $1 {main note} (1. d4 $2 {branch note} d5) e5 *

[Event "Quiet"]
[Result "*"]

1. d4 d5 *

[Event "Other"]
[Result "*"]

1. e4 {another main note} e5 *
"#;
    assert_eq!(db.import_pgn(Input::new(pgn), 3, &c).unwrap().committed, 3);
    let atom = |scope, criterion| {
        q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)))
    };
    let text = |value: &str| Criterion::Text {
        value: value.into(),
        mode: chessdb::text::TextMatch::Contains,
    };
    db.read(&c, |s| {
        let ids = |e| -> plybyte_core::Result<Vec<u64>> {
            Ok(s.shared_query_page(
                &q::Query::new(e),
                &q::PageRequest::new(20).unwrap().with_total(),
            )?
            .ids
            .into_iter()
            .map(|id| id.0)
            .collect())
        };
        assert_eq!(ids(atom(Scope::Any, Criterion::Any))?, vec![1, 3]);
        assert_eq!(ids(atom(Scope::Any, Criterion::Any).negate())?, vec![2]);
        assert_eq!(
            ids(atom(Scope::Any, Criterion::Kind(Kind::Text)))?,
            vec![1, 3]
        );
        assert_eq!(
            ids(atom(Scope::MainlineMove, Criterion::Symbol(1)))?,
            vec![1]
        );
        assert_eq!(
            ids(atom(Scope::VariationMove, Criterion::Symbol(2)))?,
            vec![1]
        );
        assert_eq!(
            ids(atom(Scope::Any, Criterion::Symbol(999)).negate())?,
            vec![1, 2, 3]
        );
        assert_eq!(ids(atom(Scope::Initial, text("root note")))?, vec![1]);
        assert_eq!(
            ids(atom(Scope::VariationMove, text("branch note")))?,
            vec![1]
        );
        assert!(ids(atom(Scope::MainlineMove, text("branch note")))?.is_empty());
        assert_eq!(ids(atom(Scope::Any, Criterion::WholeWord("note".into())))?, vec![1, 3]);
        assert!(ids(atom(Scope::Any, Criterion::WholeWord("not".into())))?.is_empty());
        let mut branch = false;
        let mut text_count = 0;
        assert!(s.visit_shared_annotations(GameId(1), q::annotation::Demand::ALL, |a| {
            use q::annotation::{Attachment, Value};
            if let Value::Text(t) = a.value {
                text_count += 1;
                if t == "branch note" {
                    assert!(matches!(a.attachment, Attachment::Move { path, ply: 1, .. } if path == [0, 0]));
                    branch = true;
                }
            }
            Ok(())
        })?);
        assert!(branch);
        assert_eq!(text_count, 3);
        let mut kinds = 0;
        assert!(s.visit_shared_annotations(GameId(1), q::annotation::Demand::default(), |a| {
            assert!(matches!(a.value, q::annotation::Value::Kind(_)));
            kinds += 1;
            Ok(())
        })?);
        assert_eq!(kinds, 5);
        assert!(s.visit_shared_annotations(GameId(2), q::annotation::Demand::ALL, |_| panic!("empty record has no notes"))?);
        let combined = atom(Scope::Any, text("main note")).and(q::Expr::atom(
            q::RecordAtom::Metadata(q::MetadataAtom::Text {
                field: q::TextField::Event,
                mode: chessdb::text::TextMatch::Exact,
                value: "Annotated".into(),
            }),
        ));
        let measured = s.shared_query_page_measured(
            &q::Query::new(combined),
            &q::PageRequest::new(20).unwrap().with_total(),
        )?;
        assert_eq!(measured.page.ids, vec![chessdb::GameId(1)]);
        assert_eq!(measured.diagnostics.replayed_records, 0);
        assert!(!measured.diagnostics.header_only);
        let query = q::Query::new(atom(Scope::Any, text("main note")));
        let first = s.shared_query_page(&query, &q::PageRequest::new(1).unwrap().with_total())?;
        assert_eq!(first.exact_total, Some(2));
        let wire = first.next.unwrap().encode().unwrap();
        let snapshot = q::Snapshot {
            source: s.id().source,
            generation: s.id().generation,
        };
        let cursor = q::Cursor::decode(&wire, snapshot, &query, None).unwrap();
        assert_eq!(
            s.shared_query_page(&query, &q::PageRequest::new(1).unwrap().after(cursor))?
                .ids,
            vec![chessdb::GameId(3)]
        );
        assert!(matches!(
            s.shared_query_page(
                &q::Query::new(atom(Scope::Record, Criterion::Any)),
                &q::PageRequest::new(1).unwrap()
            ),
            Err(plybyte_core::Error::Unsupported(_))
        ));
        assert!(matches!(
            s.shared_query_page(
                &q::Query::new(atom(Scope::Any, Criterion::Kind(Kind::Training))),
                &q::PageRequest::new(1).unwrap()
            ),
            Err(plybyte_core::Error::Unsupported(_))
        ));
        Ok(())
    })
    .unwrap();
    db.close();
}
