//! Full Next: actual branch-only witnesses and matched profile timings.
#[path = "support/dense_evidence.rs"]
mod dense_evidence;
use chessdb::{query as q, MoveNumbering};
use gigachess::{Board, Move};
use plybyte_core::{Cancel, GameId, Start};
use plybyte_native::{unified_api::IndexOptions, NativeDatabase, NativeOptions};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};

fn query(b: &Board, scope: q::VariationScope, lo: u16, hi: u16, persist: u16) -> q::Query {
    q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(b))),
            q::Window::new(lo, hi, persist, MoveNumbering::Relative, scope).unwrap(),
        )
        .unwrap(),
    )))
}

fn stream_digest(
    db: &NativeDatabase,
    query: &q::Query,
    mode: u8,
    dense: Option<&dense_evidence::Dense>,
    c: &Cancel,
) -> (u64, u64, String) {
    use sha2::{Digest, Sha256};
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
        let admitted = if mode == 3 {
            if dense.expect("dense arm").visit(query, c, &mut consume)? {
                true
            } else {
                s.shared_visit_exact_witnesses_screen(query, 4, &mut consume)?
            }
        } else {
            s.shared_visit_exact_witnesses_screen(query, mode, &mut consume)?
        };
        assert!(admitted, "stream not admitted");
        Ok((games, witnesses, format!("{:x}", hash.finalize())))
    })
    .unwrap()
}

