//! Research-only selective-cap profile Pareto screen against the actual 0.3.0 profiles.
//! Reuses existing native production matrix helpers, same admitted public corpus,
//! no proprietary source or new codec. Research copies are never released.
use chessdb::{
    material::{Count, MaterialCondition},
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
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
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
        assert_eq!(cnt, stats.total);
        let h = hash_debug(&(
            cnt,
            stats.continuations,
            rows.rows,
            rows.page.ids,
            rows.page.exact_total,
            rows.page.next.is_some(),
        ));
        Ok((cnt, h))
    })
    .unwrap()
}

fn hash_debug(value: &impl std::fmt::Debug) -> String {
    format!("{:x}", Sha256::digest(format!("{value:?}").as_bytes()))
}

struct Arm {
    name: &'static str,
    path: PathBuf,
    db: NativeDatabase,
    compacted_bytes: u64,
    ready_verified_ns: u64,
    phases_ns: Option<[u64; 3]>,
    covered: u64,
}
// Keep the independent source, policy and resource arguments explicit in this research harness.
#[allow(clippy::too_many_arguments)]
fn build_arm(
    src: &NativeDatabase,
    source_sid: Snapshot,
    dir: &Path,
    name: &'static str,
    profile: ProfileOptions,
    cap: Option<u32>,
    opts: NativeOptions,
    c: &Cancel,
) -> Arm {
    let work = dir.join(format!("{name}-work.pbyte"));
    let path = dir.join(format!("{name}.pbyte"));
    let start = Instant::now();
    let mut phases_ns = None;
    if let Some(cap) = cap {
        // Same source copy and same atomic production profile builder and
        // verifier, changing only the complete-occurrence max_selected cap.
        src.compact_copy(&work).unwrap();
        let candidate = NativeDatabase::open(&work, opts).unwrap();
        assert_eq!(candidate.snapshot_id().unwrap(), source_sid);
        let sid = candidate.research_extended_cap(source_sid, cap, c).unwrap();
        candidate
            .read(c, |s| {
                assert_eq!(s.id(), sid);
                assert_eq!(s.profile()?, profile);
                assert!(s.extended_occurrence_positions()? <= u64::from(cap));
                s.verify()?;
                Ok(())
            })
            .unwrap();
        candidate.close();
    } else if std::env::var_os("PLYBYTE_OCCURRENCE_FOLLOWUP").is_some() {
        // Identical sequence to prepare_profile_copy, with timers only
        // between public API boundaries. Same harness compiled in both arms.
        c.check().unwrap();
        assert_eq!(src.snapshot_id().unwrap(), source_sid);
        src.compact_copy(&work).unwrap();
        c.check().unwrap();
        let candidate = NativeDatabase::open(&work, opts).unwrap();
        assert_eq!(candidate.snapshot_id().unwrap(), source_sid);
        let copied = start.elapsed().as_nanos() as u64;
        let sid = candidate.set_profile(source_sid, profile, c).unwrap();
        let built = start.elapsed().as_nanos() as u64;
        candidate
            .read(c, |s| {
                assert_eq!(s.id(), sid);
                assert_eq!(s.profile()?, profile);
                s.verify()?;
                Ok(())
            })
            .unwrap();
        assert_eq!(src.snapshot_id().unwrap(), source_sid);
        candidate.close();
        let verified = start.elapsed().as_nanos() as u64;
        phases_ns = Some([copied, built - copied, verified - built]);
    } else {
        src.prepare_profile_copy(source_sid, &work, profile, opts, c)
            .unwrap();
    }
    assert_eq!(src.snapshot_id().unwrap(), source_sid);
    let ready_verified_ns = start.elapsed().as_nanos() as u64;
    let db = NativeDatabase::open_read_only(&work, opts).unwrap();
    let compacted_bytes = db.compact_copy(&path).unwrap();
    db.close();
    std::fs::remove_file(&work).unwrap();
    let _ = std::fs::remove_file(work.with_extension("pbyte-lock"));
    let db = NativeDatabase::open_read_only(&path, opts).unwrap();
    let caps = db.capabilities(c).unwrap();
    assert_eq!(caps.profile, profile);
    assert_eq!(caps.format_revision, FORMAT_REVISION);
    assert_eq!(caps.index_version, INDEX_VERSION);
    let covered = caps.extended_occurrence_positions;
    eprintln!(
        "{name}: ready {} ms, {compacted_bytes} bytes, {covered} covered",
        ready_verified_ns / 1_000_000
    );
    Arm {
        name,
        path,
        db,
        compacted_bytes,
        ready_verified_ns,
        phases_ns,
        covered,
    }
}

