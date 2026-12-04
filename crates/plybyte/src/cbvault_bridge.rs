//! Explicitly lossy mainline projection for public CBVault inputs.
//! Does not claim lossless Game import: variations and annotations are not read.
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
    pub white_elo: Option<u16>,
    pub black_elo: Option<u16>,
    pub result: GameResult,
    pub eco: Option<String>,
    pub round: Option<String>,
}
fn metadata(h: cbvault::bridge::GameHeaderRef<'_>) -> NativeMetadata {
    let d = h.played_date();
    let (white, black) = h.elo();
    let rating = |x: i32| u16::try_from(x).ok().filter(|&x| x > 0);
    let (round, sub) = h.round();
    NativeMetadata {
        date: PartialDate {
            year: (d.year() != 0).then_some(d.year()),
            month: (1..=12).contains(&d.month()).then_some(d.month()),
            day: (1..=31).contains(&d.day()).then_some(d.day()),
        },
        white_elo: rating(white),
        black_elo: rating(black),
        result: match h.result().field() {
            0 | 4 => GameResult::BlackWin,
            1 | 5 => GameResult::Draw,
            2 | 6 => GameResult::WhiteWin,
            3 => GameResult::Unfinished,
            _ => GameResult::Unknown,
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
        let b = gigachess::fen::parse_fen(fen).map_err(|e| Error::Invalid(e.to_string()))?;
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

/// Annotation-aware normalized native import via CBVault's annotated PGN
/// exporter and the shared GigaChess PGN reader. This is a compatibility
/// path, not the direct moves2 performance path or a lossless native codec.
/// Only annotations expressible by CBVault's PGN export are covered.
/// Native record IDs remain separate from canonical ordinals.
pub fn stream_annotated_pgn_projection(
    path: &Path,
    cancel: &Cancel,
    mut visit: impl FnMut(GameId, Game) -> Result<()>,
) -> Result<NativeStreamReport> {
    use cbvault::bridge::GameBuf;
    use cbvault::pgn::PgnOptions;
    struct Annotated<'a, F> {
        db: &'a Database,
        cancel: &'a Cancel,
        visit: &'a mut F,
        buf: GameBuf,
        count: u64,
        error: Option<Error>,
    }
    impl<F: FnMut(GameId, Game) -> Result<()>> GameSink for Annotated<'_, F> {
        fn cancelled(&self) -> bool {
            self.error.is_some() || self.cancel.check().is_err()
        }
        fn failed(&mut self, id: u32, error: &cbvault::bridge::Error) {
            if self.error.is_none() {
                self.error = Some(Error::Corrupt(format!("native record {id}: {error}")));
            }
        }
        fn game(&mut self, g: GameRef<'_>) {
            if self.cancelled() {
                return;
            }
            let result = (|| -> Result<()> {
                let text = self
                    .db
                    .game_pgn_with_options(
                        g.id,
                        &mut self.buf,
                        true,
                        PgnOptions { gui_tags: false },
                    )
                    .map_err(|e| Error::Corrupt(e.to_string()))?;
                let mut parsed = None;
                let count = pgn::read_pgn(text.as_bytes(), self.cancel, |game| {
                    if parsed.replace(game).is_some() {
                        return Err(Error::Corrupt(
                            "multiple PGN games per native record".into(),
                        ));
                    }
                    Ok(())
                })?;
                let mut game =
                    parsed.ok_or_else(|| Error::Corrupt("missing exported PGN game".into()))?;
                if count != 1
                    || game
                        .line
                        .moves
                        .iter()
                        .map(|n| n.word)
                        .ne(g.moves.iter().copied())
                {
                    return Err(Error::Corrupt(
                        "annotated PGN mainline differs from direct native moves2".into(),
                    ));
                }
                let direct = project_game(&g, GameId(self.count + 1))?;
                if game
                    .start
                    .board()?
                    .to_board96()
                    .map_err(|e| Error::Corrupt(e.to_string()))?
                    != direct
                        .start
                        .board()?
                        .to_board96()
                        .map_err(|e| Error::Corrupt(e.to_string()))?
                {
                    return Err(Error::Corrupt(
                        "annotated PGN setup differs from direct native setup".into(),
                    ));
                }
                // Direct normalized metadata remains authoritative, while
                // additional PGN tags and full parsed move tree are retained.
                let tags = std::mem::take(&mut game.header.tags);
                game.header = direct.header;
                game.header.tags = tags;
                game.start = direct.start;
                projection::validate_game(&game, self.cancel)?;
                (self.visit)(GameId(u64::from(g.id)), game)?;
                self.count += 1;
                Ok(())
            })();
            if let Err(error) = result {
                self.error = Some(if error == Error::Cancelled {
                    error
                } else {
                    Error::Corrupt(format!("annotated native record {}: {error}", g.id))
                });
            }
        }
    }
    cancel.check()?;
    let db = Database::open(path).map_err(|e| Error::Io(e.to_string()))?;
    let mut sink = Annotated {
        db: &db,
        cancel,
        visit: &mut visit,
        buf: GameBuf::new(),
        count: 0,
        error: None,
    };
    let stats = for_each_game(&db, &mut sink).map_err(|e| Error::Corrupt(e.to_string()))?;
    if let Some(error) = sink.error {
        return Err(error);
    }
    cancel.check()?;
    if !stats.complete || stats.failures != 0 || stats.games != sink.count {
        return Err(Error::Corrupt("incomplete annotated native stream".into()));
    }
    Ok(NativeStreamReport {
        games: stats.games,
        plies: stats.plies,
        skipped_non_games: stats.skipped,
    })
}

/// Map native kinds explicitly. Deleted records have precedence over payload
/// type, and unknown kinds are never converted into live games.
pub fn record_kind(h: &cbvault::bridge::GameHeaderRef<'_>) -> records::RecordKind {
    use cbvault_format::game::RecordKind as Native;
    if h.is_deleted() {
        return records::RecordKind::Inactive;
    }
    match h.kind() {
        Native::Game => records::RecordKind::Game,
        Native::Analysis => records::RecordKind::Analysis,
        Native::Text => records::RecordKind::GuidingText,
        Native::Unknown(_) => records::RecordKind::NonPlayable,
    }
}

/// A typed, annotated compatibility reader for one native game or analysis.
/// Preserves exact physical slot identity and native metadata semantics while
/// validating annotated PGN against direct moves2. Non-PGN native annotation
/// payloads are not claimed losslessly represented by this logical projection.
pub fn read_playable_record(
    db: &Database,
    id: u32,
    cancel: &Cancel,
) -> Result<records::PlayableRecord> {
    use cbvault::bridge::GameBuf;
    use cbvault::pgn::PgnOptions;
    use cbvault_format::game::{Eco, Player};
    use records::*;
    cancel.check()?;
    let h = db
        .header_ref(id)
        .map_err(|e| Error::Corrupt(e.to_string()))?;
    let kind = record_kind(&h);
    if !matches!(kind, RecordKind::Game | RecordKind::Analysis) {
        return Err(Error::Invalid("native record is not playable".into()));
    }
    let meta = db.metadata(id).map_err(|e| Error::Corrupt(e.to_string()))?;
    let mut buf = GameBuf::new();
    let g = db
        .game_with(id, &mut buf, false)
        .map_err(|e| Error::Corrupt(e.to_string()))?;
    let source = (!g.source.is_empty()).then(|| g.source.to_owned());
    let annotator = (!g.annotator.is_empty()).then(|| g.annotator.to_owned());
    let direct = project_game(&g, GameId(u64::from(id)))?;
    let text = db
        .game_pgn_with_options(id, &mut buf, true, PgnOptions { gui_tags: false })
        .map_err(|e| Error::Corrupt(e.to_string()))?;
    let mut parsed = None;
    let count = pgn::read_pgn(text.as_bytes(), cancel, |game| {
        if parsed.replace(game).is_some() {
            return Err(Error::Corrupt("multiple PGN records".into()));
        }
        Ok(())
    })?;
    let mut game = parsed.ok_or_else(|| Error::Corrupt("missing playable PGN".into()))?;
    if count != 1
        || !game
            .line
            .moves
            .iter()
            .map(|n| n.word)
            .eq(direct.line.moves.iter().map(|n| n.word))
    {
        return Err(Error::Corrupt("typed record mainline mismatch".into()));
    }
    let board = game.start.board()?;
    if board
        .to_board96()
        .map_err(|e| Error::Corrupt(e.to_string()))?
        != direct
            .start
            .board()?
            .to_board96()
            .map_err(|e| Error::Corrupt(e.to_string()))?
    {
        return Err(Error::Corrupt("typed record start mismatch".into()));
    }
    let tags = std::mem::take(&mut game.header.tags);
    game.header = direct.header;
    game.header.tags = tags;
    game.start = direct.start;
    let parts = |p: &Player| NameParts {
        last: (!p.last.is_empty()).then(|| p.last.clone()),
        first: (!p.first.is_empty()).then(|| p.first.clone()),
    };
    let names = [
        meta.white.as_ref().map(&parts).unwrap_or_default(),
        meta.black.as_ref().map(&parts).unwrap_or_default(),
    ];
    let score = if meta.result.field() == 7 {
        Score::BothLost
    } else {
        game.header.result.into()
    };
    let positive = |x: i32| u32::try_from(x).ok().filter(|&n| n > 0);
    let attributes = RecordAttributes {
        kind,
        source_record: Some(GameId(u64::from(id))),
        source_game_id: meta.game_id,
        names,
        author: meta.author.as_ref().map(parts),
        annotator,
        source,
        score,
        native_result_code: Some(meta.result.field()),
        eco: match meta.eco {
            Eco::Code { code, sub } => Some((code, sub)),
            _ => None,
        },
        native_eco_code: Some(meta.eco.field()),
        chess960: board.is_chess960(),
        moves: u32::try_from(h.move_count()).ok(),
        round: positive(meta.round.0),
        subround: positive(meta.round.1),
        time_control_flags: if h.as_twocbh().is_some() {
            meta.tournament.as_ref().map(|t| t.event_type)
        } else {
            None
        },
    };
    attributes.validate_playable(&game)?;
    projection::validate_game(&game, cancel)?;
    Ok(PlayableRecord { game, attributes })
}

/// Visit eligible native slots without assigning dense IDs to holes, deleted
/// records or guiding texts. A caller that needs the full record catalogue
/// can separately use header_ref/record_kind for non-playable identities.
pub fn stream_playable_records(
    path: &Path,
    scope: records::RecordScope,
    cancel: &Cancel,
    mut visit: impl FnMut(records::PlayableRecord) -> Result<()>,
) -> Result<u64> {
    if scope == records::RecordScope::GuidingTexts {
        return Err(Error::Unsupported("guiding text has no playable body"));
    }
    let db = Database::open(path).map_err(|e| Error::Io(e.to_string()))?;
    let mut count = 0;
    for id in 1..=db.records() {
        cancel.check()?;
        let h = db
            .header_ref(id)
            .map_err(|e| Error::Corrupt(e.to_string()))?;
        if scope.accepts(record_kind(&h)) {
            visit(read_playable_record(&db, id, cancel)?)?;
            count += 1;
        }
    }
    Ok(count)
}
