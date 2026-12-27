//! Final bounded same-corpus/same-runner profile-selection matrix for PlyByte 0.3.0.
//! Compares Compact, Adaptive V7 (+ A/A2 control), Extended density64, Extended density32,
//! Extended packed recurring >=2, and Legacy Full (control) with complete canonical SHA-256 parity.
#[path = "support/dense_evidence.rs"]
mod dense_evidence;

use chessdb::{
    material::{Count, MaterialCondition},
    query as q,
    read::{OpeningPreparationLimits, PreparedOpeningExplorer},
    text::TextMatch,
    MoveNumbering,
};
use chessdb_exec::query::ExplorerOutput;
use gigachess::{Board, Move};
use plybyte_core::{Cancel, GameId, Start};
use plybyte_native::{unified_api::IndexOptions, NativeDatabase, NativeOptions};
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

fn proc_rss_kib() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    let mut rss = None;
    let mut hwm = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("VmHWM:") {
            hwm = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        }
    }
    Some((rss?, hwm.unwrap_or(rss?)))
}

fn proc_cpu_ticks() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after = text.rsplit_once(')')?.1;
    let fields: Vec<&str> = after.split_whitespace().collect();
    // Fields 11 (utime) and 12 (stime) after state field (index 0).
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some(utime.saturating_add(stime))
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn percentile_ms(sorted_ns: &[u64], num: usize, den: usize) -> f64 {
    if sorted_ns.is_empty() {
        return 0.0;
    }
    if num * 2 == den {
        let n = sorted_ns.len();
        let ns = if n % 2 == 1 {
            sorted_ns[n / 2] as f64
        } else {
            (sorted_ns[n / 2 - 1] as f64 + sorted_ns[n / 2] as f64) / 2.0
        };
        return round3(ns / 1_000_000.0);
    }
    let idx = (sorted_ns.len() * num)
        .div_ceil(den)
        .saturating_sub(1)
        .min(sorted_ns.len() - 1);
    round3(sorted_ns[idx] as f64 / 1_000_000.0)
}

fn timing_stats(samples_ns: &[u64], cpu_ticks: Option<u64>) -> Value {
    let mut sorted = samples_ns.to_vec();
    sorted.sort_unstable();
    let min_ms = sorted
        .first()
        .map_or(0.0, |&x| round3(x as f64 / 1_000_000.0));
    let max_ms = sorted
        .last()
        .map_or(0.0, |&x| round3(x as f64 / 1_000_000.0));
    json!({
        "sample_count": samples_ns.len(),
        "median_ms": percentile_ms(&sorted, 1, 2),
        "p95_ms": percentile_ms(&sorted, 95, 100),
        "min_ms": min_ms,
        "max_ms": max_ms,
        "cpu_ticks_10ms": cpu_ticks,
        "samples_ns": samples_ns,
    })
}

fn exact_query(b: &Board, scope: q::VariationScope, lo: u16, hi: u16, persist: u16) -> q::Query {
    q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(b))),
            q::Window::new(lo, hi, persist, MoveNumbering::Relative, scope).unwrap(),
        )
        .unwrap(),
    )))
}

fn digest_page(page: &q::Page) -> (u64, usize, String) {
    let mut h = Sha256::new();
    let total = page.exact_total.unwrap_or(0);
    h.update(u8::from(page.exact_total.is_some()).to_le_bytes());
    h.update(total.to_le_bytes());
    h.update((page.ids.len() as u64).to_le_bytes());
    for id in &page.ids {
        h.update(id.0.to_le_bytes());
    }
    (total, page.ids.len(), format!("{:x}", h.finalize()))
}

fn hash_continuations(h: &mut Sha256, total: u64, conts: &BTreeMap<Option<u16>, q::ExplorerStats>) {
    h.update(total.to_le_bytes());
    h.update((conts.len() as u64).to_le_bytes());
    for (mv, m) in conts {
        h.update(mv.map_or(u32::MAX, u32::from).to_le_bytes());
        h.update(m.count.to_le_bytes());
        h.update(m.white_wins.to_le_bytes());
        h.update(m.black_wins.to_le_bytes());
        h.update(m.draws.to_le_bytes());
        h.update(m.both_lost.to_le_bytes());
        h.update(m.unfinished.to_le_bytes());
        h.update(m.unscored.to_le_bytes());
        h.update(m.rating_sum[0].to_le_bytes());
        h.update(m.rating_sum[1].to_le_bytes());
        h.update(m.rating_count[0].to_le_bytes());
        h.update(m.rating_count[1].to_le_bytes());
    }
}

fn digest_opening_stats(stats: &q::OpeningStatistics) -> String {
    let mut h = Sha256::new();
    hash_continuations(&mut h, stats.total, &stats.continuations);
    format!("{:x}", h.finalize())
}

fn digest_explorer(ep: &chessdb_exec::query::ExplorerPage) -> (u64, String) {
    let mut h = Sha256::new();
    hash_continuations(&mut h, ep.total, &ep.continuations);
    let (_, _, pd) = digest_page(&ep.page);
    h.update(pd.as_bytes());
    (ep.total, format!("{:x}", h.finalize()))
}

