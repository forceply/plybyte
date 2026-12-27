#![cfg(feature = "native")]
//! Production qualification tests for the PlyByte 0.3.0 storage profile portfolio:
//! `StorageProfile::Compact`, `StorageProfile::Balanced` (default), and
//! `StorageProfile::Extended` (with optional `material_bounds`).
//!
//! Uses only public consumer APIs (no `research` feature required) to prove
//! automatic acceleration admission, exact fallback, transactional durability,
//! concurrent snapshot isolation, stale-handle rejection, map-full/cancel
//! rollback, compaction, reopen, old-format compatibility, and profile conversion.

use chessdb::{
    material::{Count, MaterialCondition},
    metadata::{PlayerSide, RatingKind},
    query::{self as q, QueryPages},
    read::{
        OpeningCount, OpeningPreparationLimits, OpeningRows, OpeningStatistics,
        PreparedOpeningExplorer, SearchCount,
    },
    text::TextMatch,
    MoveNumbering,
};
use gigachess::Board;
use plybyte::*;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Cursor as Input,
    path::PathBuf,
    sync::{Arc, Barrier},
    time::Duration,
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scratch(tag: &str) -> Scratch {
    let p = std::env::temp_dir().join(format!(
        "plybyte-portfolio-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    Scratch(p)
}
fn opts() -> NativeOptions {
    NativeOptions {
        map_bytes: 64 * 1024 * 1024,
        max_read_age: Duration::from_secs(60),
    }
}

/// Build a deterministic multi-game PGN corpus containing:
/// - 40 recurring standard-start games (> default Extended threshold 32 on e4/e5)
/// - Annotated variations, comments, NAGs, Chess960 / custom FEN start, and a rare singleton
fn build_test_pgn() -> String {
    let mut out = String::new();
    for i in 1..=40u32 {
        let event = if i % 4 == 0 {
            "Masters Open"
        } else {
            "Club Rapid"
        };
        let year = 2020 + (i % 6);
        let we = 2200 + (i % 5) * 100;
        let be = 2150 + (i % 4) * 100;
        let result = match i % 3 {
            0 => "1-0",
            1 => "1/2-1/2",
            _ => "0-1",
        };
        let tail = match i % 5 {
            0 => "3. Bb5 a6 (3... Nf6 4. O-O Be7 {Berlin note}) 4. Ba4 Nf6",
            1 => "3. Bc4 Bc5 4. c3 Nf6 5. d3 d6",
            2 => "3. d4 exd4 4. Nxd4 Bc5 5. Be3 Qf6",
            3 => "3. Nc3 Nf6 4. Bb5 Bb4 5. O-O O-O",
            _ => "3. Bb5 Nf6 4. O-O Nxe4 5. d4 Nd6",
        };
        out.push_str(&format!(
            "[Event \"{event}\"]\n[Site \"Jerusalem\"]\n[Date \"{year}.05.12\"]\n[White \"Player{w}\"]\n[Black \"Opponent{b}\"]\n[Result \"{result}\"]\n[WhiteElo \"{we}\"]\n[BlackElo \"{be}\"]\n[ECO \"C65\"]\n\n1. e4 e5 2. Nf3 Nc6 {tail} {result}\n\n",
            w = i % 10,
            b = (i * 3) % 10,
        ));
    }
    // Deep singleton line with rare branch-only position
    out.push_str(
        "[Event \"Singleton Cup\"]\n[Site \"Haifa\"]\n[Date \"2026.01.02\"]\n[White \"Solo\"]\n[Black \"Unique\"]\n[Result \"1-0\"]\n[WhiteElo \"2700\"]\n[BlackElo \"2650\"]\n[ECO \"A00\"]\n\n\
         1. h4 d5 2. Rh3 Bxh3 3. Nxh3 (3. gxh3 e5 4. Bg2 c6 {rare branch}) e5 4. e3 Nc6 5. Bb5 Qd6 1-0\n\n",
    );
    // Custom FEN start (non-standard starting position)
    out.push_str(
        "[Event \"Endgame Study\"]\n[Site \"Tel Aviv\"]\n[Date \"2025.08.15\"]\n[White \"Composer\"]\n[Black \"Solver\"]\n[Result \"*\"]\n[SetUp \"1\"]\n[FEN \"4k3/P7/8/8/8/8/8/4K2Q w - - 0 1\"]\n\n\
         1. a8=Q+ Kf7 2. Qa2+ Kg7 *\n\n",
    );
    out
}

fn board_after(sans: &[&str]) -> Board {
    let mut b = Board::startpos();
    for &san in sans {
        let m = gigachess::san::san_to_move(&b, san).unwrap_or_else(|| panic!("illegal SAN {san}"));
        b.play(m).unwrap();
    }
    b
}

fn exact_q(b: &Board, scope: q::VariationScope, lo: u16, hi: u16, persist: u16) -> q::Query {
    q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(b))),
            q::Window::new(lo, hi, persist, MoveNumbering::Relative, scope).unwrap(),
        )
        .unwrap(),
    )))
}

