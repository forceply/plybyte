//! Public native explorer projection experiment, no application dependency.
use plybyte::*;
use sha2::{Digest, Sha256};
use std::{cmp::Reverse, collections::BTreeMap, path::Path, time::Instant};
type HitKey = (GameId, u32, Option<MoveWord>);
type RankKey = (u32, u16, String, Reverse<GameId>);
type MoveStats = (u64, u64, u64, u64, u64, u64, u64, u64);
#[derive(Default)]
struct Accumulator {
    hash: Sha256,
    matches: u64,
    stats: BTreeMap<Option<MoveWord>, MoveStats>,
    ranked: BTreeMap<RankKey, HitKey>,
}
#[derive(PartialEq, Eq)]
struct ResultSet {
    digest: [u8; 32],
    matches: u64,
    stats: BTreeMap<Option<MoveWord>, MoveStats>,
    ranked: Vec<(HitKey, Header)>,
}
impl Accumulator {
    fn push(&mut self, h: &RecordHeaderProjection, ply: u32, next: Option<MoveWord>) {
        let key = (h.id, ply, next);
        self.matches += 1;
        self.hash.update(h.id.0.to_le_bytes());
        self.hash.update(ply.to_le_bytes());
        self.hash.update([u8::from(next.is_some())]);
        self.hash.update(next.unwrap_or_default().to_le_bytes());
        let s = self.stats.entry(next).or_default();
        s.0 += 1;
        match h.result {
            GameResult::WhiteWin => s.1 += 1,
            GameResult::BlackWin => s.2 += 1,
            GameResult::Draw => s.3 += 1,
            _ => {}
        }
        if let Some(n) = h.white_elo.filter(|n| *n > 0) {
            s.4 += u64::from(n);
            s.5 += 1;
        }
        if let Some(n) = h.black_elo.filter(|n| *n > 0) {
            s.6 += u64::from(n);
            s.7 += 1;
        }
        let avg = match (h.white_elo, h.black_elo) {
            (Some(w), Some(b)) => (u32::from(w) + u32::from(b)) / 2,
            (Some(v), None) | (None, Some(v)) => u32::from(v),
            (None, None) => 0,
        };
        let date = format!(
            "{}.{}.{}",
            h.date
                .year
                .map(|v| format!("{v:04}"))
                .unwrap_or_else(|| "????".into()),
            h.date
                .month
                .map(|v| format!("{v:02}"))
                .unwrap_or_else(|| "??".into()),
            h.date
                .day
                .map(|v| format!("{v:02}"))
                .unwrap_or_else(|| "??".into())
        );
        let rank = (
            avg,
            h.white_elo.unwrap_or(0).max(h.black_elo.unwrap_or(0)),
            date,
            Reverse(h.id),
        );
        if self.ranked.len() < 50
            || self
                .ranked
                .first_key_value()
                .is_some_and(|(k, _)| rank > *k)
        {
            self.ranked.insert(rank, key);
            if self.ranked.len() > 50 {
                self.ranked.pop_first();
            }
        }
    }
}
fn project(h: &Header, kind: records::RecordKind) -> RecordHeaderProjection {
    RecordHeaderProjection {
        id: h.id,
        kind,
        mainline_plies: h.mainline_plies,
        date: h.date.clone(),
        white_elo: h.white_elo,
        black_elo: h.black_elo,
        result: h.result,
    }
}
fn eligible(h: &RecordHeaderProjection, filtered: bool) -> bool {
    h.kind == records::RecordKind::Game
        && h.mainline_plies > 0
        && (!filtered
            || (h.date.year.is_some_and(|n| n >= 2020)
                && [h.white_elo, h.black_elo]
                    .into_iter()
                    .flatten()
                    .any(|n| n >= 2000)))
}
fn run(
    s: &ReadSnapshot<'_>,
    matcher: &MainlineMatcher,
    filtered: bool,
    projected: bool,
) -> Result<ResultSet> {
    let mut out = Accumulator::default();
    let mut visit = |h: RecordHeaderProjection| -> Result<()> {
        if eligible(&h, filtered) {
            if let Some((ply, next)) = s.first_mainline_occurrence(h.id, matcher)? {
                out.push(&h, ply, next);
            }
        }
        Ok(())
    };
    if projected {
        s.visit_record_headers(&mut visit)?
    } else {
        s.visit(|r| visit(project(&r.game.header, r.attributes.kind)))?
    }
    // Fetch full headers only for the final ranked output.
    let ranked = out
        .ranked
        .into_iter()
        .rev()
        .map(|(_, key)| Ok((key, s.header(key.0)?)))
        .collect::<Result<Vec<_>>>()?;
    Ok(ResultSet {
        digest: out.hash.finalize().into(),
        matches: out.matches,
        stats: out.stats,
        ranked,
    })
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("database path")?;
    let db = NativeDatabase::open_read_only(Path::new(&path), NativeOptions::default())?;
    let c = Cancel::default();
    let mut reports = vec![];
    for (name, target) in [
        ("root", Start::Standard),
        (
            "e4",
            Start::Fen {
                fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
                chess960: false,
            },
        ),
    ] {
        let matcher = MainlineMatcher::new(&target)?;
        for filtered in [false, true] {
            let expected = db.read(&c, |s| run(s, &matcher, filtered, false))?;
            let mut owned = vec![];
            let mut projected = vec![];
            for i in 0..4 {
                for arm in [i % 2, 1 - i % 2] {
                    let t = Instant::now();
                    let got = db.read(&c, |s| run(s, &matcher, filtered, arm == 1))?;
                    let ns = t.elapsed().as_nanos() as u64;
                    assert!(got == expected);
                    if arm == 0 {
                        owned.push(ns)
                    } else {
                        projected.push(ns)
                    }
                }
            }
            let median = |samples: &[u64]| {
                let mut v = samples.to_vec();
                v.sort_unstable();
                (v[1] as f64 + v[2] as f64) / 2e6
            };
            let digest = format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&(
                    &expected.digest,
                    expected.stats.iter().collect::<Vec<_>>(),
                    &expected.ranked
                ))?)
            );
            reports.push(serde_json::json!({"position":name,"filtered":filtered,"matches":expected.matches,
                "owned_samples_ns":owned,"projected_samples_ns":projected,"owned_ms":median(&owned),"projected_ms":median(&projected),"digest":digest}));
        }
    }
    println!(
        "{}",
        serde_json::json!({"snapshot":db.snapshot_id()?,"count":db.read(&c,|s|s.count())?,"samples":reports})
    );
    db.close();
    Ok(())
}