fn batch_stream_digest(
    db: &NativeDatabase,
    queries: &[q::Query],
    mode: u8,
    dense: Option<&dense_evidence::Dense>,
    c: &Cancel,
) -> (u64, u64, String) {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut total_games = 0u64;
    let mut total_witnesses = 0u64;
    for q in queries {
        let (g, w, d) = stream_digest(db, q, mode, dense, c);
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

fn median_ms(mut samples_ns: Vec<u64>) -> f64 {
    samples_ns.sort_unstable();
    let n = samples_ns.len();
    let ns = if n == 0 {
        0.0
    } else if n % 2 == 1 {
        samples_ns[n / 2] as f64
    } else {
        (samples_ns[n / 2 - 1] as f64 + samples_ns[n / 2] as f64) / 2.0
    };
    (ns / 1_000_000.0 * 1000.0).round() / 1000.0
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    assert!(
        a.len() == 3
            || a.len() == 4
                && matches!(
                    a[3].as_str(),
                    "--witness-only"
                        | "--corpus-witness"
                        | "--dense-witness"
                        | "--prepared-witness"
                        | "--conditional-dense"
                        | "--full-vs-adaptive-plus"
                        | "--adaptive-plus-scale"
                )
    );
    let dir = Path::new(&a[2]);
    std::fs::create_dir_all(dir).unwrap();
    let opts = NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    };
    let c = Cancel::default();
    let src = NativeDatabase::open_read_only(Path::new(&a[1]), opts).unwrap();
    let count = src.read(&c, |s| s.count()).unwrap();
    if a.get(3).is_some_and(|a| a == "--adaptive-plus-scale") {
        let compact_path = dir.join("compact.pbyte");
        let t = Instant::now();
        let compact_bytes = src.compact_copy(&compact_path).unwrap();
        let compact_copy_ns = t.elapsed().as_nanos() as u64;
        let adaptive_path = dir.join("adaptive.pbyte");
        let t = Instant::now();
        src.compact_copy(&adaptive_path).unwrap();
        let adaptive = NativeDatabase::open(&adaptive_path, opts).unwrap();
        let e4 = Start::Fen {
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
            chess960: false,
        };
        let sid = adaptive
            .configure_research_hybrid_layout(
                adaptive.snapshot_id().unwrap(),
                &[Start::Standard, e4],
                512,
                true,
                &c,
            )
            .unwrap();
        let sid = adaptive.configure_research_metadata(sid, &c).unwrap();
        adaptive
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
        let adaptive_bytes = adaptive
            .compact_copy(&dir.join("adaptive-compact.pbyte"))
            .unwrap();
        let all = q::VariationScope::AllVariations;
        let corpus = dense_evidence::corpus_counts_above(&src, 32, &c).unwrap();
        let count_ge_64 = corpus.counts.values().filter(|&&v| v >= 64).count();
        let count_ge_32 = corpus.counts.len();

        // Collect 72 held-out depth probes (12 per depth: 2, 4, 8, 16, 24, 32)
        // + 4-game full mainline sweep (plies 2,4,6,8,12,16,20,24)
        let (probes, sweep_queries) = src
            .read(&c, |s| {
                let mut seen = BTreeSet::new();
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
                    for i in 0..1024u64 {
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
                        if !seen.insert(key) {
                            continue;
                        }
                        probes.push((
                            depth,
                            target,
                            query(&b, all, 1, u16::MAX, 1)
                                .with_projection(q::Projection::AllWitnesses),
                        ));
                        added += 1;
                        if added == 12 {
                            break;
                        }
                    }
                    assert_eq!(added, 12, "scale probe diversity at depth {depth}");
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
                    for (ply_idx, w) in v.moves().take(24).enumerate() {
                        b.play(Move::from_word(w)).unwrap();
                        let ply = ply_idx + 1;
                        if matches!(ply, 2 | 4 | 6 | 8 | 12 | 16 | 20 | 24) {
                            sweep.push(
                                query(&b, all, 1, u16::MAX, 1)
                                    .with_projection(q::Projection::AllWitnesses),
                            );
                        }
                    }
                    games_added += 1;
                    if games_added == 4 {
                        break;
                    }
                }
                Ok((probes, sweep))
            })
            .unwrap();

        let e4_board = {
            let mut b = Board::startpos();
            for m in b.legal_moves() {
                if format!("{m}") == "e2e4" {
                    b.play(m).unwrap();
                    break;
                }
            }
            b
        };
        let workloads: Vec<(&str, Vec<q::Query>)> = vec![
            (
                "e4",
                vec![query(&e4_board, all, 1, u16::MAX, 1)
                    .with_projection(q::Projection::AllWitnesses)],
            ),
            (
                "probe-ply-4",
                vec![probes.iter().find(|p| p.0 == 4).unwrap().2.clone()],
            ),
            (
                "probe-ply-8",
                vec![probes.iter().find(|p| p.0 == 8).unwrap().2.clone()],
            ),
            (
                "probe-ply-16",
                vec![probes.iter().find(|p| p.0 == 16).unwrap().2.clone()],
            ),
            ("game-sweep-32", sweep_queries),
        ];
        let mut expected_workloads = Vec::new();
        for (wname, qs) in &workloads {
            let exp = batch_stream_digest(&adaptive, qs, 4, None, &c);
            expected_workloads.push((*wname, qs.clone(), exp));
        }

        let mut variant_reports = Vec::new();
        for (name, threshold, span, cap) in [
            ("density64-span16k", 64u64, 16_384u64, 65_536usize),
            ("density32-span16k", 32u64, 16_384u64, 131_072usize),
        ] {
            let (selected, eligible, truncated, selected_corpus_hits) =
                dense_evidence::select_threshold(&corpus.counts, threshold, cap);
            let variant_dir = dir.join(format!("scale-{name}"));
            std::fs::create_dir_all(&variant_dir).unwrap();
            let t = Instant::now();
            let dense = dense_evidence::Dense::build_selected_with_span(
                &src,
                &variant_dir,
                name,
                &selected,
                span,
                &c,
            );
            let total_build_ns = t.elapsed().as_nanos() as u64;
            let mut covered_by_depth = BTreeMap::<usize, (u64, u64)>::new();
            let mut covered_total = 0u64;
            for (depth, target, _) in &probes {
                let e = covered_by_depth.entry(*depth).or_insert((0, 0));
                e.1 += 1;
                if dense.covers_key(target) {
                    e.0 += 1;
                    covered_total += 1;
                }
            }
            let mut w_reports = Vec::new();
            for (wname, qs, exp) in &expected_workloads {
                let covered_qs = qs.iter().filter(|q| dense.covers(q)).count();
                let mut prep_ns = Vec::new();
                let mut cond_ns = Vec::new();
                for i in 0..6 {
                    for n in 0..2 {
                        let mode = if (i + n) % 2 == 0 { 4u8 } else { 3u8 };
                        let t = Instant::now();
                        let actual = batch_stream_digest(
                            &adaptive,
                            qs,
                            mode,
                            (mode == 3).then_some(&dense),
                            &c,
                        );
                        let ns = t.elapsed().as_nanos() as u64;
                        assert_eq!(actual, *exp, "{name} {wname} mode={mode}");
                        if i > 0 {
                            if mode == 4 {
                                prep_ns.push(ns);
                            } else {
                                cond_ns.push(ns);
                            }
                        }
                    }
                }
                w_reports.push(json!({
                    "workload": wname,
                    "queries": qs.len(),
                    "covered_queries": covered_qs,
                    "matched_games": exp.0,
                    "witnesses": exp.1,
                    "prepared_median_ms": median_ms(prep_ns),
                    "adaptive_plus_median_ms": median_ms(cond_ns),
                }));
            }
            variant_reports.push(json!({
                "name": name,
                "threshold": threshold,
                "span": span,
                "selected": selected.len(),
                "eligible": eligible,
                "truncated": truncated,
                "selected_corpus_hits": selected_corpus_hits,
                "isolated_bytes": dense.bytes,
                "payload_bytes": dense.payload_bytes,
                "rows": dense.rows,
                "hits": dense.hits,
                "build_ns": dense.build_ns,
                "total_build_ns": total_build_ns,
                "adaptive_plus_isolated_bytes": adaptive_bytes + dense.bytes,
                "ratio_vs_compact": ((adaptive_bytes + dense.bytes) as f64 / compact_bytes as f64 * 1000.0).round() / 1000.0,
                "ratio_vs_adaptive": ((adaptive_bytes + dense.bytes) as f64 / adaptive_bytes as f64 * 1000.0).round() / 1000.0,
                "coverage": {
                    "total": probes.len(),
                    "covered": covered_total,
                    "by_depth": covered_by_depth.into_iter().map(|(d, (cov, tot))| json!({"depth": d, "covered": cov, "total": tot})).collect::<Vec<_>>(),
                },
                "workloads": w_reports,
            }));
        }
        println!(
            "{}",
            json!({
                "records": count,
                "compact_bytes": compact_bytes,
                "adaptive_bytes": adaptive_bytes,
                "compact_copy_ns": compact_copy_ns,
                "adaptive_ready_verified_ns": adaptive_ready_ns,
                "corpus_total_hits": corpus.total_hits,
                "corpus_scan_ns": corpus.scan_ns,
                "positions_ge_32": count_ge_32,
                "positions_ge_64": count_ge_64,
                "variants": variant_reports,
                "scope": "standard 1M scale qualification of Adaptive+ compact-span conditional dense occurrence index vs prepared Adaptive V7; 5 timed paired iterations; complete SHA-256 canonical evidence parity; isolated experimental tables"
            })
        );
        return;
    }

    let (sample, b, ply, anchor, alt) = src
        .read(&c, |s| {
            for raw in 1..=count.min(8192) {
                let id = GameId(raw);
                let g = match s.game(id) {
                    Ok(g) => g,
                    Err(plybyte_core::Error::NotFound) => continue,
                    Err(e) => return Err(e),
                };
                if g.start != Start::Standard {
                    continue;
                }
                let mut board = g.start.board()?;
                let mut keys = vec![q::ExactPosition::from_board(&board)];
                for n in &g.line.moves {
                    board.play(Move::from_word(n.word)).unwrap();
                    keys.push(q::ExactPosition::from_board(&board));
                }
                board = g.start.board()?;
                for (i, n) in g.line.moves.iter().enumerate() {
                    for (j, branch) in n.alternatives.iter().enumerate() {
                        let mut v = board;
                        for (k, node) in branch.moves.iter().enumerate() {
                            v.play(Move::from_word(node.word)).unwrap();
                            if !keys.contains(&q::ExactPosition::from_board(&v)) {
                                return Ok((id, v, (i + k + 1) as u32, i as u32, j as u32));
                            }
                        }
                    }
                    board.play(Move::from_word(n.word)).unwrap();
                }
            }
            Err(plybyte_core::Error::Invalid(
                "no real branch-only position in rich sample".into(),
            ))
        })
        .unwrap();
    let label = u16::try_from(1 + ply.saturating_sub(1) / 2).unwrap();
    let all = q::VariationScope::AllVariations;
    let main = q::VariationScope::Mainline;
    let branch = query(&b, all, 1, u16::MAX, 1);
    let mainline = query(&b, main, 1, u16::MAX, 1);
    let witness = branch.clone().with_projection(q::Projection::AllWitnesses);
    let main_witness = mainline
        .clone()
        .with_projection(q::Projection::AllWitnesses);
    let expected = src
        .read(&c, |s| {
            assert!(s
                .shared_record_witnesses_replay_control(sample, &main_witness)?
                .is_none());
            let w = s
                .shared_record_witnesses_replay_control(sample, &witness)?
                .expect("branch witness");
            assert!(w
                .iter()
                .any(|x| x.ply == ply && x.variation.starts_with(&[anchor, alt])));
            Ok(w)
        })
        .unwrap();
    let compact_path = dir.join("compact.pbyte");
    let t = Instant::now();
    let compact_bytes = src.compact_copy(&compact_path).unwrap();
    let compact_copy_ns = t.elapsed().as_nanos() as u64;
    let adaptive_path = dir.join("adaptive.pbyte");
    let t = Instant::now();
    src.compact_copy(&adaptive_path).unwrap();
    let adaptive = NativeDatabase::open(&adaptive_path, opts).unwrap();
    let e4 = Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    };
    let sid = adaptive
        .configure_research_hybrid_layout(
            adaptive.snapshot_id().unwrap(),
            &[Start::Standard, e4],
            512,
            true,
            &c,
        )
        .unwrap();
    let sid = adaptive.configure_research_metadata(sid, &c).unwrap();
    adaptive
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
    let adaptive_bytes = adaptive
        .compact_copy(&dir.join("adaptive-compact.pbyte"))
        .unwrap();
    let full_path = dir.join("full.pbyte");
    let t = Instant::now();
    src.prepare_indexed_copy(
        src.snapshot_id().unwrap(),
        &full_path,
        IndexOptions::REFERENCE,
        opts,
        &c,
    )
    .unwrap();
    let full_ready_ns = t.elapsed().as_nanos() as u64;
    let full = NativeDatabase::open(&full_path, opts).unwrap();
    let full_bytes = full.compact_copy(&dir.join("full-compact.pbyte")).unwrap();
    for db in [&adaptive, &full] {
        db.read(&c, |s| {
            assert_eq!(
                s.shared_record_witnesses(sample, &witness)?.unwrap(),
                expected
            );
            assert!(s.shared_record_witnesses(sample, &main_witness)?.is_none());
            Ok(())
        })
        .unwrap();
    }

    if a.get(3).is_some_and(|a| a == "--full-vs-adaptive-plus") {
        let corpus = dense_evidence::corpus_counts(&src, &c).unwrap();
        let mut band_1 = 0u64;
        let mut band_2_3 = 0u64;
        let mut band_4_7 = 0u64;
        let mut band_8_15 = 0u64;
        let mut band_16_31 = 0u64;
        let mut band_32_63 = 0u64;
        let mut band_64_plus = 0u64;
        for &v in corpus.counts.values() {
            match v {
                1 => band_1 += 1,
                2..=3 => band_2_3 += 1,
                4..=7 => band_4_7 += 1,
                8..=15 => band_8_15 += 1,
                16..=31 => band_16_31 += 1,
                32..=63 => band_32_63 += 1,
                _ => band_64_plus += 1,
            }
        }

        // Collect real chess workloads from the corpus:
        // 1. midfreq (4..=31 occurrences): 16 distinct positions
        // 2. rare_recurring (2..=3 occurrences): 16 distinct positions
        // 3. deep_singletons (1 occurrence, ply 16..=32): 16 distinct positions
        // 4. game_sweep (4 full games x 8 plies [2,4,6,8,12,16,20,24] = 32 positions)
        let (midfreq_qs, rare_rec_qs, singleton_qs, sweep_qs, probes) = src
            .read(&c, |s| {
                let mut seen_mid = BTreeSet::new();
                let mut seen_rare = BTreeSet::new();
                let mut seen_sing = BTreeSet::new();
                let mut midfreq = Vec::new();
                let mut rare_rec = Vec::new();
                let mut singletons = Vec::new();
                for i in 0..8192u64 {
                    if midfreq.len() == 16 && rare_rec.len() == 16 && singletons.len() == 16 {
                        break;
                    }
                    let raw = 1 + (137 + i * 7919) % count;
                    let v = match s.mainline(GameId(raw)) {
                        Ok(v) => v,
                        Err(plybyte_core::Error::NotFound) => continue,
                        Err(e) => return Err(e),
                    };
                    if v.start() != &Start::Standard || v.len() < 24 {
                        continue;
                    }
                    let mut b = v.start().board()?;
                    for (idx, w) in v.moves().take(32).enumerate() {
                        b.play(Move::from_word(w)).unwrap();
                        let ply = idx + 1;
                        let target = q::ExactPosition::from_board(&b);
                        let key = plybyte_index::disk::research_exact_key(&target);
                        let freq = corpus.counts.get(&key).copied().unwrap_or(0);
                        if (4..=31).contains(&freq) && midfreq.len() < 16 && seen_mid.insert(key) {
                            midfreq.push(
                                query(&b, all, 1, u16::MAX, 1)
                                    .with_projection(q::Projection::AllWitnesses),
                            );
                        } else if (2..=3).contains(&freq)
                            && rare_rec.len() < 16
                            && seen_rare.insert(key)
                        {
                            rare_rec.push(
                                query(&b, all, 1, u16::MAX, 1)
                                    .with_projection(q::Projection::AllWitnesses),
                            );
                        } else if freq == 1
                            && ply >= 16
                            && singletons.len() < 16
                            && seen_sing.insert(key)
                        {
                            singletons.push(
                                query(&b, all, 1, u16::MAX, 1)
                                    .with_projection(q::Projection::AllWitnesses),
                            );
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
                                query(&b, all, 1, u16::MAX, 1)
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
                    for i in 0..512u64 {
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
                Ok((midfreq, rare_rec, singletons, sweep, probes))
            })
            .unwrap();

        let workloads: Vec<(&str, Vec<q::Query>)> = vec![
            (
                "root",
                vec![query(&Board::startpos(), all, 1, u16::MAX, 1)
                    .with_projection(q::Projection::AllWitnesses)],
            ),
            (
                "branch",
                vec![branch.clone().with_projection(q::Projection::AllWitnesses)],
            ),
            ("midfreq-4-31-batch16", midfreq_qs),
            ("rare-recurring-2-3-batch16", rare_rec_qs),
            ("game-sweep-32", sweep_qs),
            ("deep-singleton-batch16", singleton_qs),
        ];
        let mut expected_workloads = Vec::new();
        for (wname, qs) in &workloads {
            let exp = batch_stream_digest(&src, qs, 0, None, &c);
            expected_workloads.push((*wname, qs.clone(), exp));
        }

        let specs: Vec<(&str, u64, u64, usize)> = vec![
            ("adaptive-plus-density64", 64, 16_384, 32_768),
            ("adaptive-plus-density32", 32, 16_384, 65_536),
            ("adaptive-plus-density16", 16, 16_384, 131_072),
            ("adaptive-plus-density8", 8, 16_384, 262_144),
            ("full-recurring-packed-ge2", 2, 4_096, usize::MAX),
        ];
        let mut variant_reports = Vec::new();
        for (name, threshold, span, cap) in specs {
            let (selected, eligible, truncated, selected_corpus_hits) =
                dense_evidence::select_threshold(&corpus.counts, threshold, cap);
            let variant_dir = dir.join(format!("fva-{name}"));
            std::fs::create_dir_all(&variant_dir).unwrap();
            let t = Instant::now();
            let dense = dense_evidence::Dense::build_selected_with_span(
                &src,
                &variant_dir,
                name,
                &selected,
                span,
                &c,
            );
            let total_build_ns = t.elapsed().as_nanos() as u64;
            let mut covered_by_depth = BTreeMap::<usize, (u64, u64)>::new();
            let mut covered_total = 0u64;
            for (depth, target) in &probes {
                let e = covered_by_depth.entry(*depth).or_insert((0, 0));
                e.1 += 1;
                if dense.covers_key(target) {
                    e.0 += 1;
                    covered_total += 1;
                }
            }
            let mut w_reports = Vec::new();
            for (wname, qs, exp) in &expected_workloads {
                let covered_qs = qs.iter().filter(|q| dense.covers(q)).count();
                let mut prep_ns = Vec::new();
                let mut full_ns = Vec::new();
                let mut cond_ns = Vec::new();
                for i in 0..11 {
                    for n in 0..3 {
                        let (arm, mode) =
                            [("prepared", 4u8), ("full", 2u8), ("conditional", 3u8)][(i + n) % 3];
                        let t = Instant::now();
                        let actual = batch_stream_digest(
                            if mode == 2 { &full } else { &adaptive },
                            qs,
                            mode,
                            (mode == 3).then_some(&dense),
                            &c,
                        );
                        let ns = t.elapsed().as_nanos() as u64;
                        assert_eq!(actual, *exp, "{name} {wname} {arm}");
                        if i > 0 {
                            match mode {
                                4 => prep_ns.push(ns),
                                2 => full_ns.push(ns),
                                _ => cond_ns.push(ns),
                            }
                        }
                    }
                }
                w_reports.push(json!({
                    "workload": wname,
                    "queries": qs.len(),
                    "covered_queries": covered_qs,
                    "matched_games": exp.0,
                    "witnesses": exp.1,
                    "prepared_median_ms": median_ms(prep_ns),
                    "full_legacy_median_ms": median_ms(full_ns),
                    "variant_median_ms": median_ms(cond_ns),
                }));
            }
            variant_reports.push(json!({
                "name": name,
                "threshold": threshold,
                "span": span,
                "selected": selected.len(),
                "eligible": eligible,
                "truncated": truncated,
                "selected_corpus_hits": selected_corpus_hits,
                "isolated_bytes": dense.bytes,
                "payload_bytes": dense.payload_bytes,
                "rows": dense.rows,
                "hits": dense.hits,
                "build_ns": dense.build_ns,
                "total_build_ns": total_build_ns,
                "adaptive_plus_isolated_bytes": adaptive_bytes + dense.bytes,
                "ratio_vs_compact": ((adaptive_bytes + dense.bytes) as f64 / compact_bytes as f64 * 1000.0).round() / 1000.0,
                "ratio_vs_adaptive": ((adaptive_bytes + dense.bytes) as f64 / adaptive_bytes as f64 * 1000.0).round() / 1000.0,
                "ratio_vs_full_legacy": ((adaptive_bytes + dense.bytes) as f64 / full_bytes as f64 * 1000.0).round() / 1000.0,
                "coverage": {
                    "total": probes.len(),
                    "covered": covered_total,
                    "by_depth": covered_by_depth.into_iter().map(|(d, (cov, tot))| json!({"depth": d, "covered": cov, "total": tot})).collect::<Vec<_>>(),
                },
                "workloads": w_reports,
            }));
        }
        println!(
            "{}",
            json!({
                "records": count,
                "compact_bytes": compact_bytes,
                "adaptive_bytes": adaptive_bytes,
                "full_bytes": full_bytes,
                "compact_copy_ns": compact_copy_ns,
                "adaptive_ready_verified_ns": adaptive_ready_ns,
                "full_ready_verified_ns": full_ready_ns,
                "corpus_unique_positions": corpus.counts.len(),
                "corpus_total_hits": corpus.total_hits,
                "corpus_scan_ns": corpus.scan_ns,
                "frequency_bands": {
                    "eq_1": band_1,
                    "2_to_3": band_2_3,
                    "4_to_7": band_4_7,
                    "8_to_15": band_8_15,
                    "16_to_31": band_16_31,
                    "32_to_63": band_32_63,
                    "ge_64": band_64_plus,
                },
                "variants": variant_reports,
                "scope": "original rich 100K corpus; Full (legacy Reference & packed Full-Recurring >=2) vs Adaptive V7 & Adaptive+ (density64/32/16/8, compact span); 10 timed paired blocks; complete SHA-256 canonical evidence parity; isolated experimental tables"
            })
        );
        return;
    }
    if a.get(3).is_some_and(|a| a == "--conditional-dense") {
        struct Probe {
            name: String,
            query: q::Query,
            target: q::ExactPosition,
            depth: usize,
        }
        struct VariantSpec {
            name: &'static str,
            policy: &'static str,
            threshold: Option<u64>,
            selected: BTreeSet<dense_evidence::Key>,
            eligible: usize,
            truncated: bool,
            selected_corpus_hits: u64,
        }
        assert_eq!(count, 100_000, "original rich scale expected");
        let probes = src
            .read(&c, |s| {
                let step = count.div_ceil(512);
                let mut probes = Vec::<Probe>::new();
                let mut seen = BTreeSet::new();
                for (depth, offset) in [
                    (2usize, 101u64),
                    (4, 211),
                    (8, 307),
                    (16, 401),
                    (24, 503),
                    (32, 601),
                ] {
                    let mut added = 0usize;
                    for i in 0..512u64 {
                        let raw = 1 + (offset + i * 7919) % count;
                        if (raw - 1) % step == 0 {
                            continue;
                        }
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
                        if !seen.insert(key) {
                            continue;
                        }
                        probes.push(Probe {
                            name: format!("probe-ply-{depth}-game-{raw}"),
                            query: query(&b, all, 1, u16::MAX, 1),
                            target,
                            depth,
                        });
                        added += 1;
                        if added == 12 {
                            break;
                        }
                    }
                    assert_eq!(added, 12, "probe sample diversity at depth {depth}");
                }
                Ok(probes)
            })
            .unwrap();
        let mut cases = vec![
            (
                "root".to_owned(),
                query(&Board::startpos(), all, 1, u16::MAX, 1),
            ),
            (
                "root-mainline".to_owned(),
                query(&Board::startpos(), main, 1, u16::MAX, 1),
            ),
            ("branch".to_owned(), branch.clone()),
        ];
        for depth in [2usize, 4, 8, 16, 24, 32] {
            if let Some(p) = probes.iter().find(|p| p.depth == depth) {
                cases.push((p.name.clone(), p.query.clone()));
            }
        }
        let mut cases_with_expected = Vec::new();
        for (name, expr) in cases {
            let q = expr.with_projection(q::Projection::AllWitnesses);
            let expected = stream_digest(&src, &q, 0, None, &c);
            cases_with_expected.push((name, q, expected));
        }
        let sample_freq = dense_evidence::sample_frequencies(&src, &c).unwrap();
        let corpus = dense_evidence::corpus_counts(&src, &c).unwrap();
        let mut specs = Vec::new();
        for (name, max_selected) in [("sample17", 17usize), ("sample256", 256)] {
            let selected = dense_evidence::select_sample(&sample_freq, max_selected);
            let selected_corpus_hits = selected
                .iter()
                .map(|k| corpus.counts.get(k).copied().unwrap_or(0))
                .sum::<u64>();
            specs.push(VariantSpec {
                name,
                policy: "sample-top",
                threshold: None,
                selected,
                eligible: sample_freq.len(),
                truncated: false,
                selected_corpus_hits,
            });
        }
        let density_cap = 16_384usize;
        for (name, threshold) in [("density128", 128u64), ("density64", 64), ("density32", 32)] {
            let (selected, eligible, truncated, selected_corpus_hits) =
                dense_evidence::select_threshold(&corpus.counts, threshold, density_cap);
            specs.push(VariantSpec {
                name,
                policy: "corpus-occurrence-threshold",
                threshold: Some(threshold),
                selected,
                eligible,
                truncated,
                selected_corpus_hits,
            });
        }
        let mut variant_reports = Vec::new();
        for spec in specs {
            let variant_dir = dir.join(format!("conditional-{}", spec.name));
            std::fs::create_dir_all(&variant_dir).unwrap();
            let t = Instant::now();
            let dense = dense_evidence::Dense::build_selected(
                &src,
                &variant_dir,
                spec.name,
                &spec.selected,
                &c,
            );
            let total_build_ns = t.elapsed().as_nanos() as u64;
            let mut covered_by_depth = BTreeMap::<usize, (u64, u64)>::new();
            let mut covered_total = 0u64;
            for p in &probes {
                let entry = covered_by_depth.entry(p.depth).or_insert((0, 0));
                entry.1 += 1;
                if dense.covers_key(&p.target) {
                    entry.0 += 1;
                    covered_total += 1;
                }
            }
            let coverage = covered_by_depth
                .into_iter()
                .map(|(depth, (covered, total))| {
                    json!({"depth": depth, "covered": covered, "total": total})
                })
                .collect::<Vec<_>>();
            let mut case_reports = Vec::new();
            for (name, q, expected) in &cases_with_expected {
                let mut samples = Vec::new();
                for i in 0..31 {
                    let mut block = Vec::new();
                    for n in 0..3 {
                        let (arm, mode) =
                            [("prepared", 4u8), ("full", 2u8), ("conditional", 3u8)][(i + n) % 3];
                        let t = Instant::now();
                        let actual = stream_digest(
                            if mode == 2 { &full } else { &adaptive },
                            q,
                            mode,
                            (mode == 3).then_some(&dense),
                            &c,
                        );
                        let ns = t.elapsed().as_nanos() as u64;
                        assert_eq!(actual, *expected, "{name} {arm}");
                        block.push(json!({"arm": arm, "ns": ns}));
                    }
                    if i > 0 {
                        samples.push(block);
                    }
                }
                case_reports.push(json!({
                    "case": name,
                    "covered": dense.covers(q),
                    "matched": expected.0,
                    "witnesses": expected.1,
                    "sha256": expected.2,
                    "samples": samples,
                }));
            }
            variant_reports.push(json!({
                "name": spec.name,
                "policy": spec.policy,
                "threshold": spec.threshold,
                "selected": spec.selected.len(),
                "eligible": spec.eligible,
                "truncated": spec.truncated,
                "selected_corpus_hits": spec.selected_corpus_hits,
                "isolated_bytes": dense.bytes,
                "build_ns": dense.build_ns,
                "total_build_ns": total_build_ns,
                "rows": dense.rows,
                "hits": dense.hits,
                "payload_bytes": dense.payload_bytes,
                "adaptive_plus_isolated_bytes": adaptive_bytes + dense.bytes,
                "coverage": {
                    "total": probes.len(),
                    "covered": covered_total,
                    "by_depth": coverage,
                },
                "cases": case_reports,
            }));
        }
        println!(
            "{}",
            json!({
                "records": count,
                "compact_bytes": compact_bytes,
                "adaptive_bytes": adaptive_bytes,
                "full_bytes": full_bytes,
                "compact_copy_ns": compact_copy_ns,
                "adaptive_ready_verified_ns": adaptive_ready_ns,
                "full_ready_verified_ns": full_ready_ns,
                "sample_positions": sample_freq.len(),
                "corpus_unique_positions": corpus.counts.len(),
                "corpus_total_hits": corpus.total_hits,
                "corpus_scan_ns": corpus.scan_ns,
                "density_cap": density_cap,
                "probe_count": probes.len(),
                "variants": variant_reports,
                "scope": "original rich native corpus; conditional complete occurrence index vs prepared Adaptive and Full Reference; 3 rotated arms, 30 paired blocks; complete canonical evidence digest parity; isolated experimental tables, no transactional integration"
            })
        );
        return;
    }
    if a.get(3).is_some_and(|a| {
        a == "--corpus-witness" || a == "--dense-witness" || a == "--prepared-witness"
    }) {
        let prepared = a[3] == "--prepared-witness";
        let dense = if a[3] == "--dense-witness" {
            Some(dense_evidence::Dense::build(&src, dir, &c))
        } else {
            None
        };
        use sha2::{Digest, Sha256};
        // Compare complete ordered evidence streams by length-delimited
        // field digest, without materializing all matches in RAM.
        let summarize = |db: &NativeDatabase, q: &q::Query, mode: u8| {
            db.read(&c, |s| {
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
                let admitted = if mode == 3 {
                    if dense.as_ref().unwrap().visit(q, &c, &mut consume)? {
                        true
                    } else {
                        s.shared_visit_exact_witnesses_screen(q, 4, &mut consume)?
                    }
                } else {
                    s.shared_visit_exact_witnesses_screen(q, mode, &mut consume)?
                };
                assert!(admitted, "stream not admitted");
                Ok((games, witnesses, format!("{:x}", hash.finalize())))
            })
            .unwrap()
        };
        let early = Start::Fen {
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
            chess960: false,
        }
        .board()
        .unwrap();
        let mut reports = Vec::new();
        assert_eq!(count, 100_000, "original rich scale expected");
        let mut cases = [
            ("root", query(&Board::startpos(), all, 1, u16::MAX, 1)),
            ("early", query(&early, all, 1, u16::MAX, 1)),
            ("early-window", query(&early, all, 1, 1, 1)),
            (
                "root-mainline",
                query(&Board::startpos(), main, 1, u16::MAX, 1),
            ),
            ("early-mainline", query(&early, main, 1, u16::MAX, 1)),
            ("early-mainline-window", query(&early, main, 1, 1, 1)),
            ("branch", branch.clone()),
            ("branch-window", query(&b, all, label, label, 1)),
            ("mainline", mainline.clone()),
        ]
        .into_iter()
        .map(|(name, q)| (name.to_owned(), q, None))
        .collect::<Vec<_>>();
        if dense.is_some() {
            // Hold out source records from the frequency-learning sample.
            // Deterministic depth-stratified probes; never select according
            // to coverage, and never interpret them as user query frequency.
            let extra = src
                .read(&c, |s| {
                    let step = count.div_ceil(512);
                    let mut out = Vec::new();
                    let mut seen = std::collections::BTreeSet::new();
                    for (depth, offset) in [(2usize, 101u64), (4, 211), (8, 307), (16, 401)] {
                        let mut added = 0;
                        for i in 0..64u64 {
                            let raw = 1 + (offset + i * 7919) % count;
                            if (raw - 1) % step == 0 {
                                continue;
                            }
                            let v = s.mainline(GameId(raw))?;
                            if v.start() != &Start::Standard || v.len() < depth {
                                continue;
                            }
                            let mut b = v.start().board()?;
                            for w in v.moves().take(depth) {
                                b.play(Move::from_word(w)).unwrap();
                            }
                            let target = q::ExactPosition::from_board(&b);
                            let k = plybyte_index::disk::research_exact_key(&target);
                            if !seen.insert(k) {
                                continue;
                            }
                            out.push((
                                format!("heldout-ply-{depth}-game-{raw}"),
                                query(&b, all, 1, u16::MAX, 1),
                                Some((raw, depth)),
                            ));
                            added += 1;
                            if added == 3 {
                                break;
                            }
                        }
                        assert_eq!(added, 3, "heldout sample diversity");
                    }
                    Ok(out)
                })
                .unwrap();
            cases.extend(extra);
        }
        for (name, expr, heldout) in cases {
            let q = expr.with_projection(q::Projection::AllWitnesses);
            let expected = summarize(&src, &q, 0);
            let mut samples = Vec::new();
            for i in 0..31 {
                let mut pair = Vec::new();
                for mode in if dense.is_some() {
                    (0..4)
                        .map(|n| [1, 2, 3, 4][(i + n) % 4])
                        .collect::<Vec<_>>()
                } else if prepared {
                    if i % 2 == 0 {
                        vec![1, 2, 4]
                    } else {
                        vec![4, 2, 1]
                    }
                } else if i % 2 == 0 {
                    vec![1, 2]
                } else {
                    vec![2, 1]
                } {
                    let t = Instant::now();
                    let actual = summarize(if mode == 2 { &full } else { &adaptive }, &q, mode);
                    let ns = t.elapsed().as_nanos() as u64;
                    assert_eq!(actual, expected, "{name} mode {mode}");
                    pair.push(json!({"mode":mode,"ns":ns}));
                }
                if i > 0 {
                    samples.push(pair);
                }
            }
            reports.push(json!({"case":name,"heldout":heldout,"dense_covered":dense.as_ref().map(|d|d.covers(&q)),"matched":expected.0,"witnesses":expected.1,"sha256":expected.2,"samples":samples}));
        }
        println!(
            "{}",
            json!({"records":count,"compact_bytes":compact_bytes,"adaptive_bytes":adaptive_bytes,"full_bytes":full_bytes,"compact_copy_ns":compact_copy_ns,"adaptive_ready_verified_ns":adaptive_ready_ns,"full_ready_verified_ns":full_ready_ns,"dense":dense.as_ref().map(|d|json!({"isolated_bytes":d.bytes,"build_ns":d.build_ns,"rows":d.rows,"hits":d.hits,"payload_bytes":d.payload_bytes,"adaptive_plus_isolated_bytes":adaptive_bytes+d.bytes})),"cases":reports,
        "scope":"cross-record complete exact occurrence streams; same canonical evidence digest; Adaptive candidate+replay vs Full direct groups; 30 paired batches; experimental only"})
        );
        return;
    }
    if a.len() == 4 {
        // Same source records and same query per game across all arms.
        // Repeated root/branch probes and each sampled game's terminal
        // position exercise dense, absent, rare and terminal evidence.
        let fixtures = src
            .read(&c, |s| {
                let mut rows = Vec::new();
                for raw in 1..=count.min(4096) {
                    if rows.len() == 64 {
                        break;
                    }
                    let id = GameId(raw);
                    let v = match s.mainline(id) {
                        Ok(v) => v,
                        Err(plybyte_core::Error::NotFound) => continue,
                        Err(e) => return Err(e),
                    };
                    if v.start() != &Start::Standard || v.len() < 24 {
                        continue;
                    }
                    let mut terminal = v.start().board()?;
                    for w in v.moves() {
                        terminal.play(Move::from_word(w)).unwrap();
                    }
                    rows.push((id, terminal));
                }
                assert_eq!(rows.len(), 64);
                Ok(rows)
            })
            .unwrap();
        let mut reports = Vec::new();
        for projection in [
            q::Projection::FirstWitnessPerClause,
            q::Projection::AllWitnesses,
        ] {
            for (name, inputs) in [
                (
                    "root",
                    fixtures
                        .iter()
                        .map(|(id, _)| (*id, query(&Board::startpos(), all, 1, u16::MAX, 1)))
                        .collect::<Vec<_>>(),
                ),
                (
                    "terminal",
                    fixtures
                        .iter()
                        .map(|(id, b)| (*id, query(b, all, 1, u16::MAX, 1)))
                        .collect::<Vec<_>>(),
                ),
                (
                    "branch-and-window",
                    std::iter::once((sample, branch.clone()))
                        .chain(std::iter::once((sample, query(&b, all, label, label, 1))))
                        .chain(fixtures.iter().map(|(id, _)| (*id, branch.clone())))
                        .collect::<Vec<_>>(),
                ),
            ] {
                let inputs = inputs
                    .into_iter()
                    .map(|(id, q)| (id, q.with_projection(projection)))
                    .collect::<Vec<_>>();
                let expected = src
                    .read(&c, |s| {
                        inputs
                            .iter()
                            .map(|(id, q)| s.shared_record_witnesses_replay_control(*id, q))
                            .collect::<plybyte_core::Result<Vec<_>>>()
                    })
                    .unwrap();
                let mut timings = Vec::new();
                for i in 0..31 {
                    let mut block = Vec::new();
                    for n in 0..3 {
                        let mode = (i + n) % 3;
                        let t = Instant::now();
                        let result = match mode {
                            0 => adaptive.read(&c, |s| {
                                inputs
                                    .iter()
                                    .map(|(id, q)| s.shared_record_witnesses(*id, q))
                                    .collect::<plybyte_core::Result<Vec<_>>>()
                            }),
                            1 => full.read(&c, |s| {
                                inputs
                                    .iter()
                                    .map(|(id, q)| s.shared_record_witnesses(*id, q))
                                    .collect::<plybyte_core::Result<Vec<_>>>()
                            }),
                            _ => full.read(&c, |s| {
                                inputs
                                    .iter()
                                    .map(|(id, q)| s.shared_record_witnesses_full_next(*id, q))
                                    .collect::<plybyte_core::Result<Vec<_>>>()
                            }),
                        }
                        .unwrap();
                        let ns = t.elapsed().as_nanos() as u64;
                        assert_eq!(result, expected, "{name} {projection:?}");
                        block.push(json!({"mode":mode,"ns":ns}));
                    }
                    if i > 0 {
                        timings.push(block);
                    }
                }
                reports.push(json!({"case":name,"projection":format!("{projection:?}"),"queries":inputs.len(),
                    "matched":expected.iter().filter(|w|w.is_some()).count(),"witnesses":expected.iter().filter_map(|w|w.as_ref()).map(Vec::len).sum::<usize>(),"samples":timings}));
            }
        }
        println!(
            "{}",
            json!({"records":count,"compact_bytes":compact_bytes,"adaptive_bytes":adaptive_bytes,"full_bytes":full_bytes,
            "cases":reports,"scope":"single exact length-one witness projection, 30 paired batches, complete canonical evidence parity; experimental only"})
        );
        return;
    }
    let mut cases = vec![
        ("branch-only", branch),
        ("mainline", mainline),
        ("branch-window", query(&b, all, label, label, 1)),
        ("branch-persistence", query(&b, all, 1, u16::MAX, 2)),
    ];
    if label > 1 {
        cases.push(("before-branch-window", query(&b, all, 1, label - 1, 1)));
    }
    let mut reports = Vec::new();
    for (name, q) in cases {
        for req in [
            q::PageRequest::new(25).unwrap(),
            q::PageRequest::new(25).unwrap().with_total(),
            q::PageRequest::count_only(),
        ] {
            let control = src
                .read(&c, |s| s.shared_query_page_replay_control(&q, &req))
                .unwrap()
                .page;
            let reference = full
                .read(&c, |s| s.shared_query_page_measured(&q, &req))
                .unwrap()
                .page;
            assert_eq!(control.ids, reference.ids);
            assert_eq!(control.exact_total, reference.exact_total);
            assert_eq!(control.next.is_some(), reference.next.is_some());
            let mut samples = Vec::new();
            for i in 0..31 {
                let mut block = Vec::new();
                for n in 0..3 {
                    let mode = (i + n) % 3;
                    let t = Instant::now();
                    let r = match mode {
                        0 => adaptive.read(&c, |s| s.shared_query_page_hybrid_screen(&q, &req)),
                        1 => full.read(&c, |s| s.shared_query_page_measured(&q, &req)),
                        _ => full.read(&c, |s| s.shared_query_page_full_next(&q, &req)),
                    }
                    .unwrap();
                    let ns = t.elapsed().as_nanos() as u64;
                    assert_eq!(r.page.ids, control.ids, "{name}");
                    assert_eq!(r.page.exact_total, control.exact_total);
                    assert_eq!(r.page.next.is_some(), control.next.is_some());
                    if i == 0 {
                        if let Some(cursor) = r.page.next.clone() {
                            let next = req.clone().after(cursor);
                            let next_page = match mode {
                                0 => adaptive.read(&c, |s| {
                                    let a = s.shared_query_page_hybrid_screen(&q, &next)?.page;
                                    assert_eq!(
                                        a,
                                        s.shared_query_page_replay_control(&q, &next)?.page
                                    );
                                    Ok(a)
                                }),
                                1 => full.read(&c, |s| {
                                    s.shared_query_page_measured(&q, &next).map(|x| x.page)
                                }),
                                _ => full.read(&c, |s| {
                                    let a = s.shared_query_page_full_next(&q, &next)?.page;
                                    assert_eq!(
                                        a,
                                        s.shared_query_page_replay_control(&q, &next)?.page
                                    );
                                    Ok(a)
                                }),
                            }
                            .unwrap();
                            assert!(!next_page.ids.is_empty());
                        }
                    }
                    block.push(
                        json!({"mode":mode,"ns":ns,"replayed":r.diagnostics.replayed_records}),
                    );
                }
                if i > 0 {
                    samples.push(block);
                }
            }
            reports.push(json!({"case":name,"limit":req.limit(),"counted":req.wants_total(),"total":control.exact_total,"samples":samples}));
        }
    }
    println!(
        "{}",
        json!({"records":count,"sample_id":sample.0,"ply":ply,"move_label":label,"path":[anchor,alt],
        "branch_witness_count":expected.len(),"branch_only_in_sample":true,"compact_bytes":compact_bytes,
        "adaptive_bytes":adaptive_bytes,"full_bytes":full_bytes,"compact_copy_ns":compact_copy_ns,
        "adaptive_ready_verified_ns":adaptive_ready_ns,"full_ready_verified_ns":full_ready_ns,
        "cases":reports,"scope":"original rich native corpus; same logical records; real branch-only witness in sampled game; 30 paired blocks; current Reference physical layout, no Full storage redesign; verified ready times include construction and verification"})
    );
}