fn stream_witness_digest(
    db: &NativeDatabase,
    query: &q::Query,
    mode: u8,
    dense: Option<&dense_evidence::Dense>,
    c: &Cancel,
) -> (u64, u64, String) {
    db.read(c, |s| {
        let mut hash = Sha256::new();
        let mut games = 0u64;
        let mut witnesses = 0u64;
        let mut last = None;
        let mut consume = |id: GameId, ws: &[q::Witness]| {
            assert!(last.is_none_or(|old| old < id));
            last = Some(id);
            games += 1;
            witnesses += ws.len() as u64;
            hash.update(id.0.to_le_bytes());
            hash.update((ws.len() as u64).to_le_bytes());
            for w in ws {
                hash.update(w.clause.to_le_bytes());
                hash.update(w.game.0.to_le_bytes());
                hash.update((w.variation.len() as u64).to_le_bytes());
                for part in &w.variation {
                    hash.update(part.to_le_bytes());
                }
                hash.update(w.ply.to_le_bytes());
                hash.update(w.start_ply.to_le_bytes());
                hash.update(w.next.map_or(65536u32, u32::from).to_le_bytes());
            }
            Ok(())
        };
        let try_screen =
            |m: u8, cb: &mut dyn FnMut(GameId, &[q::Witness]) -> plybyte_core::Result<()>| match s
                .shared_visit_exact_witnesses_screen(query, m, cb)
            {
                Ok(v) => Ok(v),
                Err(plybyte_core::Error::Unsupported(_)) => Ok(false),
                Err(e) => Err(e),
            };
        let admitted = if mode == 3 {
            if dense.expect("dense arm").visit(query, c, &mut consume)? {
                true
            } else {
                try_screen(4, &mut consume)?
            }
        } else {
            try_screen(mode, &mut consume)?
        };
        if !admitted {
            // Exact canonical fallback for non-length-1 (e.g. persistence) witness queries.
            let total = s.count()?;
            for raw in 1..=total {
                c.check()?;
                let id = GameId(raw);
                if let Some(ws) = s.shared_record_witnesses(id, query)? {
                    consume(id, &ws)?;
                }
            }
        }
        Ok((games, witnesses, format!("{:x}", hash.finalize())))
    })
    .unwrap()
}

fn batch_witness_digest(
    db: &NativeDatabase,
    queries: &[q::Query],
    mode: u8,
    dense: Option<&dense_evidence::Dense>,
    c: &Cancel,
) -> (u64, u64, String) {
    let mut hash = Sha256::new();
    let mut total_games = 0u64;
    let mut total_witnesses = 0u64;
    for q in queries {
        let (g, w, d) = stream_witness_digest(db, q, mode, dense, c);
        total_games += g;
        total_witnesses += w;
        hash.update(g.to_le_bytes());
        hash.update(w.to_le_bytes());
        hash.update(d.as_bytes());
    }
    (
        total_games,
        total_witnesses,
        format!("{:x}", hash.finalize()),
    )
}

struct ExtendedArm {
    name: &'static str,
    threshold: u64,
    span: u64,
    eligible: usize,
    truncated: bool,
    selected_hits: u64,
    total_build_ns: u64,
    dense: dense_evidence::Dense,
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!(
        args.len() >= 3 && args.len() <= 5,
        "usage: final_profile_matrix <source.pbyte> <workdir> [--skip-full] [--blocks N]"
    );
    let src_path = Path::new(&args[1]);
    let dir = Path::new(&args[2]);
    let skip_full = args.iter().skip(3).any(|a| a == "--skip-full");
    let default_blocks: usize = args
        .windows(2)
        .find(|w| w[0] == "--blocks")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(30);
    std::fs::create_dir_all(dir).unwrap();

    let opts = NativeOptions {
        map_bytes: 16usize << 30,
        max_read_age: Duration::from_secs(1800),
    };
    let c = Cancel::default();
    let src = NativeDatabase::open_read_only(src_path, opts).unwrap();
    let count = src.read(&c, |s| s.count()).unwrap();

    // 1. Build Compact
    let compact_path = dir.join("compact.pbyte");
    let t = Instant::now();
    let compact_bytes = src.compact_copy(&compact_path).unwrap();
    let compact_build_ns = t.elapsed().as_nanos() as u64;
    let compact = NativeDatabase::open_read_only(&compact_path, opts).unwrap();
    let compact_verify_t = Instant::now();
    compact
        .read(&c, |s| {
            assert_eq!(s.verify()?, usize::try_from(count).unwrap());
            Ok(())
        })
        .unwrap();
    let compact_ready_ns = compact_build_ns + compact_verify_t.elapsed().as_nanos() as u64;
    let mut scratch_peak_bytes = dir_bytes(dir);