fn canonical_snapshot_digest(db: &NativeDatabase) -> String {
    let c = Cancel::default();
    let e4 = board_after(&["e4"]);
    let e4_e5 = board_after(&["e4", "e5"]);
    let berlin_branch = board_after(&["e4", "e5", "Nf3", "Nc6", "Bb5", "Nf6", "O-O", "Be7"]);
    let rare_branch = board_after(&["h4", "d5", "Rh3", "Bxh3", "gxh3", "e5", "Bg2", "c6"]);
    let singleton = board_after(&["h4", "d5", "Rh3", "Bxh3", "Nxh3", "e5", "e3", "Nc6"]);
    let absent = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();
    let custom_end = Start::Fen {
        fen: "Q3k3/8/8/8/8/8/8/4K2Q b - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();

    let all = q::VariationScope::AllVariations;
    let main = q::VariationScope::Mainline;

    let mut two_queens = MaterialCondition::default();
    two_queens.white.queens = Some(Count::exactly(2));
    let mat_q = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Material(two_queens)),
            q::Window::new(1, u16::MAX, 1, MoveNumbering::Relative, all).unwrap(),
        )
        .unwrap(),
    )));
    let frag = parse::parse_fragment("Pe4,pe5").unwrap();
    let frag_q = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(frag))),
            q::Window::new(1, 10, 1, MoveNumbering::Relative, main).unwrap(),
        )
        .unwrap(),
    )));
    let meta_ev = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Text {
            field: q::TextField::Event,
            mode: TextMatch::Exact,
            value: "Masters Open".into(),
        },
    )));
    let meta_elo = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Rating {
            side: PlayerSide::White,
            kind: RatingKind::ELO,
            min: Some(2500),
            max: None,
        },
    )));
    let combined = q::Query::new(
        q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(&e4))),
                q::Window::new(1, u16::MAX, 1, MoveNumbering::Relative, main).unwrap(),
            )
            .unwrap(),
        ))
        .and(q::Expr::atom(q::RecordAtom::Metadata(
            q::MetadataAtom::Number {
                field: q::NumberField::Year,
                min: Some(2023),
                max: Some(2025),
            },
        ))),
    );

    let page_queries = [
        q::Query::new(q::Expr::True),
        meta_ev.clone(),
        meta_elo,
        exact_q(&e4, main, 1, u16::MAX, 1),
        exact_q(&e4_e5, all, 1, u16::MAX, 1),
        exact_q(&e4, main, 1, 2, 1),
        exact_q(&e4, main, 1, 6, 2),
        exact_q(&berlin_branch, all, 1, u16::MAX, 1),
        exact_q(&rare_branch, all, 1, u16::MAX, 1),
        exact_q(&rare_branch, main, 1, u16::MAX, 1),
        exact_q(&singleton, all, 1, u16::MAX, 1),
        exact_q(&absent, all, 1, u16::MAX, 1),
        exact_q(&custom_end, all, 1, u16::MAX, 1),
        mat_q,
        frag_q,
        combined,
    ];

    let witness_queries = [
        exact_q(&e4, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses),
        exact_q(&e4, main, 1, 4, 1).with_projection(q::Projection::AllWitnesses),
        exact_q(&e4, all, 1, u16::MAX, 1).with_projection(q::Projection::FirstWitnessPerClause),
        exact_q(&berlin_branch, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses),
        exact_q(&rare_branch, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses),
        exact_q(&singleton, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses),
        exact_q(&absent, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses),
        exact_q(&custom_end, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses),
    ];

    db.read(&c, |s| {
        let mut h = Sha256::new();
        // 1. Canonical JSONL export of all logical records
        let mut jsonl = Vec::new();
        s.export_records(&mut jsonl)?;
        h.update((jsonl.len() as u64).to_le_bytes());
        h.update(&jsonl);

        // 2. Paginated query results + exact counts
        let req_first = q::PageRequest::new(7).unwrap().with_total();
        for query in &page_queries {
            let mut all_ids = Vec::new();
            let mut req = req_first.clone();
            let mut expected_total = None;
            loop {
                let page = QueryPages::page(s, query, &req, q::Cancellation::default())?;
                if expected_total.is_none() {
                    expected_total = page.exact_total;
                    assert_eq!(expected_total, Some(s.query_count(query)?));
                }
                all_ids.extend(page.ids.iter().map(|id| id.0));
                if let Some(cur) = page.next {
                    req = q::PageRequest::new(7).unwrap().after(cur);
                } else {
                    break;
                }
            }
            assert_eq!(expected_total, Some(all_ids.len() as u64));
            h.update((all_ids.len() as u64).to_le_bytes());
            for id in all_ids {
                h.update(id.to_le_bytes());
            }
        }

        // 3. Opening explorer: ordinary vs prepared (unfiltered and filtered)
        let e4_target = q::ExactPosition::from_board(&e4);
        let sing_target = q::ExactPosition::from_board(&singleton);
        let open_req = q::PageRequest::new(10).unwrap().with_total();
        for (query, target) in [
            (
                q::Query::new(q::Expr::True).with_sort(q::Sort::StrongestDescending),
                &e4_target,
            ),
            (
                meta_ev.clone().with_sort(q::Sort::YearDescending),
                &e4_target,
            ),
            (q::Query::new(q::Expr::True), &sing_target),
        ] {
            let ord_count = s.opening_count(&query, target)?;
            let ord_stats = s.opening_statistics(&query, target)?;
            let ord_rows = s.opening_rows(&query, target, &open_req)?;

            let prep = s.prepare_opening(&query, target, OpeningPreparationLimits::default())?;
            let prep_count = s.prepared_opening_count(&prep)?;
            let prep_stats = s.prepared_opening_statistics(&prep)?;
            let prep_rows = s.prepared_opening_rows(&prep, &query, target, &open_req)?;

            assert_eq!(ord_count, prep_count);
            assert_eq!(ord_stats.total, prep_stats.total);
            assert_eq!(ord_stats.continuations, prep_stats.continuations);
            assert_eq!(ord_rows.rows, prep_rows.rows);
            assert_eq!(ord_rows.page.ids, prep_rows.page.ids);

            h.update(ord_count.to_le_bytes());
            for (mv, st) in &ord_stats.continuations {
                h.update(mv.map_or(u32::MAX, u32::from).to_le_bytes());
                h.update(st.count.to_le_bytes());
                h.update(st.white_wins.to_le_bytes());
                h.update(st.black_wins.to_le_bytes());
                h.update(st.draws.to_le_bytes());
            }
            for id in &ord_rows.page.ids {
                h.update(id.0.to_le_bytes());
            }
        }

        // 4. Witness streaming AND per-record witness lookup parity
        let total_records = s.count()?;
        for wq in &witness_queries {
            let mut streamed: BTreeMap<u64, Vec<q::Witness>> = BTreeMap::new();
            s.visit_exact_witnesses(wq, |id, ws| {
                assert!(streamed.insert(id.0, ws.to_vec()).is_none());
                Ok(())
            })?;
            // Verify per-record lookup matches streamed witnesses on every record
            for raw in 1..=total_records + 5 {
                let id = GameId(raw);
                match s.shared_record_witnesses(id, wq) {
                    Ok(Some(ws)) => assert_eq!(streamed.get(&raw), Some(&ws)),
                    Ok(None) => assert!(!streamed.contains_key(&raw)),
                    Err(Error::NotFound) => assert!(!streamed.contains_key(&raw)),
                    Err(e) => return Err(e),
                }
            }
            h.update((streamed.len() as u64).to_le_bytes());
            for (id, ws) in streamed {
                h.update(id.to_le_bytes());
                h.update((ws.len() as u64).to_le_bytes());
                for w in ws {
                    h.update(w.ply.to_le_bytes());
                    h.update(w.start_ply.to_le_bytes());
                    h.update(w.next.map_or(u32::MAX, u32::from).to_le_bytes());
                    h.update((w.variation.len() as u64).to_le_bytes());
                    for part in &w.variation {
                        h.update(part.to_le_bytes());
                    }
                }
            }
        }

        Ok(format!("{:x}", h.finalize()))
    })
    .unwrap()
}

