//! Direct native ChessBase logical records, with explicit projection coverage.
//! The separate mainline-only research stream is intentionally lossy.
use crate::*;
use cbvault::bridge::{for_each_game, Database, GameRef, GameSink};
use std::path::Path;

pub struct NativeMainline<'a> {
    pub source_record: GameId,
    pub white: &'a str,
    pub black: &'a str,
    pub event: &'a str,
    pub site: &'a str,
    pub setup_fen: Option<&'a str>,
    pub moves: &'a [MoveWord],
    pub keys: &'a [u64],
}
#[derive(Debug, Clone, Copy)]
pub struct NativeStreamReport {
    pub games: u64,
    pub plies: u64,
    pub skipped_non_games: u64,
}
struct Sink<'a, F> {
    cancel: &'a Cancel,
    keys: bool,
    visit: F,
    error: Option<Error>,
}
impl<F: for<'g> FnMut(NativeMainline<'g>) -> Result<()>> GameSink for Sink<'_, F> {
    fn wants_keys(&self) -> bool {
        self.keys
    }
    fn cancelled(&self) -> bool {
        self.error.is_some() || self.cancel.check().is_err()
    }
    fn game(&mut self, g: GameRef<'_>) {
        if self.cancelled() {
            return;
        }
        if let Err(e) = (self.visit)(NativeMainline {
            source_record: GameId(u64::from(g.id)),
            white: g.white,
            black: g.black,
            event: g.event,
            site: g.site,
            setup_fen: g.start_fen,
            moves: g.moves,
            keys: g.keys,
        }) {
            self.error = Some(e);
        }
    }
    fn failed(&mut self, id: u32, error: &cbvault::bridge::Error) {
        if self.error.is_none() {
            self.error = Some(Error::Corrupt(format!("native record {id}: {error}")));
        }
    }
}
/// Borrowed direct moves2 stream, with optional incremental Polyglot keys.
/// The caller must keep the native source immutable while reading it.
pub fn stream_mainlines(
    path: &Path,
    keys: bool,
    cancel: &Cancel,
    visit: impl for<'g> FnMut(NativeMainline<'g>) -> Result<()>,
) -> Result<NativeStreamReport> {
    cancel.check()?;
    let db = Database::open(path).map_err(|e| Error::Io(e.to_string()))?;
    let mut sink = Sink {
        cancel,
        keys,
        visit,
        error: None,
    };
    let stats = for_each_game(&db, &mut sink).map_err(|e| Error::Corrupt(e.to_string()))?;
    if let Some(error) = sink.error {
        return Err(error);
    }
    cancel.check()?;
    if !stats.complete || stats.failures != 0 {
        return Err(Error::Corrupt("incomplete native stream".into()));
    }
    Ok(NativeStreamReport {
        games: stats.games,
        plies: stats.plies,
        skipped_non_games: stats.skipped,
    })
}

/// Canonical metadata available from the same native record, without a second
/// open or header lookup. Format-specific result/eco codes are not preserved
/// by the mainline projection.
#[derive(Clone, Debug)]
struct NativeMetadata {
    pub date: PartialDate,
    pub white_elo: Fact<u32>,
    pub black_elo: Fact<u32>,
    pub result: Fact<Score>,
    pub eco: Option<String>,
    pub round: Option<String>,
}
fn metadata(h: cbvault::bridge::GameHeaderRef<'_>) -> NativeMetadata {
    let d = h.played_date();
    let (white, black) = h.elo();
    let rating = |x: i32| match u32::try_from(x) {
        Ok(0) => Fact::Missing,
        Ok(n) => Fact::Value(n),
        Err(_) => Fact::Undecodable,
    };
    let (round, sub) = h.round();
    NativeMetadata {
        date: PartialDate {
            year: d.year(),
            month: (1..=12).contains(&d.month()).then_some(d.month()),
            day: (1..=31).contains(&d.day()).then_some(d.day()),
        },
        white_elo: rating(white),
        black_elo: rating(black),
        result: match h.result().field() {
            0 | 4 => Fact::Value(Score::BlackWin),
            1 | 5 => Fact::Value(Score::Draw),
            2 | 6 => Fact::Value(Score::WhiteWin),
            3 => Fact::Missing,
            7 => Fact::Value(Score::BothLost),
            _ => Fact::Undecodable,
        },
        eco: h.eco().pgn(),
        round: (round > 0).then(|| {
            if sub > 0 {
                format!("{round}.{sub}")
            } else {
                round.to_string()
            }
        }),
    }
}

