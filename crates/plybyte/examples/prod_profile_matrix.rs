//! Targeted paired 100K/1M production profile matrix for PlyByte 0.3.0:
//! compares `StorageProfile::Compact`, `StorageProfile::Balanced` (default),
//! and `StorageProfile::Extended` (`density32`, `span 16,384`) using ONLY public
//! consumer APIs over `.pbyte` files with complete SHA-256 canonical parity.

use chessdb::{
    material::{Count, MaterialCondition},
    query::{self as q, QueryPages},
    read::{
        OpeningCount, OpeningPreparationLimits, OpeningRows, OpeningStatistics,
        PreparedOpeningExplorer,
    },
    text::TextMatch,
    MoveNumbering,
};
use gigachess::{Board, Move};
use plybyte::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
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

fn stats_ms(samples: &[u64]) -> Value {
    let mut s = samples.to_vec();
    s.sort_unstable();
    let n = s.len();
    let med = if n == 0 { 0 } else { s[n / 2] };
    let p95 = if n == 0 {
        0
    } else {
        s[((n * 95).div_ceil(100)).saturating_sub(1).min(n - 1)]
    };
    json!({
        "sample_count": n,
        "median_ms": round3(med as f64 / 1_000_000.0),
        "p95_ms": round3(p95 as f64 / 1_000_000.0),
        "samples_ns": samples
    })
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

fn page_digest(
    db: &NativeDatabase,
    query: &q::Query,
    req: &q::PageRequest,
    c: &Cancel,
) -> (u64, String) {
    db.read(c, |s| {
        let p = QueryPages::page(s, query, req, q::Cancellation::default())?;
        let total = p.exact_total.unwrap();
        let mut h = Sha256::new();
        h.update(total.to_le_bytes());
        h.update((p.ids.len() as u64).to_le_bytes());
        for id in &p.ids {
            h.update(id.0.to_le_bytes());
        }
        Ok((total, format!("{:x}", h.finalize())))
    })
    .unwrap()
}

fn witness_batch_digest(
    db: &NativeDatabase,
    queries: &[q::Query],
    c: &Cancel,
) -> (u64, u64, String) {
    db.read(c, |s| {
        let mut h = Sha256::new();
        let mut total_games = 0u64;
        let mut total_wits = 0u64;
        for qy in queries {
            let mut games = 0u64;
            let mut wits = 0u64;
            s.visit_exact_witnesses(qy, |id, ws| {
                games += 1;
                wits += ws.len() as u64;
                h.update(id.0.to_le_bytes());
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
                Ok(())
            })?;
            h.update(games.to_le_bytes());
            h.update(wits.to_le_bytes());
            total_games += games;
            total_wits += wits;
        }
        Ok((total_games, total_wits, format!("{:x}", h.finalize())))
    })
    .unwrap()
}

fn opening_digest(
    db: &NativeDatabase,
    query: &q::Query,
    target: &q::ExactPosition,
    req: &q::PageRequest,
    prepared: bool,
    c: &Cancel,
) -> (u64, String) {
    db.read(c, |s| {
        let (cnt, stats, rows) = if prepared {
            let p = s.prepare_opening(query, target, OpeningPreparationLimits::default())?;
            (
                s.prepared_opening_count(&p)?,
                s.prepared_opening_statistics(&p)?,
                s.prepared_opening_rows(&p, query, target, req)?,
            )
        } else {
            (
                s.opening_count(query, target)?,
                s.opening_statistics(query, target)?,
                s.opening_rows(query, target, req)?,
            )
        };
        let mut h = Sha256::new();
        h.update(cnt.to_le_bytes());
        for (mv, st) in &stats.continuations {
            h.update(mv.map_or(u32::MAX, u32::from).to_le_bytes());
            h.update(st.count.to_le_bytes());
            h.update(st.white_wins.to_le_bytes());
            h.update(st.black_wins.to_le_bytes());
            h.update(st.draws.to_le_bytes());
        }
        for id in &rows.page.ids {
            h.update(id.0.to_le_bytes());
        }
        Ok((cnt, format!("{:x}", h.finalize())))
    })
    .unwrap()
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!(
        args.len() >= 3,
        "usage: prod_profile_matrix <source.pbyte> <workdir> [--blocks N]"
    );
    let src_path = Path::new(&args[1]);
    let dir = Path::new(&args[2]);
    let blocks: usize = args
        .windows(2)
        .find(|w| w[0] == "--blocks")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(5);
    std::fs::create_dir_all(dir).unwrap();

    let opts = NativeOptions {
        map_bytes: 16usize << 30,
        max_read_age: Duration::from_secs(1800),
    };
    let c = Cancel::default();
    let src = NativeDatabase::open_read_only(src_path, opts).unwrap();
    let count = src.read(&c, |s| s.count()).unwrap();
    let src_sid = src.snapshot_id().unwrap();

    // 1. Build Compact, Balanced, Extended via public prepare_profile_copy
    let mut scratch_peak = 0u64;
    let build_profile = |name: &str, profile: ProfileOptions, peak: &mut u64| {
        let work = dir.join(format!("{name}-work.pbyte"));
        let final_path = dir.join(format!("{name}.pbyte"));
        let t = Instant::now();
        src.prepare_profile_copy(src_sid, &work, profile, opts, &c)
            .unwrap();
        let ready_ns = t.elapsed().as_nanos() as u64;
        let db_w = NativeDatabase::open_read_only(&work, opts).unwrap();
        let bytes = db_w.compact_copy(&final_path).unwrap();
        db_w.close();
        *peak = (*peak).max(dir_bytes(dir));
        let _ = std::fs::remove_file(&work);
        let _ = std::fs::remove_file(work.with_extension("pbyte-lock"));
        let db = NativeDatabase::open_read_only(&final_path, opts).unwrap();
        let caps = db.capabilities(&c).unwrap();
        assert_eq!(caps.format_revision, FORMAT_REVISION);
        assert_eq!(caps.index_version, INDEX_VERSION);
        assert_eq!(caps.profile, profile);
        (db, bytes, ready_ns, caps.extended_occurrence_positions)
    };

    let (compact_db, compact_bytes, compact_ready_ns, _) =
        build_profile("compact", ProfileOptions::COMPACT, &mut scratch_peak);
    let (balanced_db, balanced_bytes, balanced_ready_ns, _) =
        build_profile("balanced", ProfileOptions::BALANCED, &mut scratch_peak);
    let (extended_db, extended_bytes, extended_ready_ns, extended_occ) =
        build_profile("extended", ProfileOptions::EXTENDED, &mut scratch_peak);

    // 2. Select deterministic corpus-derived targets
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
    let absent_board = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();

    let (sample_event, sample_year, sparse_board, singleton_boards, sweep_boards) = src
        .read(&c, |s| {
            let mut event = None;
            let mut year = None;
            let mut sparse = None;
            let mut singletons = Vec::new();
            let mut seen_sing = BTreeSet::new();
            let mut sweep = Vec::new();
            for i in 0..8192u64 {
                let id = GameId(1 + (137 + i * 7919) % count);
                let g = match s.game(id) {
                    Ok(g) => g,
                    Err(Error::NotFound) => continue,
                    Err(e) => return Err(e),
                };
                if event.is_none() {
                    if let (Some(ev), Some(yr)) =
                        (g.header.event.name.as_deref(), g.header.date.year_opt())
                    {
                        if !ev.trim().is_empty() && ev.trim() != "?" && yr >= 1950 {
                            event = Some(ev.trim().to_owned());
                            year = Some(u32::from(yr));
                        }
                    }
                }
                if g.start == Start::Standard && g.line.moves.len() >= 36 {
                    let mut b = g.start.board()?;
                    for (ply, node) in g.line.moves.iter().take(36).enumerate() {
                        b.play(Move::from_word(node.word)).unwrap();
                        if sweep.len() < 32 && ply < 32 {
                            sweep.push(b);
                        }
                        if ply == 11 && sparse.is_none() {
                            sparse = Some(b);
                        }
                        if ply == 35 && singletons.len() < 16 {
                            let fen = b.to_fen();
                            if seen_sing.insert(fen) {
                                singletons.push(b);
                            }
                        }
                    }
                }
                if event.is_some()
                    && sparse.is_some()
                    && singletons.len() == 16
                    && sweep.len() == 32
                {
                    break;
                }
            }
            if singletons.is_empty() {
                singletons.push(e4_board);
            }
            if sweep.is_empty() {
                sweep.push(e4_board);
            }
            Ok((
                event.unwrap_or_else(|| "Rated Blitz game".into()),
                year.unwrap_or(2020),
                sparse.unwrap_or(e4_board),
                singletons,
                sweep,
            ))
        })
        .unwrap();

    let all = q::VariationScope::AllVariations;
    let main_scope = q::VariationScope::Mainline;
    let req = q::PageRequest::new(25).unwrap().with_total();

    let mut three_q = MaterialCondition::default();
    three_q.white.queens = Some(Count::exactly(3));
    let mat_q = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Material(three_q)),
            q::Window::new(1, u16::MAX, 1, MoveNumbering::Relative, all).unwrap(),
        )
        .unwrap(),
    )));
    let ev_q = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Text {
            field: q::TextField::Event,
            mode: TextMatch::Exact,
            value: sample_event.clone(),
        },
    )));
    let yr_q = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Number {
            field: q::NumberField::Year,
            min: Some(sample_year),
            max: Some(sample_year),
        },
    )));

    let arms: [(&str, &NativeDatabase); 3] = [
        ("compact", &compact_db),
        ("balanced", &balanced_db),
        ("extended", &extended_db),
    ];

    // 3. Ordinary pages (rotated paired)
    let page_workloads = [
        ("meta_selective_event", ev_q.clone(), blocks),
        ("meta_year", yr_q, blocks),
        (
            "exact_dense_e4",
            exact_q(&e4_board, main_scope, 1, u16::MAX),
            blocks.min(3),
        ),
        (
            "exact_sparse_ply12",
            exact_q(&sparse_board, all, 1, u16::MAX),
            blocks.min(3),
        ),
        (
            "exact_deep_singleton",
            exact_q(&singleton_boards[0], all, 1, u16::MAX),
            blocks.min(3),
        ),
        (
            "exact_absent",
            exact_q(&absent_board, all, 1, u16::MAX),
            blocks.min(3),
        ),
        (
            "exact_finite_window",
            exact_q(&e4_board, main_scope, 1, 2),
            blocks,
        ),
        ("material_three_queens", mat_q, 1),
    ];

    let mut page_reports = Vec::new();
    for (label, qy, reps) in page_workloads {
        let (exp_total, exp_hash) = page_digest(&compact_db, &qy, &req, &c);
        for (aname, db) in &arms[1..] {
            let (t, h) = page_digest(db, &qy, &req, &c);
            assert_eq!(
                (t, h),
                (exp_total, exp_hash.clone()),
                "{label} parity on {aname}"
            );
        }
        let mut samples: BTreeMap<&str, Vec<u64>> =
            arms.iter().map(|(n, _)| (*n, Vec::new())).collect();
        for r in 0..reps {
            for j in 0..arms.len() {
                let idx = (j + r) % arms.len();
                let (aname, db) = arms[idx];
                let t = Instant::now();
                let (tot, h) = page_digest(db, &qy, &req, &c);
                let ns = t.elapsed().as_nanos() as u64;
                assert_eq!((tot, h), (exp_total, exp_hash.clone()));
                samples.get_mut(aname).unwrap().push(ns);
            }
        }
        let mut arm_map = serde_json::Map::new();
        for (aname, s) in samples {
            arm_map.insert(aname.into(), stats_ms(&s));
        }
        page_reports.push(json!({
            "workload": label,
            "exact_total": exp_total,
            "canonical_sha256": exp_hash,
            "arms": arm_map
        }));
    }

    // 4. Opening workloads (rotated paired)
    let e4_target = q::ExactPosition::from_board(&e4_board);
    let sparse_target = q::ExactPosition::from_board(&sparse_board);
    let open_workloads = [
        (
            "opening_e4_ordinary",
            q::Query::new(q::Expr::True),
            &e4_target,
            false,
            blocks.min(3),
        ),
        (
            "opening_e4_prepared",
            q::Query::new(q::Expr::True),
            &e4_target,
            true,
            blocks.min(3),
        ),
        (
            "opening_e4_filtered_event_prepared",
            ev_q,
            &e4_target,
            true,
            blocks.min(3),
        ),
        (
            "opening_sparse_ordinary",
            q::Query::new(q::Expr::True),
            &sparse_target,
            false,
            blocks.min(3),
        ),
    ];
    let mut open_reports = Vec::new();
    for (label, qy, target, prepared, reps) in open_workloads {
        let (exp_games, exp_hash) = opening_digest(&compact_db, &qy, target, &req, prepared, &c);
        for (aname, db) in &arms[1..] {
            let (g, h) = opening_digest(db, &qy, target, &req, prepared, &c);
            assert_eq!(
                (g, h),
                (exp_games, exp_hash.clone()),
                "{label} parity on {aname}"
            );
        }
        let mut samples: BTreeMap<&str, Vec<u64>> =
            arms.iter().map(|(n, _)| (*n, Vec::new())).collect();
        for r in 0..reps {
            for j in 0..arms.len() {
                let idx = (j + r) % arms.len();
                let (aname, db) = arms[idx];
                let t = Instant::now();
                let (g, h) = opening_digest(db, &qy, target, &req, prepared, &c);
                let ns = t.elapsed().as_nanos() as u64;
                assert_eq!((g, h), (exp_games, exp_hash.clone()));
                samples.get_mut(aname).unwrap().push(ns);
            }
        }
        let mut arm_map = serde_json::Map::new();
        for (aname, s) in samples {
            arm_map.insert(aname.into(), stats_ms(&s));
        }
        open_reports.push(json!({
            "workload": label,
            "games": exp_games,
            "canonical_sha256": exp_hash,
            "arms": arm_map
        }));
    }

    // 5. Witness workloads (rotated paired; skip multi-minute compact sweeps on 16/32 batches at 1M)
    let sweep_qs: Vec<q::Query> = sweep_boards
        .iter()
        .map(|b| exact_q(b, all, 1, u16::MAX).with_projection(q::Projection::AllWitnesses))
        .collect();
    let sing_qs: Vec<q::Query> = singleton_boards
        .iter()
        .map(|b| exact_q(b, all, 1, u16::MAX).with_projection(q::Projection::AllWitnesses))
        .collect();
    let wit_workloads: Vec<(&str, Vec<q::Query>, bool, usize)> = vec![
        (
            "witness_dense_e4_all",
            vec![exact_q(&e4_board, all, 1, u16::MAX).with_projection(q::Projection::AllWitnesses)],
            true,
            blocks.min(3),
        ),
        (
            "witness_dense_e4_finite_main",
            vec![exact_q(&e4_board, main_scope, 1, 2).with_projection(q::Projection::AllWitnesses)],
            true,
            blocks.min(3),
        ),
        (
            "witness_game_sweep_32",
            sweep_qs,
            count <= 100_000,
            blocks.min(3),
        ),
        (
            "witness_deep_singleton_batch16",
            sing_qs,
            count <= 100_000,
            blocks.min(3),
        ),
        (
            "witness_absent",
            vec![exact_q(&absent_board, all, 1, u16::MAX)
                .with_projection(q::Projection::AllWitnesses)],
            true,
            blocks.min(3),
        ),
    ];

    let mut wit_reports = Vec::new();
    for (label, qs, include_compact, reps) in wit_workloads {
        let active: Vec<(&str, &NativeDatabase)> = if include_compact {
            arms.to_vec()
        } else {
            arms[1..].to_vec()
        };
        let (exp_g, exp_w, exp_hash) = witness_batch_digest(active[0].1, &qs, &c);
        for (aname, db) in &active[1..] {
            let (g, w, h) = witness_batch_digest(db, &qs, &c);
            assert_eq!(
                (g, w, h),
                (exp_g, exp_w, exp_hash.clone()),
                "{label} witness parity on {aname}"
            );
        }
        let mut samples: BTreeMap<&str, Vec<u64>> =
            active.iter().map(|(n, _)| (*n, Vec::new())).collect();
        for r in 0..reps {
            for j in 0..active.len() {
                let idx = (j + r) % active.len();
                let (aname, db) = active[idx];
                let t = Instant::now();
                let (g, w, h) = witness_batch_digest(db, &qs, &c);
                let ns = t.elapsed().as_nanos() as u64;
                assert_eq!((g, w, h), (exp_g, exp_w, exp_hash.clone()));
                samples.get_mut(aname).unwrap().push(ns);
            }
        }
        let mut arm_map = serde_json::Map::new();
        for (aname, s) in samples {
            arm_map.insert(aname.into(), stats_ms(&s));
        }
        wit_reports.push(json!({
            "workload": label,
            "matched_games": exp_g,
            "witnesses": exp_w,
            "canonical_sha256": exp_hash,
            "arms": arm_map
        }));
    }

    println!(
        "{}",
        json!({
            "records": count,
            "format_revision": FORMAT_REVISION,
            "index_version": INDEX_VERSION,
            "scratch_peak_bytes": scratch_peak,
            "process_hwm_kib": proc_hwm_kib(),
            "profiles": [
                {
                    "profile": "compact",
                    "compacted_bytes": compact_bytes,
                    "ratio_vs_compact": 1.0,
                    "ready_verified_ns": compact_ready_ns,
                    "extended_occurrence_positions": 0
                },
                {
                    "profile": "balanced",
                    "compacted_bytes": balanced_bytes,
                    "ratio_vs_compact": round3(balanced_bytes as f64 / compact_bytes as f64),
                    "ready_verified_ns": balanced_ready_ns,
                    "extended_occurrence_positions": 0
                },
                {
                    "profile": "extended",
                    "compacted_bytes": extended_bytes,
                    "ratio_vs_compact": round3(extended_bytes as f64 / compact_bytes as f64),
                    "ratio_vs_balanced": round3(extended_bytes as f64 / balanced_bytes as f64),
                    "ready_verified_ns": extended_ready_ns,
                    "extended_occurrence_positions": extended_occ
                }
            ],
            "ordinary_page_workloads": page_reports,
            "opening_workloads": open_reports,
            "witness_workloads": wit_reports,
            "scope": "Targeted paired production-API matrix comparing Compact, Balanced (default), and Extended (.pbyte PBYTE030) with complete canonical SHA-256 parity."
        })
    );
}
