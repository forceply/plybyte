//! Explicitly lossy mainline projection for public CBVault inputs.
//! Does not claim lossless Game import: variations and annotations are not read.
use crate::{Cancel, Error, GameId, MoveWord, Result};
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