#[derive(Clone)]
struct Target {
    label: String,
    board: Board,
    id: GameId,
    ply: usize,
    games: u64,
}

fn exact_key(b: &Board) -> [u8; 104] {
    q::ExactPosition::from_board(b).key()
}
fn played(sans: &[&str]) -> Board {
    let mut b = Board::startpos();
    for san in sans {
        let m = gigachess::san::san_to_move(&b, san).unwrap();
        b.play(m).unwrap();
    }
    b
}
fn select_targets(
    src: &NativeDatabase,
    balanced: &NativeDatabase,
    n: u64,
    c: &Cancel,
) -> (Vec<Target>, String) {
    // Candidate positions selected independently of the occurrence directory.
    // Deterministic sample across games and plies; classify by true public
    // counted matches, not the selector's own coverage or timing.
    let (samples, event) = src
        .read(c, |s| {
            let mut targets = Vec::new();
            let mut seen = BTreeSet::new();
            let mut event = None;
            for i in 0..18u64 {
                let id = GameId(1 + (137 + i * 7919) % n);
                let g = s.game(id)?;
                if event.is_none() {
                    event = g.header.event.name.clone();
                }
                let mut b = g.start.board()?;
                for (j, node) in g.line.moves.iter().take(60).enumerate() {
                    b.play(Move::from_word(node.word)).unwrap();
                    let p = j + 1;
                    if [2, 4, 8, 12, 24, 40, 60].contains(&p) && seen.insert(exact_key(&b)) {
                        targets.push(Target {
                            label: format!("sample-{i}-ply{p}"),
                            board: b,
                            id,
                            ply: p,
                            games: 0,
                        });
                    }
                }
            }
            Ok((targets, event.unwrap_or_else(|| "?".into())))
        })
        .unwrap();
    let mut out = vec![
        Target {
            label: "root".into(),
            board: Board::startpos(),
            id: GameId(1),
            ply: 0,
            games: 0,
        },
        Target {
            label: "e4".into(),
            board: played(&["e4"]),
            id: GameId(1),
            ply: 1,
            games: 0,
        },
        Target {
            label: "d4".into(),
            board: played(&["d4"]),
            id: GameId(1),
            ply: 1,
            games: 0,
        },
        Target {
            label: "transposition-d4-c4-Nf6-e6".into(),
            board: played(&["d4", "Nf6", "c4", "e6"]),
            id: GameId(1),
            ply: 4,
            games: 0,
        },
    ];
    let mut seen: BTreeSet<_> = out.iter().map(|t| exact_key(&t.board)).collect();
    let mut groups = BTreeMap::new();
    for mut t in samples {
        if !seen.insert(exact_key(&t.board)) {
            continue;
        }
        let qy = exact_q(&t.board, q::VariationScope::AllVariations, 1, u16::MAX);
        t.games = balanced.read(c, |s| s.query_count(&qy)).unwrap();
        let frequency = match t.games {
            0 => 0,
            1 => 1,
            2..=31 => 2,
            32..=999 => 3,
            _ => 4,
        };
        let phase = match t.ply {
            0..=8 => 0,
            9..=24 => 1,
            _ => 2,
        };
        let count = groups.entry((frequency, phase)).or_insert(0);
        if *count < 1 && t.games > 0 {
            *count += 1;
            out.push(t);
        }
    }
    for t in &mut out {
        if t.games == 0 {
            let qy = exact_q(&t.board, q::VariationScope::AllVariations, 1, u16::MAX);
            t.games = balanced.read(c, |s| s.query_count(&qy)).unwrap();
        }
    }
    (out, event)
}

