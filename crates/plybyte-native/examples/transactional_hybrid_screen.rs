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
            use chessdb::{
                material::{Count, MaterialCondition},
                query as q, MoveNumbering,
            };
            let mut rare = MaterialCondition::default();
            rare.white.queens = Some(Count::exactly(3));
            let mut pawns = MaterialCondition::default();
            pawns.white.pawns = Some(Count::exactly(0));
            pawns.black.pawns = Some(Count::exactly(0));
            for condition in [rare, pawns] {
                let expression = q::Expr::atom(q::RecordAtom::Exists(
                    q::PositionSearch::new(
                        q::Expr::atom(q::BoardAtom::Material(condition)),
                        q::Window::new(
                            1,
                            65535,
                            1,
                            MoveNumbering::Relative,
                            q::VariationScope::AllVariations,
                        )
                        .unwrap(),
                    )
                    .unwrap(),
                ));
                let query = q::Query::new(expression);
                let req = q::PageRequest::count_only();
                assert_eq!(
                    s.shared_query_page_hybrid_screen(&query, &req)?.page,
                    s.shared_query_page_replay_control(&query, &req)?.page
                );
            }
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
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert!(args.len() >= 3 && args.len() <= 7);
    let routed = args.iter().skip(3).any(|x| x == "--routed");
    let summary = args.iter().skip(3).any(|x| x == "--summary");
    let metadata = args.iter().skip(3).any(|x| x == "--metadata");
    let auto_hot = args.iter().skip(3).any(|x| x == "--auto-hot");
    assert!(args
        .iter()
        .skip(3)
        .all(|x| x == "--metadata" || x == "--auto-hot" || x == "--summary" || x == "--routed"));
    let src = Path::new(&args[1]);
    let dir = PathBuf::from(&args[2]);
    std::fs::create_dir_all(&dir).unwrap();
    let options = NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    };
    let source = NativeDatabase::open_read_only(src, options).unwrap();
    let path = dir.join("mutable.pbyte");
    let compact_before = source.compact_copy(&path).unwrap();
    let control_path = dir.join("control.pbyte");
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
    let positions_bytes = db
        .compact_copy(&dir.join("positions-before.pbyte"))
        .unwrap();
    let sid = if metadata {
        db.configure_research_metadata(sid, &c).unwrap()
    } else {
        sid
    };

    let before_summary_bytes = if summary {
        Some(db.compact_copy(&dir.join("before-summary.pbyte")).unwrap())
    } else {
        None
    };
    let sid = if summary {
        db.configure_research_summary(sid, &c).unwrap()
    } else {
        sid
    };
    assert_eq!(check(&db, &targets, &c, metadata, summary), expected);
    let baseline = dir.join("hybrid-before.pbyte");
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
                if r.game.header.mainline_plies < 24 {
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
    let control_expected = control
        .read(&c, |s| {
            s.verify()?;
            oracle(s, &targets, &c)
        })
        .unwrap();
    assert_eq!(control_expected, changed);
    let control_allocated = control.allocated_bytes();
    let control_compacted_after = control
        .compact_copy(&dir.join("control-after.pbyte"))
        .unwrap();
    control.close();
    let allocated = db.allocated_bytes();
    let copied = dir.join("hybrid-after.pbyte");
    let after = db.compact_copy(&copied).unwrap();
    db.close();
    let reopened = NativeDatabase::open(&path, options).unwrap();
    assert_eq!(check(&reopened, &targets, &c, metadata, summary), changed);
    assert_eq!(
        reopened.read(&c, |s| s.mutation_receipt(key)).unwrap(),
        Some(receipt.clone())
    );
    reopened.close();
    let copy = NativeDatabase::open_read_only(&copied, options).unwrap();
    assert_eq!(check(&copy, &targets, &c, metadata, summary), changed);
    copy.close();
    let before = NativeDatabase::open_read_only(&baseline, options).unwrap();
    assert_eq!(check(&before, &targets, &c, metadata, summary), expected);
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
    db.close();
    println!(
        "{}",
        json!({"compact_control_bytes":compact_before,"hybrid_compacted_bytes":compact_hybrid,"position_only_bytes":positions_bytes,"before_summary_bytes":before_summary_bytes,"metadata_enabled":metadata,"summary_enabled":summary,"routed":routed,"auto_hot":auto_hot,"build_ns":build_ns,
        "fixtures":fixtures,"batch_reports":batch_reports,"mutation_and_pinned_reader_check_ns":mutation_ns,"concurrent_commit_ns":commit_ns,"paired_tree_replace_ns":paired_replacements,"control_post_mutation_allocated_bytes":control_allocated,"control_post_mutation_compacted_bytes":control_compacted_after,"post_mutation_allocated_bytes":allocated,"post_mutation_compacted_bytes":after,
        "initial_queries":query_reports,"rollback_failed_batch":true,"cancelled_batch":true,"receipt_retry":true,"live_old_snapshot_verified":true,
        "reopen_verified":true,"compact_copy_verified":true,"prior_copy_verified":true,"stale_generation_fallback":true,
        "scope":"research-only transactional hybrid membership and explorer; no production planner"})
    );
}
