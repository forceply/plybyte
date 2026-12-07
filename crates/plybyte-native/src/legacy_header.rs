//! Private physical result projection; not a public compatibility type.
use plybyte_core::{Entity, Fact, Game, GameId, Header, Line, PartialDate, Score, Start};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum LegacyResult {
    WhiteWin,
    BlackWin,
    Draw,
    Unfinished,
    Unknown,
}
impl LegacyResult {
    pub(crate) fn of(r: Fact<Score>) -> Self {
        match r {
            Fact::Value(Score::WhiteWin) => Self::WhiteWin,
            Fact::Value(Score::BlackWin) => Self::BlackWin,
            Fact::Value(Score::Draw) => Self::Draw,
            Fact::Value(Score::Unfinished) => Self::Unfinished,
            _ => Self::Unknown,
        }
    }
    pub(crate) fn fact(self) -> Fact<Score> {
        match self {
            Self::WhiteWin => Fact::Value(Score::WhiteWin),
            Self::BlackWin => Fact::Value(Score::BlackWin),
            Self::Draw => Fact::Value(Score::Draw),
            Self::Unfinished => Fact::Value(Score::Unfinished),
            Self::Unknown => Fact::Missing,
        }
    }
}
#[derive(Serialize, Deserialize)]
pub(crate) struct HeaderWire<E, S, T> {
    id: GameId,
    white: E,
    black: E,
    event: E,
    site: E,
    date: PartialDate,
    white_elo: Option<u16>,
    black_elo: Option<u16>,
    result: LegacyResult,
    eco: S,
    round: S,
    tags: T,
    mainline_plies: u32,
}
pub(crate) type OwnedHeader = HeaderWire<Entity, Option<String>, BTreeMap<String, String>>;
type HeaderRef<'a> = HeaderWire<&'a Entity, &'a Option<String>, &'a BTreeMap<String, String>>;
pub(crate) fn wire_header(h: &Header) -> HeaderRef<'_> {
    HeaderWire {
        id: h.id,
        white: &h.white,
        black: &h.black,
        event: &h.event,
        site: &h.site,
        date: h.date,
        white_elo: h.white_elo,
        black_elo: h.black_elo,
        result: LegacyResult::of(h.result),
        eco: &h.eco,
        round: &h.round,
        tags: &h.tags,
        mainline_plies: h.mainline_plies,
    }
}
impl OwnedHeader {
    pub(crate) fn logical(self) -> Header {
        Header {
            id: self.id,
            white: self.white,
            black: self.black,
            event: self.event,
            site: self.site,
            date: self.date,
            white_elo: self.white_elo,
            black_elo: self.black_elo,
            result: self.result.fact(),
            eco: self.eco,
            round: self.round,
            tags: self.tags,
            mainline_plies: self.mainline_plies,
        }
    }
}
pub(crate) fn wire_game(g: &Game) -> (HeaderRef<'_>, &Start, &Line) {
    (wire_header(&g.header), &g.start, &g.line)
}
#[cfg(test)]
pub(crate) type LegacyGame = (OwnedHeader, Start, Line);