// Execute all profiles in rotated order; cold here is explicitly first
// measured call after construction/open, not a forced cold OS page cache.
fn compare<T: std::fmt::Debug + PartialEq + Clone>(
    arms: &[Arm],
    label: &str,
    blocks: usize,
    workload: impl Fn(&NativeDatabase) -> T,
) -> Value {
    let mut first = Vec::new();
    let mut oracle = None;
    for arm in arms {
        let start = Instant::now();
        let got = workload(&arm.db);
        let ns = start.elapsed().as_nanos() as u64;
        if let Some(ref expected) = oracle {
            assert_eq!(&got, expected, "{label} {}", arm.name);
        } else {
            oracle = Some(got);
        }
        first.push(ns);
    }
    let expected = oracle.unwrap();
    let mut samples: Vec<Vec<u64>> = vec![Vec::new(); arms.len()];
    // Compact is the independently measured fallback/oracle for each workload.
    // Avoid repeating minute-long million-game rare scans; timed profiles all
    // receive identical rotating blocks. Compact first observed value retained.
    for round in 0..blocks {
        for j in 0..(arms.len() - 1).max(1) {
            let idx = if arms.len() == 1 {
                0
            } else {
                1 + (j + round) % (arms.len() - 1)
            };
            let start = Instant::now();
            let got = workload(&arms[idx].db);
            let ns = start.elapsed().as_nanos() as u64;
            assert_eq!(got, expected, "{label} {}", arms[idx].name);
            samples[idx].push(ns);
        }
    }
    let mut map = serde_json::Map::new();
    for (i, arm) in arms.iter().enumerate() {
        map.insert(
            arm.name.into(),
            json!({"first_observed_ns":first[i],"repeat":stats_ms(&samples[i])}),
        );
    }
    eprintln!("{label}: {:?}", expected);
    json!({"workload":label,"result":format!("{expected:?}"),"arms":map})
}

fn prepared_repeat(
    arms: &[Arm],
    query: &q::Query,
    target: &q::ExactPosition,
    req: &q::PageRequest,
    c: &Cancel,
) -> Value {
    let mut prep_times = BTreeMap::new();
    let mut prepared = Vec::new();
    for arm in arms {
        let t = Instant::now();
        let p = arm
            .db
            .read(c, |s| {
                s.prepare_opening(query, target, OpeningPreparationLimits::default())
            })
            .unwrap();
        prep_times.insert(arm.name, t.elapsed().as_nanos() as u64);
        prepared.push(p);
    }
    let mut results: BTreeMap<&str, Vec<u64>> = arms.iter().map(|a| (a.name, Vec::new())).collect();
    let mut identity = None;
    for round in 0..6 {
        for j in 0..arms.len() {
            let i = (j + round) % arms.len();
            let t = Instant::now();
            let value = arms[i]
                .db
                .read(c, |s| {
                    let stats = s.prepared_opening_statistics(&prepared[i])?;
                    let rows = s.prepared_opening_rows(&prepared[i], query, target, req)?;
                    let cnt = s.prepared_opening_count(&prepared[i])?;
                    assert_eq!(cnt, stats.total);
                    Ok(hash_debug(&(
                        cnt,
                        stats.continuations,
                        rows.rows,
                        rows.page.ids,
                        rows.page.exact_total,
                        rows.page.next.is_some(),
                    )))
                })
                .unwrap();
            let ns = t.elapsed().as_nanos() as u64;
            if let Some(ref old) = identity {
                assert_eq!(old, &value);
            } else {
                identity = Some(value);
            }
            results.get_mut(arms[i].name).unwrap().push(ns);
        }
    }
    let mut map = serde_json::Map::new();
    for a in arms {
        let values = &results[a.name];
        map.insert(
            a.name.into(),
            json!({"prepare_ns":prep_times[a.name],"first_observed_ns":values[0],
            "repeat":stats_ms(&values[1..])}),
        );
    }
    json!({"workload":"opening/e4-prepared-repeated","result":identity.unwrap(),"arms":map})
}

