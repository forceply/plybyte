//! Integrated production-API 100K/1M durability, profile conversion, and canonical
//! parity qualification for Compact, Balanced (V7 default), and Extended.
//! Uses ONLY public consumer APIs (no `research` feature required).

use chessdb::{
    query::{self as q, QueryPages},
    read::{
        OpeningCount, OpeningPreparationLimits, OpeningRows, OpeningStatistics,
        PreparedOpeningExplorer, SearchCount,
    },
    text::TextMatch,
    MoveNumbering,
};
use gigachess::{Board, Move};
use plybyte::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{Arc, Barrier},
    time::{Duration, Instant},
};

fn dir_bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    let mut sum = 0u64;
    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.flatten() {
            sum = sum.saturating_add(dir_bytes(&entry.path()));
        }
    }
    sum
}

fn proc_hwm_kib() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next().and_then(|s| s.parse().ok());
        }
    }
    None
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn percentile_ms(mut samples: Vec<u64>, num: usize, den: usize) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_unstable();
    let idx = (samples.len() * num)
        .div_ceil(den)
        .saturating_sub(1)
        .min(samples.len() - 1);
    round3(samples[idx] as f64 / 1_000_000.0)
}

fn exact_q(b: &Board, scope: q::VariationScope, lo: u16, hi: u16) -> q::Query {
    q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(b))),
            q::Window::new(lo, hi, 1, MoveNumbering::Relative, scope).unwrap(),
        )
        .unwrap(),
    )))
}

struct Targets {
    e4_board: Board,
    sparse_board: Board,
    singleton_board: Board,
    event_name: String,
    sample_year: u32,
}