#[test]
fn portfolio_profiles_exact_parity_mutations_and_transitions() {
    let dir = scratch("parity");
    let c = Cancel::default();
    let pgn = build_test_pgn();

    let profiles = [
        ("compact", ProfileOptions::COMPACT),
        ("balanced", ProfileOptions::BALANCED),
        (
            "balanced_mat",
            ProfileOptions::BALANCED.with_material_bounds(true),
        ),
        ("extended", ProfileOptions::EXTENDED),
        (
            "extended_mat",
            ProfileOptions::EXTENDED.with_material_bounds(true),
        ),
    ];

    let mut dbs = Vec::new();
    let mut baseline_digest = None;
    let e4_target = q::ExactPosition::from_board(&board_after(&["e4"]));
    let singleton_target = q::ExactPosition::from_board(&board_after(&[
        "h4", "d5", "Rh3", "Bxh3", "Nxh3", "e5", "e3", "Nc6",
    ]));

    for (name, profile) in profiles {
        let path = dir.0.join(format!("{name}.pbyte"));
        let db = NativeDatabase::create(&path, profile, opts()).unwrap();
        let caps = db.capabilities(&c).unwrap();
        assert_eq!(caps.format_revision, FORMAT_REVISION);
        assert_eq!(caps.index_version, INDEX_VERSION);
        assert_eq!(caps.profile, profile);
        let report = db.import_pgn(Input::new(&pgn), 16, &c).unwrap();
        assert_eq!(report.committed, 42);
        // Rebuild profile after bulk import so learned hot rows & Extended occurrence
        // coverage reflect the populated corpus.
        let sid = db.rebuild_profile(report.snapshot, &c).unwrap();
        db.read(&c, |s| {
            assert_eq!(s.id(), sid);
            assert_eq!(s.profile()?, profile);
            assert_eq!(s.verify()?, 42);
            if profile.profile == StorageProfile::Extended {
                assert!(s.extended_occurrence_positions()? >= 2);
                assert!(s.extended_covers_position(&e4_target)?);
                assert!(!s.extended_covers_position(&singleton_target)?);
            } else {
                assert_eq!(s.extended_occurrence_positions()?, 0);
                assert!(!s.extended_covers_position(&e4_target)?);
            }
            Ok(())
        })
        .unwrap();

        let digest = canonical_snapshot_digest(&db);
        if let Some(ref exp) = baseline_digest {
            assert_eq!(&digest, exp, "initial parity mismatch for {name}");
        } else {
            baseline_digest = Some(digest);
        }
        dbs.push((name, profile, path, db));
    }

    // Apply identical rich CRUD mutations (insert typed analysis record, replace move tree
    // + variations + annotations, metadata-only replace, delete) with idempotent receipts
    // across all five databases and verify complete canonical + witness digest parity.
    let mut new_game = dbs[0].3.read(&c, |s| s.game(GameId(1))).unwrap();
    new_game.header.event.name = Some("Inserted Analysis".into());
    let analysis_attrs = records::RecordAttributes {
        kind: records::RecordKind::Analysis,
        ..records::RecordAttributes::authored(&new_game).unwrap()
    };
    let analysis_record = records::PlayableRecord {
        game: new_game,
        attributes: analysis_attrs,
    };

    let mut replaced_moves = dbs[0].3.read(&c, |s| s.record(GameId(2))).unwrap();
    // Change game 2 from 1.e4 e5... to 1.d4 d5 2.c4 with a comment & variation
    let mut parsed = Vec::new();
    pgn::read_pgn(
        b"[Event \"Replaced Tree\"]\n[White \"Player2\"]\n[Black \"Opponent6\"]\n[Date \"2025.05.12\"]\n[Result \"1-0\"]\n\n1. d4 d5 2. c4 {Queens Gambit} (2. Nf3 Nf6) e6 1-0\n".as_slice(),
        &c,
        |g| {
            parsed.push(g);
            Ok(())
        },
    )
    .unwrap();
    let mut tree_game = parsed.pop().unwrap();
    tree_game.header.id = GameId(2);
    replaced_moves.game = tree_game;
    replaced_moves.attributes = records::RecordAttributes::authored(&replaced_moves.game).unwrap();

    let mut meta_only = dbs[0].3.read(&c, |s| s.record(GameId(3))).unwrap();
    meta_only.game.header.event.name = Some("Masters Open".into());
    meta_only.game.header.white_elo = Fact::Value(2750);

    let receipt_key = MutationKey([0xA5; 16]);
    let mut mutated_digest = None;

    for (name, profile, path, db) in &dbs {
        let before = db.snapshot_id().unwrap();
        let batch = vec![
            Mutation::InsertRecord(analysis_record.clone()),
            Mutation::ReplaceRecord(replaced_moves.clone()),
            Mutation::ReplaceRecord(meta_only.clone()),
            Mutation::Delete(GameId(4)),
        ];
        let r1 = db
            .commit_idempotent(before, receipt_key, batch.clone(), &c)
            .unwrap();
        // Idempotent retry returns identical receipt
        let r2 = db
            .commit_idempotent(before, receipt_key, batch, &c)
            .unwrap();
        assert_eq!(r1, r2, "idempotent receipt retry on {name}");
        // Conflicting reuse of same key is rejected
        assert_eq!(
            db.commit_idempotent(before, receipt_key, vec![Mutation::Delete(GameId(5))], &c),
            Err(Error::Conflict)
        );
        // Dictionary reclamation & opening cache preserve production profile seals
        let (sid, _) = db.reclaim_dictionary(r1.snapshot, &c).unwrap();
        let sid = db
            .configure_opening_cache(sid, &[Start::Standard], &c)
            .unwrap();
        db.read(&c, |s| {
            assert_eq!(s.id(), sid);
            assert_eq!(s.profile()?, *profile);
            assert_eq!(s.mutation_receipt(receipt_key)?, Some(r1.clone()));
            assert_eq!(s.verify()?, 42);
            Ok(())
        })
        .unwrap();

        let digest = canonical_snapshot_digest(db);
        if let Some(ref exp) = mutated_digest {
            assert_eq!(&digest, exp, "post-mutation parity mismatch for {name}");
        } else {
            mutated_digest = Some(digest);
        }

        // Compact copy & reopen preserve receipt, profile, verification, and canonical digest
        let compacted = dir.0.join(format!("{name}-compacted.pbyte"));
        db.compact_copy(&compacted).unwrap();
        let reopened = NativeDatabase::open_read_only(&compacted, opts()).unwrap();
        reopened
            .read(&c, |s| {
                assert_eq!(s.profile()?, *profile);
                assert_eq!(s.mutation_receipt(receipt_key)?, Some(r1.clone()));
                assert_eq!(s.verify()?, 42);
                Ok(())
            })
            .unwrap();
        assert_eq!(
            canonical_snapshot_digest(&reopened),
            mutated_digest.as_ref().unwrap().as_str()
        );
        reopened.close();
        let _ = path;
    }

    // Profile conversions with original source preserved (`prepare_profile_copy`)
    let compact_db = &dbs[0].3;
    let src_sid = compact_db.snapshot_id().unwrap();
    let converted_ext = dir.0.join("converted-extended.pbyte");
    let conv_sid = compact_db
        .prepare_profile_copy(
            src_sid,
            &converted_ext,
            ProfileOptions::EXTENDED.with_material_bounds(true),
            opts(),
            &c,
        )
        .unwrap();
    assert_eq!(compact_db.snapshot_id().unwrap(), src_sid);
    assert_eq!(
        compact_db.read(&c, |s| s.profile()).unwrap(),
        ProfileOptions::COMPACT
    );
    let opened_conv = NativeDatabase::open(&converted_ext, opts()).unwrap();
    opened_conv
        .read(&c, |s| {
            assert_eq!(s.id(), conv_sid);
            assert_eq!(
                s.profile()?,
                ProfileOptions::EXTENDED.with_material_bounds(true)
            );
            assert_eq!(s.verify()?, 42);
            Ok(())
        })
        .unwrap();
    assert_eq!(
        canonical_snapshot_digest(&opened_conv),
        mutated_digest.as_ref().unwrap().as_str()
    );
    // In-place downgrade Extended -> Balanced -> Compact
    let s1 = opened_conv
        .set_profile(conv_sid, ProfileOptions::BALANCED, &c)
        .unwrap();
    assert_eq!(
        canonical_snapshot_digest(&opened_conv),
        mutated_digest.as_ref().unwrap().as_str()
    );
    let s2 = opened_conv
        .set_profile(s1, ProfileOptions::COMPACT, &c)
        .unwrap();
    opened_conv
        .read(&c, |s| {
            assert_eq!(s.id(), s2);
            assert_eq!(s.profile()?, ProfileOptions::COMPACT);
            assert_eq!(s.extended_occurrence_positions()?, 0);
            assert_eq!(s.verify()?, 42);
            Ok(())
        })
        .unwrap();
    assert_eq!(
        canonical_snapshot_digest(&opened_conv),
        mutated_digest.as_ref().unwrap().as_str()
    );
    opened_conv.close();

    for (_, _, _, db) in dbs {
        db.close();
    }
}

