//! Research-only native transaction and footprint qualification.
use plybyte_core::{Cancel, GameId, Scope, Start};
use plybyte_index::Index;
use plybyte_native::{
    unified_api::{Mutation, MutationKey},
    NativeDatabase, NativeOptions,
};
use serde_json::json;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
fn fen(s: &str) -> Start {
    Start::Fen {
        fen: s.into(),
        chess960: false,
    }
}
fn oracle(
    s: &plybyte_native::ReadSnapshot<'_>,
    targets: &[Start],
    c: &Cancel,
) -> plybyte_core::Result<Vec<Vec<GameId>>> {
    let ks = targets
        .iter()
        .map(Index::compact_key)
        .collect::<plybyte_core::Result<Vec<_>>>()?;
    let mut out = vec![Vec::new(); ks.len()];
    s.visit(|r| {
        let mut seen = BTreeSet::new();
        Index::visit_game_positions(&r.game, Scope::AllVariations, c, |k, _| {
            seen.insert(k);
            Ok(())
        })?;
        for (i, k) in ks.iter().enumerate() {
            if seen.contains(k) {
                out[i].push(r.game.header.id);
            }
        }
        Ok(())
    })?;
    Ok(out)
}
fn check(
    db: &NativeDatabase,
    targets: &[Start],
    c: &Cancel,
    metadata: bool,
    summary: bool,
) -> Vec<Vec<GameId>> {
    db.read(c, |s| {
        assert_eq!(s.verify()?, s.verify_research_hybrid()?);
        if metadata {
            assert_eq!(s.verify()?, s.verify_research_metadata()?);
        }
        if summary {
            assert_eq!(s.verify()?, s.verify_research_summary()?);
        }
        let expected = oracle(s, targets, c)?;
        for (target, ids) in targets.iter().zip(&expected) {
            assert_eq!(s.research_hybrid_memberships(target)?.as_ref(), Some(ids));
        }
        let target = chessdb::query::ExactPosition::from_board(&targets[1].board()?);
        let query = chessdb::query::Query::new(chessdb::query::Expr::True);
        let req = chessdb::query::PageRequest::new(25).unwrap().with_total();
        let (indexed, used, _) = s.shared_opening_hybrid_screen(
            &query,
            &target,
            &req,
            chessdb_exec::query::ExplorerOutput::Combined,
        )?;
        assert!(used, "expected hot mainline row route");
        assert_eq!(
            indexed,
            s.shared_opening_page_replay_control(&query, &target, &req)?
        );
        Ok(expected)
    })
    .unwrap()
}
// Coordinator-only prepared consumer audit. Compare both research lanes
// with the ordinary replay control in the *same* committed snapshot.
fn audit_prepared(
    s: &plybyte_native::ReadSnapshot<'_>,
    targets: &[Start],
    event: &str,
) -> plybyte_core::Result<Vec<u64>> {
    use chessdb::{query as q, read::PreparedOpeningExplorer};
    let req = q::PageRequest::new(25).unwrap().with_total();
    let mut counts = Vec::new();
    for start in targets {
        let target = q::ExactPosition::from_board(&start.board()?);
        for selection in [
            q::Expr::True,
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                field: q::TextField::Event,
                mode: chessdb::text::TextMatch::Exact,
                value: event.to_owned(),
            })),
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                field: q::TextField::Event,
                mode: chessdb::text::TextMatch::Exact,
                value: "González Open".into(),
            })),
        ] {
            let query = q::Query::new(selection).with_sort(q::Sort::StrongestDescending);
            let control = s.shared_opening_page_replay_control(&query, &target, &req)?;
            let mut first_count = None;
            for gated in [false, true] {
                let p = if gated {
                    s.prepare_opening_hybrid_metadata_screen(&query, &target, Default::default())?
                } else {
                    s.prepare_opening_hybrid_screen(&query, &target, Default::default())?
                };
                let count = s.prepared_opening_count(&p)?;
                let stats = s.prepared_opening_statistics(&p)?;
                let rows = s.prepared_opening_rows(&p, &query, &target, &req)?;
                assert_eq!(count, control.total);
                assert_eq!(stats.total, control.total);
                assert_eq!(stats.continuations, control.continuations);
                assert_eq!(rows.rows, control.rows);
                assert_eq!(rows.page, control.page);
                if let Some(cursor) = rows.page.next.clone() {
                    let next = req.clone().after(cursor);
                    let actual = s.prepared_opening_rows(&p, &query, &target, &next)?;
                    let expected = s.shared_opening_page_replay_control(&query, &target, &next)?;
                    assert_eq!(actual.rows, expected.rows);
                    assert_eq!(actual.page, expected.page);
                }
                if let Some(previous) = first_count {
                    assert_eq!(previous, count);
                }
                first_count = Some(count);
            }
            counts.push(first_count.unwrap());
        }
    }
    Ok(counts)
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert!(args.len() >= 3 && args.len() <= 8);
    let prepared = args.iter().skip(3).any(|x| x == "--prepared");
    let routed = args.iter().skip(3).any(|x| x == "--routed");
    let summary = args.iter().skip(3).any(|x| x == "--summary");
    let metadata = args.iter().skip(3).any(|x| x == "--metadata");
    let auto_hot = args.iter().skip(3).any(|x| x == "--auto-hot");
    assert!(args.iter().skip(3).all(|x| x == "--metadata"
        || x == "--auto-hot"
        || x == "--summary"
        || x == "--routed"
        || x == "--prepared"));
    let src = Path::new(&args[1]);
    let dir = PathBuf::from(&args[2]);
    std::fs::create_dir_all(&dir).unwrap();
    let options = NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    };
    let source = NativeDatabase::open_read_only(src, options).unwrap();
    let path = dir.join("mutable.pb");
    let compact_before = source.compact_copy(&path).unwrap();
    let control_path = dir.join("control.pb");
    source.compact_copy(&control_path).unwrap();
    source.close();
    let db = NativeDatabase::open(&path, options).unwrap();
    let c = Cancel::default();
    let targets = [
        Start::Standard,
        fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"),
        fen("8/8/8/8/8/8/4k3/K7 w - - 0 1"),
    ];
    let expected = db.read(&c, |s| oracle(s, &targets, &c)).unwrap();
    let sid = db.snapshot_id().unwrap();
    let t = Instant::now();
    let sid = db
        .configure_research_hybrid_layout(
            sid,
            &targets[..2],
            if auto_hot { 512 } else { 0 },
            routed,
            &c,
        )
        .unwrap();
    let build_ns = t.elapsed().as_nanos() as u64;
    let positions_bytes = db.compact_copy(&dir.join("positions-before.pb")).unwrap();
    let sid = if metadata {
        db.configure_research_metadata(sid, &c).unwrap()
    } else {
        sid
    };

    let sid = if summary {
        db.configure_research_summary(sid, &c).unwrap()
    } else {
        sid
    };
    assert_eq!(check(&db, &targets, &c, metadata, summary), expected);
    let baseline = dir.join("hybrid-before.pb");
    let compact_hybrid = db.compact_copy(&baseline).unwrap();
    let mut query_reports = Vec::new();
    for (target, ids) in targets.iter().zip(&expected) {
        let mut samples = Vec::new();
        for i in 0..31 {
            let t = Instant::now();
            let got = db
                .read(&c, |s| s.research_hybrid_memberships(target))
                .unwrap()
                .unwrap();
            let elapsed = t.elapsed().as_nanos() as u64;
            assert_eq!(&got, ids);
            if i > 0 {
                samples.push(elapsed);
            }
        }
        query_reports.push(json!({"members":ids.len(),"samples_ns":samples}));
    }
    // Select real, distinct trees rather than assuming the first records
    // are populated. The million-game input has empty initial slots.
    let (first, delete_id, third) = db
        .read(&c, |s| {
            let mut found = Vec::new();
            for id in 1..=s.count()?.min(8192) {
                let r = match s.record(GameId(id)) {
                    Ok(r) => r,
                    Err(plybyte_core::Error::NotFound) => continue,
                    Err(e) => return Err(e),
                };
                if r.game.header.mainline_plies < 24
                    || (prepared && r.game.start != Start::Standard)
                {
                    continue;
                }
                if found
                    .iter()
                    .any(|p: &plybyte_core::records::PlayableRecord| {
                        p.game.header.mainline_plies == r.game.header.mainline_plies
                    })
                {
                    continue;
                }
                found.push(r);
                if found.len() == 3 {
                    break;
                }
            }
            if found.len() != 3 {
                return Err(plybyte_core::Error::Invalid(
                    "need three distinct nonempty mutation fixtures".into(),
                ));
            }
            let third = found.pop().unwrap();
            let delete_id = found.pop().unwrap().game.header.id;
            let first = found.pop().unwrap();
            Ok((first, delete_id, third))
        })
        .unwrap();
    // Pick non-opening positions from the actual edited trees, not
    // constant fixtures whose membership cannot change across the batch.
    let mut prepared_targets = targets.to_vec();
    let sample_event = first
        .game
        .header
        .event
        .name
        .clone()
        .unwrap_or_else(|| "González Open".into());
    if prepared {
        for id in [first.game.header.id, third.game.header.id] {
            let start = db
                .read(&c, |s| {
                    let v = s.mainline(id)?;
                    let mut board = v.start().board()?;
                    for w in v.moves() {
                        board.play(gigachess::Move::from_word(w)).map_err(|_| {
                            plybyte_core::Error::Invalid("prepared fixture replay".into())
                        })?;
                    }
                    Ok(Start::Fen {
                        fen: board.to_fen(),
                        chess960: false,
                    })
                })
                .unwrap();
            assert!(!prepared_targets.contains(&start), "distinct edited target");
            prepared_targets.push(start);
        }
    }
    let prepared_initial = if prepared {
        Some(
            db.read(&c, |s| audit_prepared(s, &prepared_targets, &sample_event))
                .unwrap(),
        )
    } else {
        None
    };
    let held_query = chessdb::query::Query::new(chessdb::query::Expr::True);
    let held_target = chessdb::query::ExactPosition::from_board(
        &prepared_targets.last().unwrap().board().unwrap(),
    );
    let held = if prepared {
        Some(
            db.read(&c, |s| {
                s.prepare_opening_hybrid_metadata_screen(
                    &held_query,
                    &held_target,
                    Default::default(),
                )
            })
            .unwrap(),
        )
    } else {
        None
    };
    use chessdb::read::PreparedOpeningExplorer;
    let fixtures = json!({"replace_id":first.game.header.id.0,"replace_plies":first.game.header.mainline_plies,"source_id":third.game.header.id.0,"source_plies":third.game.header.mainline_plies,"delete_id":delete_id.0});
    let mut replacement = third;
    replacement.game.header.id = first.game.header.id;
    if metadata {
        replacement.game.header.event.name = Some("González Open".into());
        replacement.game.header.site.name = Some("Ж".repeat(100));
        replacement.game.header.white_elo = plybyte_core::Fact::Value(70234);
    }

    let changes = vec![
        Mutation::ReplaceRecord(replacement.clone()),
        Mutation::Delete(delete_id),
        Mutation::InsertRecord(first.clone()),
    ];
    let failed = vec![
        Mutation::InsertRecord(first.clone()),
        Mutation::Delete(GameId(u64::MAX)),
    ];
    assert!(db.commit(sid, failed, &c).is_err());
    assert_eq!(db.snapshot_id().unwrap(), sid);
    assert_eq!(check(&db, &targets, &c, metadata, summary), expected);
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(db.commit(sid, changes.clone(), &cancelled).is_err());
    assert_eq!(db.snapshot_id().unwrap(), sid);
    let key = MutationKey([69; 16]);
    let t = Instant::now();
    let (receipt, commit_ns) = std::thread::scope(|scope| {
        db.read(&c, |old| {
            assert_eq!(old.id(), sid);
            assert_eq!(old.mutation_receipt(key)?, None);
            let (receipt, commit_ns) = scope
                .spawn(|| {
                    let start = Instant::now();
                    let receipt = db.commit_idempotent(sid, key, changes.clone(), &c)?;
                    Ok::<_, plybyte_core::Error>((receipt, start.elapsed().as_nanos() as u64))
                })
                .join()
                .unwrap()?;
            assert_eq!(old.id(), sid);
            assert_eq!(old.mutation_receipt(key)?, None);
            if let Some(h) = &held {
                let count = old.prepared_opening_count(h)?;
                assert_eq!(
                    count,
                    old.shared_opening_page_replay_control(
                        &held_query,
                        &held_target,
                        &chessdb::query::PageRequest::count_only()
                    )?
                    .total
                );
                assert_eq!(
                    Some(audit_prepared(old, &prepared_targets, &sample_event)?),
                    prepared_initial
                );
            }
            for (target, ids) in targets.iter().zip(&expected) {
                assert_eq!(old.research_hybrid_memberships(target)?.as_ref(), Some(ids));
            }
            assert_eq!(old.verify()?, old.verify_research_hybrid()?);
            if metadata {
                assert_eq!(old.verify()?, old.verify_research_metadata()?);
            }
            if summary {
                assert_eq!(old.verify()?, old.verify_research_summary()?);
            }
            Ok((receipt, commit_ns))
        })
    })
    .unwrap();
    let mutation_ns = t.elapsed().as_nanos() as u64;
    let prepared_after_commit = if let Some(h) = &held {
        Some(
            db.read(&c, |s| {
                // All prepared operations must reject the prior generation.
                assert!(matches!(
                    s.prepared_opening_count(h),
                    Err(plybyte_core::Error::StaleCursor)
                ));
                assert!(matches!(
                    s.prepared_opening_statistics(h),
                    Err(plybyte_core::Error::StaleCursor)
                ));
                assert!(s
                    .prepared_opening_rows(
                        h,
                        &held_query,
                        &held_target,
                        &chessdb::query::PageRequest::new(25).unwrap()
                    )
                    .is_err());
                audit_prepared(s, &prepared_targets, &sample_event)
            })
            .unwrap(),
        )
    } else {
        None
    };
    if prepared {
        assert_ne!(
            prepared_initial, prepared_after_commit,
            "edited-target membership must change"
        );
    }

    assert_eq!(
        receipt,
        db.commit_idempotent(sid, key, changes.clone(), &c).unwrap()
    );
    let control = NativeDatabase::open(&control_path, options).unwrap();
    let control_receipt = control
        .commit_idempotent(control.snapshot_id().unwrap(), key, changes, &c)
        .unwrap();
    assert_eq!(control_receipt.inserted, receipt.inserted);
    let mut paired_replacements = Vec::new();
    // Alternate the same complete typed trees on two independent copies of
    // the same logical dataset. Both calls include durable native commit.
    for i in 0..31 {
        let record = if i % 2 == 0 { &first } else { &replacement };
        let mut times = [0u64; 2];
        for mode in if i % 2 == 0 { [0, 1] } else { [1, 0] } {
            let target = if mode == 0 { &control } else { &db };
            let sid = target.snapshot_id().unwrap();
            let change = Mutation::ReplaceRecord(record.clone());
            let t = Instant::now();
            target.commit(sid, vec![change], &c).unwrap();
            times[mode] = t.elapsed().as_nanos() as u64;
        }
        if i > 0 {
            paired_replacements.push(times);
        }
    }
    // Measure committed insert/delete batches and receipt retry separately.
    // Both control and accelerator get exactly the same typed records/IDs.
    let mut batch_reports = Vec::new();
    for (mode, target) in [(0, &control), (1, &db)] {
        let items: Vec<_> = (0..256)
            .map(|i| {
                Mutation::InsertRecord(if i % 2 == 0 {
                    first.clone()
                } else {
                    replacement.clone()
                })
            })
            .collect();
        let sid = target.snapshot_id().unwrap();
        let key = MutationKey([70; 16]);
        let t = Instant::now();
        let added = target
            .commit_idempotent(sid, key, items.clone(), &c)
            .unwrap();
        let insert_ns = t.elapsed().as_nanos() as u64;
        let t = Instant::now();
        assert_eq!(
            target.commit_idempotent(sid, key, items, &c).unwrap(),
            added
        );
        let retry_ns = t.elapsed().as_nanos() as u64;
        assert_eq!(added.inserted.len(), 256);
        if prepared && mode == 1 {
            let inserted = target
                .read(&c, |s| audit_prepared(s, &prepared_targets, &sample_event))
                .unwrap();
            assert!(inserted[0] >= 256);
        }
        let deletes = added
            .inserted
            .iter()
            .copied()
            .map(Mutation::Delete)
            .collect();
        let sid = target.snapshot_id().unwrap();
        let t = Instant::now();
        target.commit(sid, deletes, &c).unwrap();
        let delete_ns = t.elapsed().as_nanos() as u64;
        batch_reports.push(json!({"mode":mode,"count":256,"insert_ns":insert_ns,"delete_ns":delete_ns,"receipt_retry_ns":retry_ns,"first_inserted":added.inserted[0].0,"last_inserted":added.inserted[255].0}));
    }
    assert_eq!(
        batch_reports[0]["first_inserted"],
        batch_reports[1]["first_inserted"]
    );
    assert_eq!(
        batch_reports[0]["last_inserted"],
        batch_reports[1]["last_inserted"]
    );
    let changed = check(&db, &targets, &c, metadata, summary);
    let prepared_final = if prepared {
        Some(
            db.read(&c, |s| audit_prepared(s, &prepared_targets, &sample_event))
                .unwrap(),
        )
    } else {
        None
    };
    let control_expected = control
        .read(&c, |s| {
            s.verify()?;
            oracle(s, &targets, &c)
        })
        .unwrap();
    assert_eq!(control_expected, changed);
    let control_allocated = control.allocated_bytes();
    let control_compacted_after = control.compact_copy(&dir.join("control-after.pb")).unwrap();
    control.close();
    let allocated = db.allocated_bytes();
    let copied = dir.join("hybrid-after.pb");
    let after = db.compact_copy(&copied).unwrap();
    db.close();
    let reopened = NativeDatabase::open(&path, options).unwrap();
    assert_eq!(check(&reopened, &targets, &c, metadata, summary), changed);
    assert_eq!(
        reopened.read(&c, |s| s.mutation_receipt(key)).unwrap(),
        Some(receipt.clone())
    );
    if prepared {
        assert_eq!(
            Some(
                reopened
                    .read(&c, |s| audit_prepared(s, &prepared_targets, &sample_event))
                    .unwrap()
            ),
            prepared_final
        );
    }
    reopened.close();
    let copy = NativeDatabase::open_read_only(&copied, options).unwrap();
    assert_eq!(check(&copy, &targets, &c, metadata, summary), changed);
    if prepared {
        assert_eq!(
            Some(
                copy.read(&c, |s| audit_prepared(s, &prepared_targets, &sample_event))
                    .unwrap()
            ),
            prepared_final
        );
    }
    copy.close();
    let before = NativeDatabase::open_read_only(&baseline, options).unwrap();
    assert_eq!(check(&before, &targets, &c, metadata, summary), expected);
    if prepared {
        assert_eq!(
            Some(
                before
                    .read(&c, |s| audit_prepared(s, &prepared_targets, &sample_event))
                    .unwrap()
            ),
            prepared_initial
        );
    }
    before.close();
    // Unmaintained generation change disables the experimental index.
    let db = NativeDatabase::open(&path, options).unwrap();
    let sid = db.snapshot_id().unwrap();
    db.configure_opening_cache(sid, &[], &c).unwrap();
    assert_eq!(
        db.read(&c, |s| s.research_hybrid_memberships(&Start::Standard))
            .unwrap(),
        None
    );
    if prepared {
        assert_eq!(
            Some(
                db.read(&c, |s| audit_prepared(s, &prepared_targets, &sample_event))
                    .unwrap()
            ),
            prepared_final
        );
    }
    db.close();
    println!(
        "{}",
        json!({"compact_control_bytes":compact_before,"hybrid_compacted_bytes":compact_hybrid,"position_only_bytes":positions_bytes,"metadata_enabled":metadata,"summary_enabled":summary,"routed":routed,"auto_hot":auto_hot,"build_ns":build_ns,
        "fixtures":fixtures,"batch_reports":batch_reports,"mutation_and_pinned_reader_check_ns":mutation_ns,"concurrent_commit_ns":commit_ns,"paired_tree_replace_ns":paired_replacements,"control_post_mutation_allocated_bytes":control_allocated,"control_post_mutation_compacted_bytes":control_compacted_after,"post_mutation_allocated_bytes":allocated,"post_mutation_compacted_bytes":after,
        "initial_queries":query_reports,"rollback_failed_batch":true,"cancelled_batch":true,"receipt_retry":true,"live_old_snapshot_verified":true,
        "reopen_verified":true,"compact_copy_verified":true,"prior_copy_verified":true,"stale_generation_fallback":true,
        "prepared_enabled":prepared,"prepared_targets":prepared_targets.iter().map(|t|format!("{t:?}")).collect::<Vec<_>>(),"prepared_initial":prepared_initial,"prepared_after_commit":prepared_after_commit,"prepared_final":prepared_final,"prepared_stale_handle_and_reopen_checked":prepared,
        "scope":"research-only transactional hybrid membership and explorer; no production planner"})
    );
}