fn digest_state(db: &NativeDatabase, targets: &Targets, c: &Cancel) -> (u64, String, String) {
    let all = q::VariationScope::AllVariations;
    let main = q::VariationScope::Mainline;
    let req = q::PageRequest::new(25).unwrap().with_total();

    let page_queries = [
        q::Query::new(q::Expr::True),
        q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
            q::MetadataAtom::Text {
                field: q::TextField::Event,
                mode: TextMatch::Exact,
                value: targets.event_name.clone(),
            },
        ))),
        q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
            q::MetadataAtom::Number {
                field: q::NumberField::Year,
                min: Some(targets.sample_year),
                max: Some(targets.sample_year),
            },
        ))),
        exact_q(&targets.e4_board, main, 1, u16::MAX),
        exact_q(&targets.sparse_board, all, 1, u16::MAX),
        exact_q(&targets.singleton_board, all, 1, u16::MAX),
    ];

    let witness_queries = [
        exact_q(&targets.e4_board, all, 1, u16::MAX).with_projection(q::Projection::AllWitnesses),
        exact_q(&targets.sparse_board, all, 1, u16::MAX)
            .with_projection(q::Projection::AllWitnesses),
        exact_q(&targets.singleton_board, all, 1, u16::MAX)
            .with_projection(q::Projection::AllWitnesses),
    ];

    db.read(c, |s| {
        let count = s.count()?;

        // 1. Complete logical record canonical digest (every game header + move tree)
        let mut logical_h = Sha256::new();
        s.visit(|r| {
            let bytes = serde_json::to_vec(&r).map_err(|e| Error::Invalid(e.to_string()))?;
            logical_h.update((bytes.len() as u64).to_le_bytes());
            logical_h.update(&bytes);
            Ok(())
        })?;
        let logical_digest = format!("{:x}", logical_h.finalize());

        // 2. Query pages + opening explorer (ordinary & prepared) + full witness stream digest
        let mut query_h = Sha256::new();
        for qy in &page_queries {
            let page = QueryPages::page(s, qy, &req, q::Cancellation::default())?;
            let cnt = s.query_count(qy)?;
            assert_eq!(page.exact_total, Some(cnt));
            query_h.update(cnt.to_le_bytes());
            query_h.update((page.ids.len() as u64).to_le_bytes());
            for id in &page.ids {
                query_h.update(id.0.to_le_bytes());
            }
        }

        let e4_target = q::ExactPosition::from_board(&targets.e4_board);
        let oq = q::Query::new(q::Expr::True).with_sort(q::Sort::StrongestDescending);
        let ord_cnt = s.opening_count(&oq, &e4_target)?;
        let ord_stats = s.opening_statistics(&oq, &e4_target)?;
        let ord_rows = s.opening_rows(&oq, &e4_target, &req)?;
        let prep = s.prepare_opening(&oq, &e4_target, OpeningPreparationLimits::default())?;
        assert_eq!(s.prepared_opening_count(&prep)?, ord_cnt);
        let prep_stats = s.prepared_opening_statistics(&prep)?;
        assert_eq!(prep_stats.continuations, ord_stats.continuations);
        let prep_rows = s.prepared_opening_rows(&prep, &oq, &e4_target, &req)?;
        assert_eq!(prep_rows.page.ids, ord_rows.page.ids);

        query_h.update(ord_cnt.to_le_bytes());
        for (mv, st) in &ord_stats.continuations {
            query_h.update(mv.map_or(u32::MAX, u32::from).to_le_bytes());
            query_h.update(st.count.to_le_bytes());
        }
        for id in &ord_rows.page.ids {
            query_h.update(id.0.to_le_bytes());
        }

        for wq in &witness_queries {
            let mut games = 0u64;
            let mut wits = 0u64;
            s.visit_exact_witnesses(wq, |id, ws| {
                games += 1;
                wits += ws.len() as u64;
                query_h.update(id.0.to_le_bytes());
                query_h.update((ws.len() as u64).to_le_bytes());
                for w in ws {
                    query_h.update(w.ply.to_le_bytes());
                    query_h.update(w.start_ply.to_le_bytes());
                    query_h.update(w.next.map_or(u32::MAX, u32::from).to_le_bytes());
                    query_h.update((w.variation.len() as u64).to_le_bytes());
                    for part in &w.variation {
                        query_h.update(part.to_le_bytes());
                    }
                }
                Ok(())
            })?;
            query_h.update(games.to_le_bytes());
            query_h.update(wits.to_le_bytes());
        }
        let query_digest = format!("{:x}", query_h.finalize());
        Ok((count, logical_digest, query_digest))
    })
    .unwrap()
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(
        args.len(),
        3,
        "usage: prod_scale_durability <source.pbyte> <workdir>"
    );
    let src_path = Path::new(&args[1]);
    let dir = Path::new(&args[2]);
    std::fs::create_dir_all(dir).unwrap();

    let opts = NativeOptions {
        map_bytes: 16usize << 30,
        max_read_age: Duration::from_secs(1800),
    };
    let c = Cancel::default();
    let src = NativeDatabase::open_read_only(src_path, opts).unwrap();
    let count = src.read(&c, |s| s.count()).unwrap();
    let src_sid = src.snapshot_id().unwrap();

    // Pick deterministic workload targets + 30 real records to edit and 256 records for batch insert/delete
    let e4_board = {
        let mut b = Board::startpos();
        let m = b
            .legal_moves()
            .into_iter()
            .find(|m| format!("{m}") == "e2e4")
            .unwrap();
        b.play(m).unwrap();
        b
    };

    let (targets, edit_originals, batch_templates) = src
        .read(&c, |s| {
            let mut event_name = None;
            let mut sample_year = None;
            let mut sparse_board = None;
            let mut singleton_board = None;
            for i in 0..4096u64 {
                let id = GameId(1 + (137 + i * 7919) % count);
                let g = match s.game(id) {
                    Ok(g) => g,
                    Err(Error::NotFound) => continue,
                    Err(e) => return Err(e),
                };
                if event_name.is_none() {
                    if let (Some(ev), Some(yr)) =
                        (g.header.event.name.as_deref(), g.header.date.year_opt())
                    {
                        if !ev.trim().is_empty() && ev.trim() != "?" && yr >= 1950 {
                            event_name = Some(ev.trim().to_owned());
                            sample_year = Some(u32::from(yr));
                        }
                    }
                }
                if g.start == Start::Standard && g.line.moves.len() >= 24 {
                    let mut b = g.start.board()?;
                    for (idx, node) in g.line.moves.iter().take(24).enumerate() {
                        b.play(Move::from_word(node.word)).unwrap();
                        if idx == 7 && sparse_board.is_none() {
                            sparse_board = Some(b);
                        }
                        if idx == 23 && singleton_board.is_none() {
                            singleton_board = Some(b);
                        }
                    }
                }
                if event_name.is_some() && sparse_board.is_some() && singleton_board.is_some() {
                    break;
                }
            }
            let mut edits = Vec::with_capacity(30);
            for i in 0..30u64 {
                let id = GameId(1 + (i * 997) % count);
                edits.push(s.record(id)?);
            }
            let mut templates = Vec::with_capacity(256);
            for i in 0..256u64 {
                let id = GameId(1 + (i * 353) % count);
                templates.push(s.record(id)?);
            }
            Ok((
                Targets {
                    e4_board,
                    sparse_board: sparse_board.unwrap_or(e4_board),
                    singleton_board: singleton_board.unwrap_or(e4_board),
                    event_name: event_name.unwrap_or_else(|| "Rated Blitz game".into()),
                    sample_year: sample_year.unwrap_or(2020),
                },
                edits,
                templates,
            ))
        })
        .unwrap();

    let profiles = [
        ("compact", ProfileOptions::COMPACT),
        ("balanced", ProfileOptions::BALANCED),
        ("extended", ProfileOptions::EXTENDED),
    ];

    let mut baseline_logical: Option<String> = None;
    let mut baseline_query: Option<String> = None;
    let mut scratch_peak = 0u64;
    let mut reports: Vec<Value> = Vec::new();

    for (name, profile) in profiles {
        let pdir = dir.join(name);
        std::fs::create_dir_all(&pdir).unwrap();
        let db_path = pdir.join(format!("{name}.pbyte"));

        // 1. Build via public prepare_profile_copy (source preserved)
        let t_build = Instant::now();
        let built_sid = src
            .prepare_profile_copy(src_sid, &db_path, profile, opts, &c)
            .unwrap();
        let ready_verified_ns = t_build.elapsed().as_nanos() as u64;
        assert_eq!(src.snapshot_id().unwrap(), src_sid);

        let compacted_before_path = pdir.join(format!("{name}-compact-before.pbyte"));
        let db = Arc::new(NativeDatabase::open(&db_path, opts).unwrap());
        let compacted_before_bytes = db.compact_copy(&compacted_before_path).unwrap();
        scratch_peak = scratch_peak.max(dir_bytes(dir));
        let _ = std::fs::remove_file(&compacted_before_path);

        let caps = db.capabilities(&c).unwrap();
        assert_eq!(caps.format_revision, FORMAT_REVISION);
        assert_eq!(caps.index_version, INDEX_VERSION);
        assert_eq!(caps.profile, profile);
        let occ_positions = caps.extended_occurrence_positions;
        if profile.profile == StorageProfile::Extended {
            assert!(occ_positions > 0, "expected extended occurrence coverage");
        } else {
            assert_eq!(occ_positions, 0);
        }

        // 2. Pre-mutation canonical logical + query/opening/witness digest
        let (n0, logical0, query0) = digest_state(&db, &targets, &c);
        assert_eq!(n0, count);
        assert_eq!(db.snapshot_id().unwrap(), built_sid);
        if let Some(ref exp_l) = baseline_logical {
            assert_eq!(&logical0, exp_l, "logical parity mismatch on {name}");
            assert_eq!(
                &query0,
                baseline_query.as_ref().unwrap(),
                "query/witness parity mismatch on {name}"
            );
        } else {
            baseline_logical = Some(logical0.clone());
            baseline_query = Some(query0.clone());
        }

        // 3. 30 durable single-record replacements (rich move tree + metadata edit) + restore
        let mut sid = built_sid;
        let mut replace_samples = Vec::with_capacity(30);
        for (i, orig) in edit_originals.iter().enumerate() {
            let mut edited = orig.clone();
            edited.game.header.event.name = Some(format!("DurabilityEdit-{i}"));
            if edited.game.line.moves.len() >= 4 {
                edited.game.line.moves.truncate(2);
                edited.game.header.mainline_plies = 2;
                edited.attributes = records::RecordAttributes::authored(&edited.game).unwrap();
            }
            let t = Instant::now();
            let (next, _) = db
                .commit(sid, vec![Mutation::ReplaceRecord(edited)], &c)
                .unwrap();
            replace_samples.push(t.elapsed().as_nanos() as u64);
            sid = next;
        }
        // Restore the 30 records in one batch
        let restore_muts: Vec<Mutation> = edit_originals
            .iter()
            .cloned()
            .map(Mutation::ReplaceRecord)
            .collect();
        sid = db.commit(sid, restore_muts, &c).unwrap().0;

        // 4. Durable 256-record batch insert (with idempotent receipt) + retry + 256-record delete
        let batch_muts: Vec<Mutation> = batch_templates
            .iter()
            .cloned()
            .map(Mutation::InsertRecord)
            .collect();
        let rkey = MutationKey([0x5A; 16]);
        let t_ins = Instant::now();
        let receipt = db
            .commit_idempotent(sid, rkey, batch_muts.clone(), &c)
            .unwrap();
        let batch_insert_ns = t_ins.elapsed().as_nanos() as u64;
        assert_eq!(receipt.inserted.len(), 256);

        let t_retry = Instant::now();
        let retry = db.commit_idempotent(sid, rkey, batch_muts, &c).unwrap();
        let receipt_retry_ns = t_retry.elapsed().as_nanos() as u64;
        assert_eq!(retry, receipt);
        assert_eq!(
            db.commit_idempotent(sid, rkey, vec![Mutation::Delete(GameId(1))], &c),
            Err(Error::Conflict)
        );
        sid = receipt.snapshot;

        // Pinned concurrent reader during a bounded single-record delete + stale prepared handle check
        let e4_target = q::ExactPosition::from_board(&targets.e4_board);
        let prep_q = q::Query::new(q::Expr::True);
        let prep_before = Arc::new(
            db.read(&c, |s| {
                s.prepare_opening(&prep_q, &e4_target, OpeningPreparationLimits::default())
            })
            .unwrap(),
        );
        let b1 = Arc::new(Barrier::new(2));
        let b2 = Arc::new(Barrier::new(2));
        let db_r = Arc::clone(&db);
        let b1_r = Arc::clone(&b1);
        let b2_r = Arc::clone(&b2);
        let prep_r = Arc::clone(&prep_before);
        let expected_pinned = sid;
        let reader = std::thread::spawn(move || {
            let rc = Cancel::default();
            db_r.read(&rc, |s| {
                assert_eq!(s.id(), expected_pinned);
                assert_eq!(s.count()?, count + 256);
                let c0 = s.prepared_opening_count(&prep_r)?;
                b1_r.wait();
                b2_r.wait();
                assert_eq!(s.id(), expected_pinned);
                assert_eq!(s.count()?, count + 256);
                assert_eq!(s.prepared_opening_count(&prep_r)?, c0);
                Ok(())
            })
            .unwrap();
        });
        b1.wait();
        let (sid_after_one, _) = db
            .commit(sid, vec![Mutation::Delete(receipt.inserted[0])], &c)
            .unwrap();
        b2.wait();
        reader.join().unwrap();
        sid = sid_after_one;

        // Verify stale prepared handle rejected on new generation, then delete remaining 255 in one batch
        db.read(&c, |s| {
            assert!(matches!(
                s.prepared_opening_count(&prep_before),
                Err(Error::StaleCursor)
            ));
            Ok(())
        })
        .unwrap();
        let del_muts: Vec<Mutation> = receipt.inserted[1..]
            .iter()
            .copied()
            .map(Mutation::Delete)
            .collect();
        let t_del = Instant::now();
        let (sid_after_del, _) = db.commit(sid, del_muts, &c).unwrap();
        let batch_delete_ns = t_del.elapsed().as_nanos() as u64;
        sid = sid_after_del;
        let cancelled = Cancel::default();
        cancelled.cancel();
        assert_eq!(
            db.commit(sid, vec![Mutation::Delete(GameId(1))], &cancelled),
            Err(Error::Cancelled)
        );
        assert!(db
            .commit(
                sid,
                vec![
                    Mutation::Delete(GameId(1)),
                    Mutation::Delete(GameId(u64::MAX - 1))
                ],
                &c,
            )
            .is_err());

        // 5. Full verify + compact-copy + reopen + exact restored canonical & witness digest check
        let t_ver = Instant::now();
        db.read(&c, |s| {
            assert_eq!(s.id(), sid);
            assert_eq!(s.profile()?, profile);
            assert_eq!(s.mutation_receipt(rkey)?, Some(receipt.clone()));
            assert_eq!(s.verify()?, usize::try_from(count).unwrap());
            Ok(())
        })
        .unwrap();
        let verify_after_ns = t_ver.elapsed().as_nanos() as u64;

        let compacted_after_path = pdir.join(format!("{name}-compact-after.pbyte"));
        let compacted_after_bytes = db.compact_copy(&compacted_after_path).unwrap();
        scratch_peak = scratch_peak.max(dir_bytes(dir));
        let db = Arc::try_unwrap(db).ok().expect("single owner");
        db.close();
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(db_path.with_extension("pb-lock"));

        let reopened = NativeDatabase::open_read_only(&compacted_after_path, opts).unwrap();
        let (n1, logical1, query1) = digest_state(&reopened, &targets, &c);
        assert_eq!(n1, count);
        assert_eq!(
            logical1, logical0,
            "restored logical digest mismatch on {name}"
        );
        assert_eq!(
            query1, query0,
            "restored query/witness digest mismatch on {name}"
        );
        reopened
            .read(&c, |s| {
                assert_eq!(s.profile()?, profile);
                assert_eq!(s.mutation_receipt(rkey)?, Some(receipt.clone()));
                Ok(())
            })
            .unwrap();
        reopened.close();
        let _ = std::fs::remove_file(&compacted_after_path);
        let _ = std::fs::remove_file(compacted_after_path.with_extension("pb-lock"));

        reports.push(json!({
            "profile": name,
            "format_revision": FORMAT_REVISION,
            "index_version": INDEX_VERSION,
            "extended_occurrence_positions": occ_positions,
            "compacted_before_bytes": compacted_before_bytes,
            "compacted_after_bytes": compacted_after_bytes,
            "ready_verified_ns": ready_verified_ns,
            "verify_after_ns": verify_after_ns,
            "single_replace_30_median_ms": percentile_ms(replace_samples.clone(), 1, 2),
            "single_replace_30_p95_ms": percentile_ms(replace_samples.clone(), 95, 100),
            "single_replace_samples_ns": replace_samples,
            "batch_256_insert_ms": round3(batch_insert_ns as f64 / 1_000_000.0),
            "batch_256_delete_ms": round3(batch_delete_ns as f64 / 1_000_000.0),
            "receipt_retry_ms": round3(receipt_retry_ns as f64 / 1_000_000.0),
            "restored_logical_sha256": logical1,
            "restored_query_witness_sha256": query1,
            "all_gates_passed": true
        }));
    }

    println!(
        "{}",
        json!({
            "records": count,
            "scratch_peak_bytes": scratch_peak,
            "process_hwm_kib": proc_hwm_kib(),
            "canonical_logical_sha256": baseline_logical,
            "canonical_query_witness_sha256": baseline_query,
            "profiles": reports,
            "scope": "Integrated production-API transactional durability, pinned-reader/stale-handle/rollback/cancel/receipt, compaction, reopen, and complete pre/post-restored logical + witness SHA-256 parity across Compact, Balanced, and Extended."
        })
    );
}