fn long_page(db: &NativeDatabase, qy: &q::Query, c: &Cancel) -> String {
    db.read(c, |s| {
        let mut req = q::PageRequest::new(1000).unwrap().with_total();
        let mut ids = Vec::new();
        let mut totals = Vec::new();
        let mut remaining = false;
        for _ in 0..5 {
            let p = QueryPages::page(s, qy, &req, q::Cancellation::default())?;
            totals.push(p.exact_total);
            ids.extend(p.ids);
            remaining = p.next.is_some();
            let Some(cursor) = p.next else {
                break;
            };
            req = q::PageRequest::new(1000).unwrap().after(cursor);
        }
        Ok(hash_debug(&(ids, totals, remaining)))
    })
    .unwrap()
}

fn per_record(db: &NativeDatabase, target: &Target, n: u64, c: &Cancel) -> String {
    let qy = exact_q(&target.board, q::VariationScope::AllVariations, 1, u16::MAX)
        .with_projection(q::Projection::AllWitnesses);
    db.read(c, |s| {
        let mut output = Vec::new();
        for id in
            std::iter::once(target.id).chain((0..31u64).map(|i| GameId(1 + (137 + i * 7919) % n)))
        {
            let result = s.shared_record_witnesses(id, &qy)?;
            output.push((id, result));
        }
        Ok(hash_debug(&output))
    })
    .unwrap()
}

fn logical_digest(db: &NativeDatabase, c: &Cancel) -> String {
    db.read(c, |s| {
        let mut h = Sha256::new();
        s.visit(|record| {
            let bytes = serde_json::to_vec(&record).map_err(|e| Error::Invalid(e.to_string()))?;
            h.update((bytes.len() as u64).to_le_bytes());
            h.update(bytes);
            Ok(())
        })?;
        Ok(format!("{:x}", h.finalize()))
    })
    .unwrap()
}

fn edit_probe(
    arm: Arm,
    opts: NativeOptions,
    records: &[records::PlayableRecord],
    target: &Target,
    c: &Cancel,
) -> Value {
    arm.db.close();
    let db = NativeDatabase::open(&arm.path, opts).unwrap();
    let before = logical_digest(&db, c);
    let mut sid = db.snapshot_id().unwrap();
    let query = exact_q(&target.board, q::VariationScope::AllVariations, 1, u16::MAX)
        .with_projection(q::Projection::AllWitnesses);
    let mut samples = Vec::new();
    let mut restored_samples = Vec::new();
    // Same record changes on every arm; truncate to two plies then restore
    // original full annotations/variations. Cancellation must preserve seal.
    let stopped = Cancel::default();
    stopped.cancel();
    assert!(db
        .commit(
            sid,
            vec![Mutation::ReplaceRecord(records[0].clone())],
            &stopped
        )
        .is_err());
    assert_eq!(db.snapshot_id().unwrap(), sid);
    let before_wits = witness_batch_digest(&db, std::slice::from_ref(&query), c);
    let prep_query = q::Query::new(q::Expr::True);
    let target_exact = q::ExactPosition::from_board(&target.board);
    let stale = db
        .read(c, |s| {
            s.prepare_opening(
                &prep_query,
                &target_exact,
                OpeningPreparationLimits::default(),
            )
        })
        .unwrap();
    for (index, original) in records.iter().enumerate() {
        let mut edited = original.clone();
        edited.game.header.event.name = Some("Occurrence profile probe".into());
        if edited.game.line.moves.len() >= 4 {
            edited.game.line.moves.truncate(2);
            edited.game.header.mainline_plies = 2;
            edited.attributes = records::RecordAttributes::authored(&edited.game).unwrap();
        }
        let now = Instant::now();
        sid = db
            .commit(sid, vec![Mutation::ReplaceRecord(edited)], c)
            .unwrap()
            .0;
        samples.push(now.elapsed().as_nanos() as u64);
        if index == 0 {
            assert!(db.read(c, |s| s.prepared_opening_count(&stale)).is_err());
        }
        let now = Instant::now();
        sid = db
            .commit(sid, vec![Mutation::ReplaceRecord(original.clone())], c)
            .unwrap()
            .0;
        restored_samples.push(now.elapsed().as_nanos() as u64);
    }
    db.read(c, |s| {
        s.verify()?;
        Ok(())
    })
    .unwrap();
    let after = logical_digest(&db, c);
    assert_eq!(before, after);
    assert_eq!(
        before_wits,
        witness_batch_digest(&db, std::slice::from_ref(&query), c)
    );
    db.close();
    let db = NativeDatabase::open_read_only(&arm.path, opts).unwrap();
    assert_eq!(db.snapshot_id().unwrap(), sid);
    db.read(c, |s| {
        s.verify()?;
        Ok(())
    })
    .unwrap();
    assert_eq!(after, logical_digest(&db, c));
    db.close();
    json!({"profile":arm.name,"replace":stats_ms(&samples),"restore":stats_ms(&restored_samples),
        "logical_sha256":after,"witness_restored":before_wits,
        "cancel_atomic":true,"reopen_verify":true,"mutations":records.len()})
}