/// Construct the explicitly lossy mainline-v1 logical projection.
/// The caller assigns a canonical ordinal, and retains source_record
/// separately. Empty native names map to unknown.
fn project_game(g: &GameRef<'_>, id: GameId) -> Result<Game> {
    let e = |s: &str| Entity {
        id: None,
        name: (!s.is_empty()).then(|| s.to_owned()),
    };
    let start = if let Some(fen) = g.start_fen {
        let b = plybyte_core::fen_with_variant(fen, g.start_chess960)?;
        Start::Board96(
            b.to_board96()
                .map_err(|e| Error::Invalid(e.to_string()))?
                .to_vec(),
        )
    } else {
        Start::Standard
    };
    let m = metadata(g.header);
    let header = Header {
        id,
        white: e(g.white),
        black: e(g.black),
        event: e(g.event),
        site: e(g.site),
        date: m.date,
        white_elo: m.white_elo,
        black_elo: m.black_elo,
        result: m.result,
        eco: m.eco,
        round: m.round,
        tags: Default::default(),
        mainline_plies: u32::try_from(g.moves.len())
            .map_err(|_| Error::Invalid("ply overflow".into()))?,
    };
    crate::projection::mainline_game(header, start, g.moves)
}

/// Normalized owned mainline records for comparable experiments. Source slot
/// identity is separate from the one-based canonical game ordinal.
pub fn stream_projected_games(
    path: &Path,
    cancel: &Cancel,
    mut visit: impl FnMut(GameId, Game) -> Result<()>,
) -> Result<NativeStreamReport> {
    struct Projected<'a, F> {
        cancel: &'a Cancel,
        visit: &'a mut F,
        count: u64,
        error: Option<Error>,
    }
    impl<F: FnMut(GameId, Game) -> Result<()>> GameSink for Projected<'_, F> {
        fn cancelled(&self) -> bool {
            self.error.is_some() || self.cancel.check().is_err()
        }
        fn game(&mut self, g: GameRef<'_>) {
            if self.cancelled() {
                return;
            }
            self.count += 1;
            let result = project_game(&g, GameId(self.count))
                .and_then(|game| (self.visit)(GameId(u64::from(g.id)), game));
            if let Err(e) = result {
                self.error = Some(e);
            }
        }
        fn failed(&mut self, id: u32, error: &cbvault::bridge::Error) {
            if self.error.is_none() {
                self.error = Some(Error::Corrupt(format!("native record {id}: {error}")));
            }
        }
    }
    cancel.check()?;
    let db = Database::open(path).map_err(|e| Error::Io(e.to_string()))?;
    let mut sink = Projected {
        cancel,
        visit: &mut visit,
        count: 0,
        error: None,
    };
    let stats = for_each_game(&db, &mut sink).map_err(|e| Error::Corrupt(e.to_string()))?;
    if let Some(e) = sink.error {
        return Err(e);
    }
    cancel.check()?;
    if !stats.complete || stats.failures != 0 || stats.games != sink.count {
        return Err(Error::Corrupt("incomplete projected native stream".into()));
    }
    Ok(NativeStreamReport {
        games: stats.games,
        plies: stats.plies,
        skipped_non_games: stats.skipped,
    })
}

// The source library owns native decoding and coverage; no destination adapter.
pub use cbvault::logical::{
    record_kind, stream_playable_records, NativeCatalogue, NativeCoverage, NativeRecord,
    NativeRecordReader,
};