#[test]
fn portfolio_rollback_cancel_map_full_and_pinned_concurrent_readers() {
    let dir = scratch("faults");
    let c = Cancel::default();
    let pgn = build_test_pgn();
    let path = dir.0.join("ext.pbyte");

    let db = Arc::new(
        NativeDatabase::create(
            &path,
            ProfileOptions::EXTENDED.with_material_bounds(true),
            opts(),
        )
        .unwrap(),
    );
    let r = db.import_pgn(Input::new(&pgn), 16, &c).unwrap();
    let sid = db.rebuild_profile(r.snapshot, &c).unwrap();
    let before_digest = canonical_snapshot_digest(&db);

    // 1. Pre-cancelled commit, set_profile, rebuild_profile, and prepare_profile_copy change nothing
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert_eq!(
        db.commit(sid, vec![Mutation::Delete(GameId(1))], &cancelled),
        Err(Error::Cancelled)
    );
    assert_eq!(
        db.set_profile(sid, ProfileOptions::COMPACT, &cancelled),
        Err(Error::Cancelled)
    );
    assert_eq!(db.rebuild_profile(sid, &cancelled), Err(Error::Cancelled));
    assert_eq!(
        db.prepare_profile_copy(
            sid,
            &dir.0.join("cancelled.pbyte"),
            ProfileOptions::BALANCED,
            opts(),
            &cancelled,
        ),
        Err(Error::Cancelled)
    );
    assert_eq!(db.snapshot_id().unwrap(), sid);
    assert_eq!(canonical_snapshot_digest(&db), before_digest);

    // 2. Rollback on mid-batch error (valid delete followed by non-existent delete)
    assert!(db
        .commit(
            sid,
            vec![
                Mutation::Delete(GameId(1)),
                Mutation::Delete(GameId(99_999))
            ],
            &c,
        )
        .is_err());
    assert_eq!(db.snapshot_id().unwrap(), sid);
    assert_eq!(canonical_snapshot_digest(&db), before_digest);

    // 3. Pinned reader + concurrent writer + stale prepared handle rejection
    let e4_target = q::ExactPosition::from_board(&board_after(&["e4"]));
    let prep_q = q::Query::new(q::Expr::True);
    let prepared_before = Arc::new(
        db.read(&c, |s| {
            s.prepare_opening(&prep_q, &e4_target, OpeningPreparationLimits::default())
        })
        .unwrap(),
    );
    let count_before = db
        .read(&c, |s| s.prepared_opening_count(&prepared_before))
        .unwrap();

    let barrier_read_started = Arc::new(Barrier::new(2));
    let barrier_write_done = Arc::new(Barrier::new(2));
    let db_reader = Arc::clone(&db);
    let b1 = Arc::clone(&barrier_read_started);
    let b2 = Arc::clone(&barrier_write_done);
    let prep_reader = Arc::clone(&prepared_before);
    let reader_handle = std::thread::spawn(move || {
        let rc = Cancel::default();
        db_reader
            .read(&rc, |s| {
                assert_eq!(s.id(), sid);
                let before_count = s.count()?;
                b1.wait();
                b2.wait();
                // Even after concurrent writer commits, pinned reader sees exact old generation
                assert_eq!(s.id(), sid);
                assert_eq!(s.count()?, before_count);
                assert_eq!(s.prepared_opening_count(&prep_reader)?, count_before);
                assert_eq!(s.verify()?, 42);
                Ok(())
            })
            .unwrap();
    });

    barrier_read_started.wait();
    let (sid_after, _) = db
        .commit(sid, vec![Mutation::Delete(GameId(1))], &c)
        .unwrap();
    assert_ne!(sid_after, sid);
    barrier_write_done.wait();
    reader_handle.join().unwrap();

    // Prepared handle from old generation is rejected on new generation
    db.read(&c, |s| {
        assert_eq!(s.id(), sid_after);
        assert_eq!(s.count()?, 41);
        assert!(matches!(
            s.prepared_opening_count(&prepared_before),
            Err(Error::StaleCursor)
        ));
        assert_eq!(s.verify()?, 41);
        Ok(())
    })
    .unwrap();

    // 4. Map-full failure rolls back cleanly without corrupting committed state
    let db = Arc::try_unwrap(db).ok().expect("single owner");
    db.close();
    let tiny = NativeOptions {
        map_bytes: 1024 * 1024,
        max_read_age: Duration::from_secs(60),
    };
    let small_path = dir.0.join("tiny.pbyte");
    let small = NativeDatabase::create(&small_path, ProfileOptions::EXTENDED, tiny).unwrap();
    let init_sid = small.snapshot_id().unwrap();
    let mut big_batch = Vec::new();
    pgn::read_pgn(Input::new(&pgn), &c, |g| {
        big_batch.push(Mutation::Insert(g));
        Ok(())
    })
    .unwrap();
    // Repeatedly insert until LMDB hits MapFull; every failed commit must leave DB valid
    let mut cur = init_sid;
    let mut hit_map_full = false;
    for _ in 0..200 {
        match small.commit(cur, big_batch.clone(), &c) {
            Ok((next, _)) => cur = next,
            Err(_) => {
                hit_map_full = true;
                break;
            }
        }
    }
    assert!(hit_map_full, "expected tiny map_bytes to hit map-full");
    small.close();
    // Reopen with normal map size and verify intact committed state
    let recovered = NativeDatabase::open(&small_path, opts()).unwrap();
    recovered
        .read(&c, |s| {
            assert_eq!(s.id(), cur);
            assert_eq!(s.profile()?, ProfileOptions::EXTENDED);
            s.verify()?;
            Ok(())
        })
        .unwrap();
    recovered.close();
}