fn followup(
    src: &NativeDatabase,
    sid: Snapshot,
    dir: &Path,
    opts: NativeOptions,
    c: &Cancel,
    n: u64,
) {
    let arm = build_arm(
        src,
        sid,
        dir,
        "extended",
        ProfileOptions::EXTENDED,
        None,
        opts,
        c,
    );
    let e4_board = played(&["e4"]);
    let targets = [
        Target {
            label: "root".into(),
            board: Board::startpos(),
            id: GameId(1),
            ply: 0,
            games: n,
        },
        Target {
            label: "e4".into(),
            board: e4_board,
            id: GameId(1),
            ply: 1,
            games: 0,
        },
    ];
    let e4 = &targets[1];
    let qy = exact_q(&e4.board, q::VariationScope::AllVariations, 1, u16::MAX);
    let wq = qy.clone().with_projection(q::Projection::AllWitnesses);
    let req = q::PageRequest::new(100).unwrap().with_total();
    let oq = q::Query::new(q::Expr::True).with_sort(q::Sort::StrongestDescending);
    let oq_req = q::PageRequest::new(25).unwrap().with_total();
    let exact = q::ExactPosition::from_board(&e4.board);
    let logical = logical_digest(src, c);
    let records = src
        .read(c, |s| {
            (0..8u64)
                .map(|i| s.record(GameId(1 + (i * 997) % n)))
                .collect::<Result<Vec<_>>>()
        })
        .unwrap();
    let arms = [arm];
    let mut workloads = vec![
        compare(&arms, "record-witness/e4-32", 7, |db| {
            per_record(db, e4, n, c)
        }),
        compare(&arms, "witness/e4", 7, |db| {
            witness_batch_digest(db, std::slice::from_ref(&wq), c)
        }),
        compare(&arms, "page/e4", 7, |db| page_digest(db, &qy, &req, c)),
        compare(&arms, "opening/e4-ordinary", 7, |db| {
            opening_digest(db, &oq, &exact, &oq_req, false, c)
        }),
        compare(&arms, "long-page/e4-5x1000", 7, |db| long_page(db, &qy, c)),
    ];
    let finite = exact_q(&e4.board, q::VariationScope::Mainline, 1, 2)
        .with_projection(q::Projection::FirstWitnessPerClause);
    workloads.push(compare(&arms, "record-witness/e4-finite-first", 7, |db| {
        db.read(c, |s| {
            let mut out = Vec::new();
            for i in 0..32u64 {
                let id = GameId(1 + (137 + i * 7919) % n);
                out.push(s.shared_record_witnesses(id, &finite)?);
            }
            Ok(hash_debug(&out))
        })
        .unwrap()
    }));
    let probes: Vec<_> = targets
        .iter()
        .map(|t| {
            let k = q::ExactPosition::from_board(&t.board);
            (
                t.label.clone(),
                arms[0]
                    .db
                    .read(c, |s| s.extended_covers_position(&k))
                    .unwrap(),
            )
        })
        .collect();
    let a = &arms[0];
    let bytes = a.compacted_bytes;
    let ready = a.ready_verified_ns;
    let covered = a.covered;
    let phases = a.phases_ns.unwrap();
    let seal = a.db.read(c, |s| s.research_occurrence_digest()).unwrap();
    let edit = edit_probe(arms.into_iter().next().unwrap(), opts, &records, e4, c);
    assert_eq!(edit["logical_sha256"].as_str().unwrap(), logical);
    println!(
        "{}",
        json!({"records":n,"logical_sha256":logical,"bytes":bytes,"ready_verified_ns":ready,"phase_ns":{"copy_open":phases[0],"profile_build":phases[1],"verify_close":phases[2]},"covered":covered,"occurrence_sha256":seal,"coverage":probes,"workloads":workloads,"edits":edit,"process_hwm_kib":proc_hwm_kib()})
    );
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 3, "source.pbyte workdir");
    let dir = Path::new(&args[2]);
    std::fs::create_dir_all(dir).unwrap();
    let opts = NativeOptions {
        map_bytes: 16usize << 30,
        max_read_age: Duration::from_secs(1800),
    };
    let c = Cancel::default();
    let src = NativeDatabase::open_read_only(Path::new(&args[1]), opts).unwrap();
    let n = src.read(&c, |s| s.count()).unwrap();
    let source_sid = src.snapshot_id().unwrap();
    if std::env::var_os("PLYBYTE_OCCURRENCE_FOLLOWUP").is_some() {
        followup(&src, source_sid, dir, opts, &c, n);
        return;
    }
    let mut arms = vec![];
    for (name, profile, cap) in [
        ("compact", ProfileOptions::COMPACT, None),
        ("balanced", ProfileOptions::BALANCED, None),
        ("extended", ProfileOptions::EXTENDED, None),
        ("top128", ProfileOptions::EXTENDED, Some(128)),
        ("top1024", ProfileOptions::EXTENDED, Some(1024)),
    ] {
        arms.push(build_arm(
            &src, source_sid, dir, name, profile, cap, opts, &c,
        ));
    }
    let (targets, event) = select_targets(&src, &arms[1].db, n, &c);
    let mut target_report = vec![];
    let mut workloads = vec![];
    let req = q::PageRequest::new(100).unwrap().with_total();
    let all = q::VariationScope::AllVariations;
    let main = q::VariationScope::Mainline;
    for target in &targets {
        let exact = q::ExactPosition::from_board(&target.board);
        let mut coverage = serde_json::Map::new();
        for arm in &arms {
            coverage.insert(
                arm.name.into(),
                json!(arm
                    .db
                    .read(&c, |s| s.extended_covers_position(&exact))
                    .unwrap()),
            );
        }
        target_report.push(json!({"label":target.label,"fen":target.board.to_fen(),"ply":target.ply,"source_id":target.id.0,
            "games":target.games,"coverage":coverage}));
        let qy = exact_q(&target.board, all, 1, u16::MAX);
        workloads.push(compare(&arms, &format!("page/{}", target.label), 5, |db| {
            page_digest(db, &qy, &req, &c)
        }));
        let wq = qy.clone().with_projection(q::Projection::AllWitnesses);
        workloads.push(compare(
            &arms,
            &format!("witness/{}", target.label),
            5,
            |db| witness_batch_digest(db, std::slice::from_ref(&wq), &c),
        ));
    }
    let e4 = &targets[1];
    let e4_target = q::ExactPosition::from_board(&e4.board);
    let eq = exact_q(&e4.board, all, 1, u16::MAX);
    let finite = exact_q(&e4.board, main, 1, 2);
    let wfinite = finite.clone().with_projection(q::Projection::AllWitnesses);
    workloads.push(compare(&arms, "page/e4-finite", 5, |db| {
        page_digest(db, &finite, &req, &c)
    }));
    workloads.push(compare(&arms, "witness/e4-finite", 5, |db| {
        witness_batch_digest(db, std::slice::from_ref(&wfinite), &c)
    }));
    workloads.push(compare(&arms, "long-page/e4-5x1000", 5, |db| {
        long_page(db, &eq, &c)
    }));
    workloads.push(compare(&arms, "record-witness/e4-32", 5, |db| {
        per_record(db, e4, n, &c)
    }));
    if let Some(t) = targets.iter().find(|t| t.ply >= 12 && t.games > 1) {
        workloads.push(compare(&arms, "record-witness/heldout-32", 5, |db| {
            per_record(db, t, n, &c)
        }));
    }

    let oq = q::Query::new(q::Expr::True).with_sort(q::Sort::StrongestDescending);
    let oq_req = q::PageRequest::new(25).unwrap().with_total();
    workloads.push(compare(&arms, "opening/e4-ordinary", 5, |db| {
        opening_digest(db, &oq, &e4_target, &oq_req, false, &c)
    }));
    workloads.push(compare(&arms, "opening/e4-prepared-inclusive", 5, |db| {
        opening_digest(db, &oq, &e4_target, &oq_req, true, &c)
    }));
    let expr = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: TextMatch::Exact,
        value: event.clone(),
    }));
    let filtered = q::Query::new(expr.clone().and(eq.expression().clone()));
    workloads.push(compare(&arms, "page/combined-event-exact", 5, |db| {
        page_digest(db, &filtered, &req, &c)
    }));
    workloads.push(prepared_repeat(&arms, &oq, &e4_target, &oq_req, &c));
    let root_target = q::ExactPosition::from_board(&targets[0].board);
    workloads.push(compare(&arms, "opening/root-ordinary", 5, |db| {
        opening_digest(db, &oq, &root_target, &oq_req, false, &c)
    }));
    // Material-only is a deliberate fallback guard, not occurrence coverage.
    let mut mat = MaterialCondition::default();
    mat.white.queens = Some(Count::exactly(3));
    let mq = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Material(mat)),
            q::Window::new(1, u16::MAX, 1, MoveNumbering::Relative, all).unwrap(),
        )
        .unwrap(),
    )));
    workloads.push(compare(&arms, "page/material-three-queens", 1, |db| {
        page_digest(db, &mq, &req, &c)
    }));

    let logical = logical_digest(&src, &c);
    let profiles: Vec<_> = arms
        .iter()
        .map(|a| {
            json!({"name":a.name,"bytes":a.compacted_bytes,
        "ready_verified_ns":a.ready_verified_ns,"covered":a.covered})
        })
        .collect();
    let records = src
        .read(&c, |s| {
            (0..8u64)
                .map(|i| s.record(GameId(1 + (i * 997) % n)))
                .collect::<Result<Vec<_>>>()
        })
        .unwrap();
    let mut edits = vec![];
    for a in arms {
        let r = edit_probe(a, opts, &records, e4, &c);
        assert_eq!(r["logical_sha256"].as_str().unwrap(), logical);
        edits.push(r);
    }
    println!(
        "{}",
        json!({"records":n,"logical_sha256":logical,"profiles":profiles,"targets":target_report,"workloads":workloads,
        "edits":edits,"process_hwm_kib":proc_hwm_kib(),"scratch_bytes":dir_bytes(dir),
        "scope":"Public real-derived fixture; research caps 128/1024, unchanged production codec/fallback. Compact first observations only, other arms 5 rotating repeats except material guard. First observed is not OS cold cache."})
    );
}
