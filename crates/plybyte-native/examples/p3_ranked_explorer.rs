//! Independently generated P7-shaped numeric explorer workloads.
//! Build once, open read-only under all three exact revisions.
use chessdb::query as q;
use gigachess::{Board, Move};
use plybyte_core::*;
use plybyte_index::Source;
use plybyte_native::unified_api::{IndexOptions, Mutation, Pinned, UnifiedLab};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, Instant},
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type RankedRow = (u64, u32, Option<u16>);
const MAP: usize = 8 * 1024 * 1024 * 1024;

fn templates() -> Any<Vec<Game>> {
    let c = Cancel::default();
    let mut games = Vec::new();
    pgn::read_pgn(
        br#"[Event "Generated"]
[Result "*"]

1. e4 e5 2. Nf3 Nc6 *

[Event "Generated"]
[Result "*"]

1. d4 d5 2. c4 e6 *

[Event "Generated"]
[Result "*"]

1. c4 e5 2. Nc3 Nf6 *

[Event "Generated"]
[Result "*"]

1. Nf3 d5 2. g3 c5 *
"#
        .as_slice(),
        &c,
        |g| {
            games.push(g);
            Ok(())
        },
    )?;
    assert_eq!(games.len(), 4);
    Ok(games)
}
fn facts(i: u64) -> (u16, u16, u16) {
    let j = i / 4;
    let year = 2000 + (j % 25) as u16;
    let group = j / 25;
    let member = group % 40 <= 18 || matches!(group % 40, 24 | 32);
    let (w, b) = if year == 2024 && group.is_multiple_of(8) {
        (2220, 2230)
    } else if member {
        let a = 2000 + (group % 201) as u16;
        let b = 2450 + (group % 151) as u16;
        if group.is_multiple_of(2) {
            (a, b)
        } else {
            (b, a)
        }
    } else {
        (1800 + (group % 150) as u16, 2450 + (group % 151) as u16)
    };
    (year, w, b)
}
fn create(path: &Path, n: u64, preset: &str) -> Any<()> {
    let options = match preset {
        "reference" => IndexOptions::REFERENCE,
        "personal" => IndexOptions::PERSONAL,
        _ => return Err("preset".into()),
    };
    let db = UnifiedLab::open_configured(
        path,
        Some(([73; 16], options)),
        false,
        MAP,
        Duration::from_secs(1800),
    )?;
    let c = Cancel::default();
    let games = templates()?;
    let start = Instant::now();
    let mut snapshot = db.read(|s, _| Ok(s.id()))?;
    for base in (0..n).step_by(128) {
        let mut changes = Vec::new();
        for i in base..n.min(base + 128) {
            let mut g = games[(i % 4) as usize].clone();
            let (year, w, b) = facts(i);
            g.header.date.year = year;
            g.header.white_elo = Some(w);
            g.header.black_elo = Some(b);
            g.header.white.name = Some(format!("Player {}", i % 431));
            g.header.black.name = Some(format!("Player {}", (i + 17) % 431));
            changes.push(Mutation::Insert(g));
        }
        let (sid, ids) = db.apply(snapshot, changes, &c)?;
        assert_eq!(ids[0].0, base + 1);
        snapshot = sid;
    }
    let bytes = db.read(|s, _| s.physical_table_bytes())?;
    db.close();
    println!(
        "{}",
        json!({"records":n,"preset":preset,"build_ns":start.elapsed().as_nanos() as u64,"table_bytes":bytes})
    );
    Ok(())
}
fn number(field: q::NumberField, min: u32, max: Option<u32>) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
        field,
        min: Some(min),
        max,
    }))
}
fn query(case: &str) -> q::Query {
    use q::NumberField as F;
    let mut f = number(F::MainlinePlies, 1, None);
    match case {
        "either" => {
            f = f
                .and(number(F::WhiteElo, 2000, Some(2400)).or(number(
                    F::BlackElo,
                    2000,
                    Some(2400),
                )))
                .and(number(F::Year, 2020, None));
        }
        "both" => {
            f = f
                .and(number(F::WhiteElo, 2200, Some(2250)))
                .and(number(F::BlackElo, 2200, Some(2250)))
                .and(number(F::Year, 2024, None));
        }
        "root" | "e4" => {}
        "or-control" => {
            f = f.and(number(F::Year, 2024, None).or(number(F::WhiteElo, 2500, None)));
        }
        "not-control" => {
            f = f.and(number(F::Year, 2024, None).negate());
        }
        _ => panic!("unknown case"),
    }
    q::Query::new(f).with_sort(q::Sort::StrongestDescending)
}
fn expected(n: u64, case: &str, offset: usize, limit: usize) -> Any<(u64, Vec<RankedRow>)> {
    let games = templates()?;
    let mut rows = Vec::new();
    for i in 0..n {
        if case != "root" && i % 4 != 0 {
            continue;
        }
        let (year, w, b) = facts(i);
        let yes = match case {
            "either" => year >= 2020 && ((2000..=2400).contains(&w) || (2000..=2400).contains(&b)),
            "both" => year >= 2024 && (2200..=2250).contains(&w) && (2200..=2250).contains(&b),
            "or-control" => year >= 2024 || w >= 2500,
            "not-control" => year < 2024,
            _ => true,
        };
        if yes {
            let ply = u32::from(case != "root");
            let word = games[(i % 4) as usize].line.moves[ply as usize].word;
            rows.push((
                std::cmp::Reverse(u32::from(w) + u32::from(b)),
                std::cmp::Reverse(w.max(b)),
                i + 1,
                ply,
                Some(word),
            ));
        }
    }
    rows.sort_unstable();
    Ok((
        rows.len() as u64,
        rows.into_iter()
            .skip(offset)
            .take(limit)
            .map(|(_, _, id, ply, next)| (id, ply, next))
            .collect(),
    ))
}
// P3_ARM_START: the CI driver substitutes only this adapter for the two
// historical revisions. The old df341fb combined executor inherently
// computes aggregate statistics even when the caller consumes rows.
fn call(
    s: &Pinned<'_>,
    c: &Cancel,
    q: &q::Query,
    t: &q::ExactPosition,
    r: &q::PageRequest,
    mode: &str,
    profile: bool,
) -> Result<(q::ExplorerPage, Value)> {
    let (page, indexed, examined, d) = s.shared_opening_output_profile(
        q,
        t,
        r,
        c,
        true,
        q::ExplorerOutput::Rows,
        mode != "control",
        profile,
    )?;
    Ok((
        page,
        json!({"indexed":indexed,"examined":examined,"candidate_rows":d.candidate_rows,"candidate_count":d.candidate_count,"metadata_matches":d.metadata_matches,"posting_hits":d.posting_hits,"move_records":d.move_records,"replayed_positions":d.replayed_positions,"candidate_ns":d.candidate_ns,"facts_ns":d.facts_ns,"header_filter_ns":d.header_filter_ns,"move_read_ns":d.move_read_ns,"replay_ns":d.replay_ns,"rank_ns":d.rank_ns,"scan_wall_ns":d.scan_wall_ns,"wall_ns":d.wall_ns}),
    ))
}
// P3_ARM_END
fn bench(path: &Path, n: u64, case: &str, view: &str, mode: &str) -> Any<()> {
    let db = UnifiedLab::open_configured(path, None, true, MAP, Duration::from_secs(1800))?;
    let q = query(case);
    let mut b = Board::startpos();
    if case != "root" {
        b.play_checkered(Move::from_word(templates()?[0].line.moves[0].word))
            .unwrap();
    }
    let target = q::ExactPosition::from_board(&b);
    if view == "full" {
        use sha2::{Digest, Sha256};
        let (total, expected) = expected(n, case, 0, n as usize)?;
        let mut request = q::PageRequest::new(1000)?.with_total();
        let mut rows = Vec::new();
        loop {
            let p = db.read(|s, c| Ok(call(s, c, &q, &target, &request, mode, false)?.0))?;
            if rows.is_empty() {
                assert_eq!(p.page.exact_total, Some(total));
            }
            rows.extend(p.rows.iter().map(|r| (r.id.0, r.ply, r.next)));
            if let Some(next) = p.page.next {
                request = q::PageRequest::new(1000)?.after(next);
            } else {
                break;
            }
        }
        assert_eq!(rows, expected);
        let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&rows)?));
        let result = json!({"rows":rows.len(),"sha256":digest,"case":case,"view":view,"mode":mode});
        db.close();
        println!("{result}");
        return Ok(());
    }
    let request = q::PageRequest::new(10)?;
    let req = if view == "counted" {
        request.clone().with_total()
    } else if view == "next" {
        let p = db.read(|s, c| Ok(call(s, c, &q, &target, &request, mode, false)?.0))?;
        request.after(p.page.next.expect("first cursor"))
    } else {
        request
    };
    let expected = expected(n, case, if view == "next" { 10 } else { 0 }, 10)?;
    if n == 100_000 && matches!(case, "root" | "e4" | "either" | "both") {
        assert_eq!(
            expected.0,
            match case {
                "root" => 100000,
                "e4" => 25000,
                "either" => 2625,
                _ => 125,
            }
        );
    }
    let verify = |p: &q::ExplorerPage| {
        let rows = p
            .rows
            .iter()
            .map(|r| (r.id.0, r.ply, r.next))
            .collect::<Vec<_>>();
        assert_eq!(rows, expected.1);
        assert_eq!(
            p.page.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
            expected.1.iter().map(|x| x.0).collect::<Vec<_>>()
        );
        if view == "counted" {
            assert_eq!(p.page.exact_total, Some(expected.0));
        }
        assert_eq!(
            p.page.next.is_some(),
            expected.0 > (if view == "next" { 20 } else { 10 })
        );
    };
    let p = db.read(|s, c| Ok(call(s, c, &q, &target, &req, mode, false)?.0))?;
    verify(&p);
    // Each process contributes a fixed block of repeated native calls.
    // Keep raw latency samples and the first call, not just the median.
    let repeats: usize = std::env::var("PLYBYTE_BENCH_REPEATS")
        .ok()
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(1);
    if !(1..=100).contains(&repeats) {
        return Err("invalid repeat count".into());
    }
    let mut timings = Vec::with_capacity(repeats);
    let mut p = p;
    for _ in 0..repeats {
        let start = Instant::now();
        p = db.read(|s, c| Ok(call(s, c, &q, &target, &req, mode, false)?.0))?;
        timings.push(start.elapsed().as_nanos() as u64);
        verify(&p);
    }
    let mut ordered = timings.clone();
    ordered.sort_unstable();
    let ns = ordered[ordered.len() / 2];
    let (profile, d) = db.read(|s, c| call(s, c, &q, &target, &req, mode, true))?;
    verify(&profile);
    let snapshot = json!([p.snapshot.source, p.snapshot.generation]);
    let result = json!({"rows":expected.1,"total":if view=="counted"{Some(expected.0)}else{None},"next":p.page.next.is_some(),"snapshot":snapshot});
    db.close();
    println!(
        "{}",
        json!({"ns":ns,"timings_ns":timings,"case":case,"view":view,"mode":mode,"identity":result,"full_membership_count":expected.0,"diagnostics":d})
    );
    Ok(())
}
fn main() -> Any<()> {
    let a: Vec<_> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("create") => create(Path::new(&a[2]), a[3].parse()?, &a[4]),
        Some("bench") => bench(Path::new(&a[2]), a[3].parse()?, &a[4], &a[5], &a[6]),
        _ => Err("create|bench".into()),
    }
}