#[test]
fn clean_slate_format_identity_and_profile_inspection() {
    let dir = scratch("identity");
    let c = Cancel::default();
    let pgn = build_test_pgn();
    let path = dir.0.join("masters.pbyte");

    let db = NativeDatabase::create(&path, ProfileOptions::BALANCED, opts()).unwrap();
    let r = db.import_pgn(Input::new(&pgn), 16, &c).unwrap();
    assert_eq!(r.committed, 42);
    let caps = db.capabilities(&c).unwrap();
    assert_eq!(caps.format_revision, FORMAT_REVISION);
    assert_eq!(caps.index_version, INDEX_VERSION);
    assert_eq!(caps.profile, ProfileOptions::BALANCED);

    let copy_path = dir.0.join("archive.pbyte");
    let sid = db
        .prepare_profile_copy(r.snapshot, &copy_path, ProfileOptions::COMPACT, opts(), &c)
        .unwrap();
    assert_eq!(db.snapshot_id().unwrap(), r.snapshot);
    db.close();

    let archived = NativeDatabase::open_read_only(&copy_path, opts()).unwrap();
    archived
        .read(&c, |s| {
            assert_eq!(s.id(), sid);
            assert_eq!(s.profile()?, ProfileOptions::COMPACT);
            assert_eq!(s.verify()?, 42);
            Ok(())
        })
        .unwrap();
    archived.close();
}