    // 2. Build Adaptive V7 (routed cold + learned hot/row + packed metadata)
    let e4 = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    };
    let adaptive_work = dir.join("adaptive-work.pbyte");
    let adaptive_path = dir.join("adaptive.pbyte");
    let t = Instant::now();
    src.compact_copy(&adaptive_work).unwrap();
    let adaptive_rw = NativeDatabase::open(&adaptive_work, opts).unwrap();
    let sid = adaptive_rw
        .configure_research_hybrid_layout(
            adaptive_rw.snapshot_id().unwrap(),
            &[Start::Standard, e4.clone()],
            512,
            true,
            &c,
        )
        .unwrap();
    let sid = adaptive_rw.configure_research_metadata(sid, &c).unwrap();
    adaptive_rw
        .read(&c, |s| {
            assert_eq!(s.id(), sid);
            assert_eq!(s.verify()?, usize::try_from(count).unwrap());
            assert_eq!(s.verify_research_hybrid()?, usize::try_from(count).unwrap());
            assert_eq!(
                s.verify_research_metadata()?,
                usize::try_from(count).unwrap()
            );
            Ok(())
        })
        .unwrap();
    let adaptive_ready_ns = t.elapsed().as_nanos() as u64;
    let adaptive_bytes = adaptive_rw.compact_copy(&adaptive_path).unwrap();
    scratch_peak_bytes = scratch_peak_bytes.max(dir_bytes(dir));

    // Measure optional compact material summary incrementally on adaptive_rw before closing it.
    let t_sum = Instant::now();
    let sid_sum = adaptive_rw.configure_research_summary(sid, &c).unwrap();
    adaptive_rw
        .read(&c, |s| {
            assert_eq!(s.id(), sid_sum);
            assert_eq!(
                s.verify_research_summary()?,
                usize::try_from(count).unwrap()
            );
            Ok(())
        })
        .unwrap();
    let summary_incremental_ns = t_sum.elapsed().as_nanos() as u64;
    let adaptive_sum_path = dir.join("adaptive-summary.pbyte");
    let adaptive_summary_bytes = adaptive_rw.compact_copy(&adaptive_sum_path).unwrap();
    adaptive_rw.close();
    let _ = std::fs::remove_file(&adaptive_work);
    let _ = std::fs::remove_file(adaptive_work.with_extension("pbyte-lock"));
    let adaptive = NativeDatabase::open_read_only(&adaptive_path, opts).unwrap();
    let adaptive_summary = NativeDatabase::open_read_only(&adaptive_sum_path, opts).unwrap();
    scratch_peak_bytes = scratch_peak_bytes.max(dir_bytes(dir));

    // 3. Build Legacy Full (control) unless skipped
    let (full_db, full_bytes, full_ready_ns) = if skip_full {
        (None, None, None)
    } else {
        let full_work = dir.join("full-work.pbyte");
        let full_path = dir.join("full.pbyte");
        let t = Instant::now();
        src.prepare_indexed_copy(
            src.snapshot_id().unwrap(),
            &full_work,
            IndexOptions::REFERENCE,
            opts,
            &c,
        )
        .unwrap();
        let ready_ns = t.elapsed().as_nanos() as u64;
        let full_rw = NativeDatabase::open_read_only(&full_work, opts).unwrap();
        let fb = full_rw.compact_copy(&full_path).unwrap();
        full_rw.close();
        let _ = std::fs::remove_file(&full_work);
        let _ = std::fs::remove_file(full_work.with_extension("pbyte-lock"));
        scratch_peak_bytes = scratch_peak_bytes.max(dir_bytes(dir));
        (
            Some(NativeDatabase::open_read_only(&full_path, opts).unwrap()),
            Some(fb),
            Some(ready_ns),
        )
    };

    // 4. Corpus position frequencies for recurring >= 2 (exact via 3-hash 2-bit CMS + pass-2 verification)
    let corpus = dense_evidence::corpus_counts_recurring_ge2(&src, &c).unwrap();
    let mut band_2_3 = 0u64;
    let mut band_4_7 = 0u64;
    let mut band_8_15 = 0u64;
    let mut band_16_31 = 0u64;
    let mut band_32_63 = 0u64;
    let mut band_64_plus = 0u64;
    for &v in corpus.counts.values() {
        match v {
            2..=3 => band_2_3 += 1,
            4..=7 => band_4_7 += 1,
            8..=15 => band_8_15 += 1,
            16..=31 => band_16_31 += 1,
            32..=63 => band_32_63 += 1,
            _ => band_64_plus += 1,
        }
    }

    // 5. Build Extended occurrence arms (density64, density32, recurring >= 2)
    let extended_specs: [(&str, u64, u64, usize); 3] = [
        ("extended-density64", 64, 16_384, usize::MAX),
        ("extended-density32", 32, 16_384, usize::MAX),
        ("extended-recurring-ge2", 2, 4_096, usize::MAX),
    ];
    let mut extended_arms: Vec<ExtendedArm> = Vec::new();
    for (name, threshold, span, cap) in extended_specs {
        let (selected, eligible, truncated, selected_hits) =
            dense_evidence::select_threshold(&corpus.counts, threshold, cap);
        let vdir = dir.join(name);
        std::fs::create_dir_all(&vdir).unwrap();
        let t = Instant::now();
        let dense =
            dense_evidence::Dense::build_selected_with_span(&src, &vdir, name, &selected, span, &c);
        let total_build_ns = t.elapsed().as_nanos() as u64;
        scratch_peak_bytes = scratch_peak_bytes.max(dir_bytes(dir));
        // Remove uncompacted working db file inside vdir to keep disk bounded while retaining compacted copy.
        let uncompacted = vdir.join(format!("{name}.pbyte"));
        let _ = std::fs::remove_file(&uncompacted);
        let _ = std::fs::remove_file(uncompacted.with_extension("pbyte-lock"));
        extended_arms.push(ExtendedArm {
            name,
            threshold,
            span,
            eligible,
            truncated,
            selected_hits,
            total_build_ns,
            dense,
        });
    }

    // 6. Select deterministic corpus-derived workload targets (with zero arm bias)
    let e4_board = e4.board().unwrap();
    let absent_board = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();
    let all = q::VariationScope::AllVariations;
    let main_scope = q::VariationScope::Mainline;

    let (
        sample_event,
        sample_year,
        midfreq_boards,
        rare_rec_boards,
        singleton_boards,
        sweep_qs,
        probes,
        branch_board,
    ) = src
        .read(&c, |s| {
            let mut sample_event = None;
            let mut sample_year = None;
            let mut seen_mid = BTreeSet::new();
            let mut seen_rare = BTreeSet::new();
            let mut seen_sing = BTreeSet::new();
            let mut midfreq = Vec::new();
            let mut rare_rec = Vec::new();
            let mut singletons = Vec::new();
            let mut branch_board = None;

            for i in 0..16_384u64 {
                if sample_event.is_some()
                    && midfreq.len() == 16
                    && rare_rec.len() == 16
                    && singletons.len() == 16
                    && (branch_board.is_some() || i > 4096)
                {
                    break;
                }
                let raw = 1 + (137 + i * 7919) % count;
                let id = GameId(raw);
                let g = match s.game(id) {
                    Ok(g) => g,
                    Err(plybyte_core::Error::NotFound) => continue,
                    Err(e) => return Err(e),
                };
                if sample_event.is_none() {
                    if let (Some(ev), Some(yr)) =
                        (g.header.event.name.as_deref(), g.header.date.year_opt())
                    {
                        if !ev.trim().is_empty() && ev.trim() != "?" && yr >= 1950 {
                            sample_event = Some(ev.trim().to_owned());
                            sample_year = Some(u32::from(yr));
                        }
                    }
                }
                if g.start != Start::Standard {
                    continue;
                }
                let mut b = g.start.board()?;
                let mut mainline_keys = BTreeSet::new();
                mainline_keys.insert(plybyte_index::disk::research_exact_key(
                    &q::ExactPosition::from_board(&b),
                ));
                for (idx, node) in g.line.moves.iter().enumerate() {
                    if branch_board.is_none() && !node.alternatives.is_empty() {
                        for alt in &node.alternatives {
                            let mut vb = b;
                            for vn in &alt.moves {
                                vb.play(Move::from_word(vn.word)).unwrap();
                                let vkey = plybyte_index::disk::research_exact_key(
                                    &q::ExactPosition::from_board(&vb),
                                );
                                if !mainline_keys.contains(&vkey) {
                                    branch_board = Some(vb);
                                    break;
                                }
                            }
                            if branch_board.is_some() {
                                break;
                            }
                        }
                    }
                    b.play(Move::from_word(node.word)).unwrap();
                    let ply = idx + 1;
                    let target = q::ExactPosition::from_board(&b);
                    let key = plybyte_index::disk::research_exact_key(&target);
                    mainline_keys.insert(key);
                    if ply <= 32 {
                        let freq = corpus.counts.get(&key).copied().unwrap_or(1);
                        if (4..=31).contains(&freq) && midfreq.len() < 16 && seen_mid.insert(key) {
                            midfreq.push(b);
                        } else if (2..=3).contains(&freq)
                            && rare_rec.len() < 16
                            && seen_rare.insert(key)
                        {
                            rare_rec.push(b);
                        } else if freq == 1
                            && ply >= 16
                            && singletons.len() < 16
                            && seen_sing.insert(key)
                        {
                            singletons.push(b);
                        }
                    }
                }
            }

            let mut sweep = Vec::new();
            let mut games_added = 0usize;
            for i in 0..512u64 {
                let raw = 1 + (911 + i * 3571) % count;
                let v = match s.mainline(GameId(raw)) {
                    Ok(v) => v,
                    Err(plybyte_core::Error::NotFound) => continue,
                    Err(e) => return Err(e),
                };
                if v.start() != &Start::Standard || v.len() < 24 {
                    continue;
                }
                let mut b = v.start().board()?;
                for (idx, w) in v.moves().take(24).enumerate() {
                    b.play(Move::from_word(w)).unwrap();
                    let ply = idx + 1;
                    if matches!(ply, 2 | 4 | 6 | 8 | 12 | 16 | 20 | 24) {
                        sweep.push(
                            exact_query(&b, all, 1, u16::MAX, 1)
                                .with_projection(q::Projection::AllWitnesses),
                        );
                    }
                }
                games_added += 1;
                if games_added == 4 {
                    break;
                }
            }

            let mut seen_p = BTreeSet::new();
            let mut probes = Vec::new();
            for (depth, offset) in [
                (2usize, 101u64),
                (4, 211),
                (8, 307),
                (16, 401),
                (24, 503),
                (32, 601),
            ] {
                let mut added = 0usize;
                for i in 0..2048u64 {
                    let raw = 1 + (offset + i * 7919) % count;
                    let v = match s.mainline(GameId(raw)) {
                        Ok(v) => v,
                        Err(plybyte_core::Error::NotFound) => continue,
                        Err(e) => return Err(e),
                    };
                    if v.start() != &Start::Standard || v.len() < depth {
                        continue;
                    }
                    let mut b = v.start().board()?;
                    for w in v.moves().take(depth) {
                        b.play(Move::from_word(w)).unwrap();
                    }
                    let target = q::ExactPosition::from_board(&b);
                    let key = plybyte_index::disk::research_exact_key(&target);
                    if !seen_p.insert(key) {
                        continue;
                    }
                    probes.push((depth, target));
                    added += 1;
                    if added == 12 {
                        break;
                    }
                }
            }

            Ok((
                sample_event.unwrap_or_else(|| "Rated Blitz game".into()),
                sample_year.unwrap_or(2020),
                midfreq,
                rare_rec,
                singletons,
                sweep,
                probes,
                branch_board,
            ))
        })
        .unwrap();

    // 7. Coverage screen across all extended arms
    let mut profile_storage = vec![
        json!({
            "profile": "compact",
            "compacted_bytes": compact_bytes,
            "incremental_bytes_vs_compact": 0,
            "ratio_vs_compact": 1.0,
            "ready_verified_ns": compact_ready_ns,
        }),
        json!({
            "profile": "adaptive_v7",
            "compacted_bytes": adaptive_bytes,
            "incremental_bytes_vs_compact": adaptive_bytes.saturating_sub(compact_bytes),
            "ratio_vs_compact": round3(adaptive_bytes as f64 / compact_bytes as f64),
            "ready_verified_ns": adaptive_ready_ns,
        }),
        json!({
            "profile": "adaptive_v7_plus_material_summary",
            "compacted_bytes": adaptive_summary_bytes,
            "incremental_bytes_vs_adaptive": adaptive_summary_bytes.saturating_sub(adaptive_bytes),
            "ratio_vs_compact": round3(adaptive_summary_bytes as f64 / compact_bytes as f64),
            "incremental_build_verified_ns": summary_incremental_ns,
        }),
    ];
    for arm in &extended_arms {
        let mut by_depth = BTreeMap::<usize, (u64, u64)>::new();
        let mut covered_total = 0u64;
        for (depth, target) in &probes {
            let e = by_depth.entry(*depth).or_insert((0, 0));
            e.1 += 1;
            if arm.dense.covers_key(target) {
                e.0 += 1;
                covered_total += 1;
            }
        }
        let est_bytes = adaptive_bytes + arm.dense.bytes;
        profile_storage.push(json!({
            "profile": arm.name,
            "threshold": arm.threshold,
            "span": arm.span,
            "selected_positions": arm.eligible,
            "truncated": arm.truncated,
            "selected_corpus_hits": arm.selected_hits,
            "isolated_occurrence_bytes": arm.dense.bytes,
            "occurrence_payload_bytes": arm.dense.payload_bytes,
            "occurrence_rows": arm.dense.rows,
            "occurrence_hits": arm.dense.hits,
            "isolated_build_ns": arm.dense.build_ns,
            "isolated_total_build_verified_ns": arm.total_build_ns,
            "combined_estimate_bytes": est_bytes,
            "incremental_bytes_vs_adaptive": arm.dense.bytes,
            "ratio_vs_compact": round3(est_bytes as f64 / compact_bytes as f64),
            "ratio_vs_adaptive": round3(est_bytes as f64 / adaptive_bytes as f64),
            "coverage_72": {
                "covered": covered_total,
                "total": probes.len(),
                "by_depth": by_depth.into_iter().map(|(d, (cov, tot))| json!({"depth": d, "covered": cov, "total": tot})).collect::<Vec<_>>(),
            },
        }));
    }
    if let (Some(fb), Some(fr)) = (full_bytes, full_ready_ns) {
        profile_storage.push(json!({
            "profile": "legacy_full_control",
            "compacted_bytes": fb,
            "incremental_bytes_vs_compact": fb.saturating_sub(compact_bytes),
            "ratio_vs_compact": round3(fb as f64 / compact_bytes as f64),
            "ready_verified_ns": fr,
        }));
    }

    // 8. Section A: Ordinary search/page workloads (Compact vs Adaptive V7 vs Adaptive V7 A2 vs Legacy Full)
    let page_req = q::PageRequest::new(25).unwrap().with_total();
    let event_expr = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: TextMatch::Exact,
        value: sample_event.clone(),
    }));
    let broad_year_expr = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
        field: q::NumberField::Year,
        min: Some(sample_year.saturating_sub(1)),
        max: Some(sample_year.saturating_add(1)),
    }));
    let frag = chessdb::parse::parse_fragment("Pe4,pd5").unwrap();
    let frag_query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(frag))),
            q::Window::new(1, 20, 1, MoveNumbering::Relative, main_scope).unwrap(),
        )
        .unwrap(),
    )));
    let mut three_q = MaterialCondition::default();
    three_q.white.queens = Some(Count::exactly(3));
    let mat_query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Material(three_q)),
            q::Window::new(1, u16::MAX, 1, MoveNumbering::Relative, all).unwrap(),
        )
        .unwrap(),
    )));
    let sparse_board = rare_rec_boards
        .first()
        .or_else(|| midfreq_boards.first())
        .copied()
        .unwrap_or(e4_board);
    let singleton_board = singleton_boards.first().copied().unwrap_or(e4_board);

    let mut page_cases: Vec<(&str, q::Query)> = vec![
        ("meta_selective_event", q::Query::new(event_expr.clone())),
        ("meta_broad_year", q::Query::new(broad_year_expr.clone())),
        (
            "exact_dense_e4",
            exact_query(&e4_board, main_scope, 1, u16::MAX, 1),
        ),
        (
            "exact_sparse_recurring",
            exact_query(&sparse_board, all, 1, u16::MAX, 1),
        ),
        (
            "exact_deep_singleton",
            exact_query(&singleton_board, all, 1, u16::MAX, 1),
        ),
        (
            "exact_negative_absent",
            exact_query(&absent_board, all, 1, u16::MAX, 1),
        ),
        (
            "exact_finite_window",
            exact_query(&e4_board, main_scope, 1, 6, 1),
        ),
        (
            "exact_persistence",
            exact_query(&e4_board, main_scope, 1, 20, 2),
        ),
        ("fragment_pawn_center", frag_query),
        ("material_three_queens", mat_query),
        (
            "combined_exact_and_year",
            q::Query::new(
                q::Expr::atom(q::RecordAtom::Exists(
                    q::PositionSearch::new(
                        q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(
                            &sparse_board,
                        ))),
                        q::Window::new(1, u16::MAX, 1, MoveNumbering::Relative, all).unwrap(),
                    )
                    .unwrap(),
                ))
                .and(broad_year_expr.clone()),
            ),
        ),
    ];
    if let Some(bb) = branch_board {
        page_cases.push((
            "exact_variation_branch_all",
            exact_query(&bb, all, 1, u16::MAX, 1),
        ));
        page_cases.push((
            "exact_variation_branch_main",
            exact_query(&bb, main_scope, 1, u16::MAX, 1),
        ));
    }

    let mut page_arms: Vec<(&str, &NativeDatabase, u8)> = vec![
        ("compact", &compact, 0),
        ("adaptive_v7", &adaptive, 1),
        ("adaptive_v7_a2", &adaptive, 1),
        ("adaptive_v7_summary", &adaptive_summary, 1),
    ];
    if let Some(ref fdb) = full_db {
        page_arms.push(("legacy_full", fdb, 2));
    }

    let run_page = |db: &NativeDatabase, mode: u8, query: &q::Query| -> (u64, usize, String) {
        db.read(&c, |s| {
            let p = match mode {
                0 => s.shared_query_page(query, &page_req)?,
                1 => s.shared_query_page_hybrid_screen(query, &page_req)?.page,
                _ => s.shared_query_page(query, &page_req)?,
            };
            Ok(digest_page(&p))
        })
        .unwrap()
    };

    let mut page_reports = Vec::new();
    for (label, query) in &page_cases {
        let mut expected: Option<(u64, usize, String)> = None;
        let mut warmup_max_ns = 0u64;
        for (arm_name, db, mode) in &page_arms {
            let t = Instant::now();
            let res = run_page(db, *mode, query);
            warmup_max_ns = warmup_max_ns.max(t.elapsed().as_nanos() as u64);
            if let Some(ref exp) = expected {
                assert_eq!(&res, exp, "page parity mismatch on {label} arm {arm_name}");
            } else {
                expected = Some(res);
            }
        }
        let blocks = if warmup_max_ns > 1_000_000_000 {
            3
        } else if warmup_max_ns > 250_000_000 {
            5
        } else {
            default_blocks
        };
        let mut samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); page_arms.len()];
        let mut cpus: Vec<u64> = vec![0; page_arms.len()];
        for b in 0..blocks {
            for k in 0..page_arms.len() {
                let idx = (b + k) % page_arms.len();
                let (_, db, mode) = page_arms[idx];
                let c0 = proc_cpu_ticks();
                let t = Instant::now();
                let res = run_page(db, mode, query);
                let ns = t.elapsed().as_nanos() as u64;
                let c1 = proc_cpu_ticks();
                assert_eq!(&res, expected.as_ref().unwrap());
                samples[idx].push(ns);
                if let (Some(a), Some(b)) = (c0, c1) {
                    cpus[idx] = cpus[idx].saturating_add(b.saturating_sub(a));
                }
            }
        }
        let exp = expected.unwrap();
        let mut arm_map = serde_json::Map::new();
        for (idx, (arm_name, _, _)) in page_arms.iter().enumerate() {
            arm_map.insert(
                (*arm_name).into(),
                timing_stats(&samples[idx], Some(cpus[idx])),
            );
        }
        page_reports.push(json!({
            "workload": label,
            "exact_total": exp.0,
            "page_len": exp.1,
            "canonical_sha256": exp.2,
            "arms": arm_map,
        }));
    }

    // 9. Section B: Opening explorer workloads (ordinary vs prepared)
    let e4_target = q::ExactPosition::from_board(&e4_board);
    let sparse_target = q::ExactPosition::from_board(&sparse_board);
    let open_req = q::PageRequest::new(25).unwrap().with_total();
    let true_strongest = q::Query::new(q::Expr::True).with_sort(q::Sort::StrongestDescending);
    let event_strongest = q::Query::new(event_expr).with_sort(q::Sort::StrongestDescending);
    let prep_limits = OpeningPreparationLimits::default();

    let mut opening_arms: Vec<(&str, &NativeDatabase, u8)> = vec![
        ("compact", &compact, 0),
        ("adaptive_v7", &adaptive, 1),
        ("adaptive_v7_a2", &adaptive, 1),
    ];
    if let Some(ref fdb) = full_db {
        opening_arms.push(("legacy_full", fdb, 2));
    }

    let opening_cases: [(&str, &q::Query, &q::ExactPosition, bool); 4] = [
        (
            "opening_e4_ordinary_combined",
            &true_strongest,
            &e4_target,
            false,
        ),
        ("opening_e4_prepared", &true_strongest, &e4_target, true),
        (
            "opening_e4_filtered_event_prepared",
            &event_strongest,
            &e4_target,
            true,
        ),
        (
            "opening_sparse_ordinary_combined",
            &true_strongest,
            &sparse_target,
            false,
        ),
    ];

    let run_opening = |db: &NativeDatabase,
                       mode: u8,
                       query: &q::Query,
                       target: &q::ExactPosition,
                       prepared: bool|
     -> (u64, String) {
        db.read(&c, |s| {
            if !prepared {
                let ep = match mode {
                    1 => {
                        s.shared_opening_hybrid_screen(
                            query,
                            target,
                            &open_req,
                            ExplorerOutput::Combined,
                        )?
                        .0
                    }
                    _ => s.shared_opening_page(query, target, &open_req)?,
                };
                Ok(digest_explorer(&ep))
            } else {
                let handle = match mode {
                    1 => s.prepare_opening_hybrid_metadata_screen(query, target, prep_limits)?,
                    _ => s.prepare_opening(query, target, prep_limits)?,
                };
                let stats = s.prepared_opening_statistics(&handle)?;
                let rows = s.prepared_opening_rows(&handle, query, target, &open_req)?;
                let mut h = Sha256::new();
                h.update(digest_opening_stats(&stats).as_bytes());
                h.update(digest_page(&rows.page).2.as_bytes());
                Ok((stats.total, format!("{:x}", h.finalize())))
            }
        })
        .unwrap()
    };

    let mut opening_reports = Vec::new();
    for (label, query, target, prepared) in opening_cases {
        let mut expected: Option<(u64, String)> = None;
        let mut warmup_max_ns = 0u64;
        for (arm_name, db, mode) in &opening_arms {
            let t = Instant::now();
            let res = run_opening(db, *mode, query, target, prepared);
            warmup_max_ns = warmup_max_ns.max(t.elapsed().as_nanos() as u64);
            if let Some(ref exp) = expected {
                assert_eq!(
                    &res, exp,
                    "opening parity mismatch on {label} arm {arm_name}"
                );
            } else {
                expected = Some(res);
            }
        }
        let blocks = if warmup_max_ns > 1_000_000_000 {
            3
        } else if warmup_max_ns > 250_000_000 {
            5
        } else {
            default_blocks
        };
        let mut samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); opening_arms.len()];
        let mut cpus: Vec<u64> = vec![0; opening_arms.len()];
        for b in 0..blocks {
            for k in 0..opening_arms.len() {
                let idx = (b + k) % opening_arms.len();
                let (_, db, mode) = opening_arms[idx];
                let c0 = proc_cpu_ticks();
                let t = Instant::now();
                let res = run_opening(db, mode, query, target, prepared);
                let ns = t.elapsed().as_nanos() as u64;
                let c1 = proc_cpu_ticks();
                assert_eq!(&res, expected.as_ref().unwrap());
                samples[idx].push(ns);
                if let (Some(a), Some(b)) = (c0, c1) {
                    cpus[idx] = cpus[idx].saturating_add(b.saturating_sub(a));
                }
            }
        }
        let exp = expected.unwrap();
        let mut arm_map = serde_json::Map::new();
        for (idx, (arm_name, _, _)) in opening_arms.iter().enumerate() {
            arm_map.insert(
                (*arm_name).into(),
                timing_stats(&samples[idx], Some(cpus[idx])),
            );
        }
        opening_reports.push(json!({
            "workload": label,
            "prepared": prepared,
            "games": exp.0,
            "canonical_sha256": exp.1,
            "arms": arm_map,
        }));
    }

    // 10. Section C: Full occurrence witness streaming across ALL arms
    let to_witness_qs = |boards: &[Board]| -> Vec<q::Query> {
        boards
            .iter()
            .map(|b| {
                exact_query(b, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses)
            })
            .collect()
    };
    let mut witness_cases: Vec<(&str, Vec<q::Query>)> = vec![
        (
            "witness_dense_e4_all",
            vec![exact_query(&e4_board, all, 1, u16::MAX, 1)
                .with_projection(q::Projection::AllWitnesses)],
        ),
        (
            "witness_dense_e4_finite_main",
            vec![exact_query(&e4_board, main_scope, 1, 4, 1)
                .with_projection(q::Projection::AllWitnesses)],
        ),
        (
            "witness_midfreq_4_31_batch16",
            to_witness_qs(&midfreq_boards),
        ),
        (
            "witness_rare_recurring_2_3_batch16",
            to_witness_qs(&rare_rec_boards),
        ),
        (
            "witness_deep_singleton_batch16",
            to_witness_qs(&singleton_boards),
        ),
        ("witness_game_sweep_32", sweep_qs),
        (
            "witness_negative_absent",
            vec![exact_query(&absent_board, all, 1, u16::MAX, 1)
                .with_projection(q::Projection::AllWitnesses)],
        ),
        (
            "witness_persistence_e4",
            vec![exact_query(&e4_board, main_scope, 1, 6, 2)
                .with_projection(q::Projection::AllWitnesses)],
        ),
    ];
    if let Some(bb) = branch_board {
        witness_cases.push((
            "witness_variation_branch",
            vec![exact_query(&bb, all, 1, u16::MAX, 1).with_projection(q::Projection::AllWitnesses)],
        ));
    }

    let mut witness_arms: Vec<(&str, &NativeDatabase, u8, Option<&dense_evidence::Dense>)> = vec![
        ("compact", &compact, 0, None),
        ("adaptive_v7_prepared", &adaptive, 4, None),
        ("adaptive_v7_prepared_a2", &adaptive, 4, None),
    ];
    for arm in &extended_arms {
        witness_arms.push((arm.name, &adaptive, 3, Some(&arm.dense)));
    }
    if let Some(ref fdb) = full_db {
        witness_arms.push(("legacy_full", fdb, 2, None));
    }

    let mut witness_reports = Vec::new();
    for (label, qs) in &witness_cases {
        if qs.is_empty() {
            continue;
        }
        let mut expected: Option<(u64, u64, String)> = None;
        let mut warmup_max_ns = 0u64;
        for (arm_name, db, mode, dense) in &witness_arms {
            let t = Instant::now();
            let res = batch_witness_digest(db, qs, *mode, *dense, &c);
            warmup_max_ns = warmup_max_ns.max(t.elapsed().as_nanos() as u64);
            if let Some(ref exp) = expected {
                assert_eq!(
                    &res, exp,
                    "witness parity mismatch on {label} arm {arm_name}"
                );
            } else {
                expected = Some(res);
            }
        }
        let blocks = if warmup_max_ns > 1_000_000_000 {
            3
        } else if warmup_max_ns > 250_000_000 {
            5
        } else {
            default_blocks
        };
        let mut samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); witness_arms.len()];
        let mut cpus: Vec<u64> = vec![0; witness_arms.len()];
        for b in 0..blocks {
            for k in 0..witness_arms.len() {
                let idx = (b + k) % witness_arms.len();
                let (_, db, mode, dense) = witness_arms[idx];
                let c0 = proc_cpu_ticks();
                let t = Instant::now();
                let res = batch_witness_digest(db, qs, mode, dense, &c);
                let ns = t.elapsed().as_nanos() as u64;
                let c1 = proc_cpu_ticks();
                assert_eq!(&res, expected.as_ref().unwrap());
                samples[idx].push(ns);
                if let (Some(a), Some(b)) = (c0, c1) {
                    cpus[idx] = cpus[idx].saturating_add(b.saturating_sub(a));
                }
            }
        }
        let exp = expected.unwrap();
        let mut arm_map = serde_json::Map::new();
        for (idx, (arm_name, _, _, dense)) in witness_arms.iter().enumerate() {
            let mut obj = timing_stats(&samples[idx], Some(cpus[idx]));
            if let Some(d) = dense {
                let cov = qs.iter().filter(|q| d.covers(q)).count();
                obj.as_object_mut()
                    .unwrap()
                    .insert("covered_queries".into(), json!(cov));
            }
            arm_map.insert((*arm_name).into(), obj);
        }
        witness_reports.push(json!({
            "workload": label,
            "queries": qs.len(),
            "matched_games": exp.0,
            "witnesses": exp.1,
            "canonical_sha256": exp.2,
            "arms": arm_map,
        }));
    }

    let rss = proc_rss_kib();
    println!(
        "{}",
        json!({
            "records": count,
            "skip_full": skip_full,
            "default_blocks": default_blocks,
            "scratch_peak_bytes": scratch_peak_bytes,
            "process_rss_kib": rss.map(|x| x.0),
            "process_hwm_kib": rss.map(|x| x.1),
            "corpus_total_hits": corpus.total_hits,
            "corpus_recurring_ge2_positions": corpus.counts.len(),
            "corpus_recurring_scan_ns": corpus.scan_ns,
            "recurring_frequency_bands": {
                "2_to_3": band_2_3,
                "4_to_7": band_4_7,
                "8_to_15": band_8_15,
                "16_to_31": band_16_31,
                "32_to_63": band_32_63,
                "ge_64": band_64_plus,
            },
            "sample_event": sample_event,
            "sample_year": sample_year,
            "profiles": profile_storage,
            "ordinary_page_workloads": page_reports,
            "opening_workloads": opening_reports,
            "witness_workloads": witness_reports,
            "scope": "Final same-corpus/same-runner profile-selection matrix comparing Compact, Adaptive V7 (+A/A2 control +optional material summary), Extended density64/density32/recurring>=2 (isolated compact-span occurrence tables), and Legacy Full control with complete canonical SHA-256 identity parity."
        })
    );
}