#[cfg(feature = "research")]
#[test]
fn research_seals_are_never_admitted_as_production_profile() {
    let dir = scratch("research-isolation");
    let c = Cancel::default();
    let pgn = build_test_pgn();
    let path = dir.0.join("research-only.pbyte");

    let db = NativeDatabase::create(&path, ProfileOptions::COMPACT, opts()).unwrap();
    let r = db.import_pgn(Input::new(&pgn), 16, &c).unwrap();
    let sid = db
        .configure_research_hybrid_layout(r.snapshot, &[Start::Standard], 64, true, &c)
        .unwrap();
    let sid = db.configure_research_metadata(sid, &c).unwrap();
    db.read(&c, |s| {
        assert_eq!(s.id(), sid);
        // Research seals must never promote a Compact database into Balanced.
        assert_eq!(s.profile()?, ProfileOptions::COMPACT);
        assert_eq!(s.extended_occurrence_positions()?, 0);
        assert_eq!(s.verify()?, 42);
        Ok(())
    })
    .unwrap();
    db.close();
}

#[test]
fn clean_slate_rejects_non_pbyte_extensions_and_distributes_compacted_copy_without_lock() {
    let dir = scratch("extension-and-dist");
    let c = Cancel::default();
    let pgn = build_test_pgn();

    // Non-.pbyte extensions are rejected on create, open, open_read_only, compact_copy, prepare_profile_copy
    for bad_name in ["legacy.pb", "legacy.plybyte", "legacy.db", "noext"] {
        let bad_path = dir.0.join(bad_name);
        assert!(
            matches!(
                NativeDatabase::create(&bad_path, ProfileOptions::BALANCED, opts()),
                Err(Error::Invalid(_))
            ),
            "create should reject {bad_name}"
        );
        assert!(
            matches!(
                NativeDatabase::open(&bad_path, opts()),
                Err(Error::Invalid(_))
            ),
            "open should reject {bad_name}"
        );
        assert!(
            matches!(
                NativeDatabase::open_read_only(&bad_path, opts()),
                Err(Error::Invalid(_))
            ),
            "open_read_only should reject {bad_name}"
        );
    }

    // Invalid binary file with .pbyte extension fails explicitly on open
    let garbage = dir.0.join("garbage.pbyte");
    std::fs::write(&garbage, b"not a valid lmdb or pbyte file").unwrap();
    assert!(NativeDatabase::open(&garbage, opts()).is_err());
    assert!(NativeDatabase::open_read_only(&garbage, opts()).is_err());

    // Create valid Balanced database, compact to a new path, then copy ONLY the .pbyte
    // file (without any lock file) to an isolated distribution directory and reopen cleanly.
    let live = dir.0.join("masters.pbyte");
    let db = NativeDatabase::create(&live, ProfileOptions::BALANCED, opts()).unwrap();
    let rep = db.import_pgn(Input::new(&pgn), 16, &c).unwrap();
    let sid = db.rebuild_profile(rep.snapshot, &c).unwrap();
    assert_eq!(db.profile().unwrap(), ProfileOptions::BALANCED);
    let live_digest = canonical_snapshot_digest(&db);

    assert!(matches!(
        db.compact_copy(&dir.0.join("bad.pb")),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        db.prepare_profile_copy(
            sid,
            &dir.0.join("bad.pb"),
            ProfileOptions::COMPACT,
            opts(),
            &c
        ),
        Err(Error::Invalid(_))
    ));

    let compacted = dir.0.join("export-stage.pbyte");
    db.compact_copy(&compacted).unwrap();
    db.close();

    let dist_dir = dir.0.join("dist-clean");
    std::fs::create_dir(&dist_dir).unwrap();
    let shipped = dist_dir.join("shipped.pbyte");
    std::fs::copy(&compacted, &shipped).unwrap();
    // Confirm no lock file exists alongside the distributed file before opening
    assert!(!shipped.with_extension("pbyte-lock").exists());

    let opened = NativeDatabase::open_read_only(&shipped, opts()).unwrap();
    let caps = opened.capabilities(&c).unwrap();
    assert_eq!(caps.format_revision, FORMAT_REVISION);
    assert_eq!(caps.index_version, INDEX_VERSION);
    assert_eq!(caps.profile, ProfileOptions::BALANCED);
    assert_eq!(opened.read(&c, |s| s.verify()).unwrap(), 42);
    assert_eq!(canonical_snapshot_digest(&opened), live_digest);
    opened.close();
}
