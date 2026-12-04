//! Experimental common metadata vocabulary, derived from CBVault 0.4.0
//! (MIT), with native metadata extensions outside this concrete query.
pub use crate::text::TextMatch;
use crate::{PositionQuery, ValidationError};
use gigachess::Board;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range {
    /// The inclusive lower bound; `None` is unbounded below.
    pub from: Option<i32>,
    /// The inclusive upper bound; `None` is unbounded above.
    pub to: Option<i32>,
}

impl Range {
    /// A range with both ends closed.
    pub fn new(from: i32, to: i32) -> Range {
        Range {
            from: Some(from),
            to: Some(to),
        }
    }

    /// A range unbounded above, which is what "at least `min`" means.
    pub fn at_least(min: i32) -> Range {
        Range {
            from: Some(min),
            to: None,
        }
    }

    /// A range unbounded below.
    pub fn at_most(max: i32) -> Range {
        Range {
            from: None,
            to: Some(max),
        }
    }

    /// Whether `value` is within the range.
    ///
    /// An inverted range — `from` above `to` — matches nothing rather than
    /// everything. Both bounds cannot be `None` in practice (that would be
    /// `Filter::All` in a slower form), and an unbounded value is tested against
    /// the bounds that exist.
    #[inline]
    pub fn contains(&self, value: i32) -> bool {
        if let Some(from) = self.from
            && value < from
        {
            return false;
        }
        if let Some(to) = self.to
            && value > to
        {
            return false;
        }
        self.from.is_some() || self.to.is_some()
    }
}

/// Which playable chess record kinds a query searches.
///
/// Deleted records are always excluded. Guiding texts are selected separately
/// via [`MetadataQuery::text_records`] and are never treated as playable chess
/// positions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordScope {
    /// Live game records only (`RecordKind::Game`). Default.
    #[default]
    Games,
    /// Live analysis / position-only records (`RecordKind::Analysis`).
    Analysis,
    /// Both live game and analysis records (`RecordKind::Game | RecordKind::Analysis`).
    GamesAndAnalysis,
}

/// The "Game data" page of ChessBase's search dialog.
///
/// Fields left at their default are not criteria. The defaults of the two
/// matching modes follow the dialog: names match from their start, the other
/// texts anywhere.
#[derive(Clone, Debug, Default)]
pub struct MetadataQuery {
    /// The "White" line: last name and forename.
    pub white: PlayerName,
    /// The "Black" line: last name and forename.
    pub black: PlayerName,
    /// "Ignore colours": the two lines may name either side.
    pub ignore_colours: bool,
    /// "Wins only": the player of the "White" line won the game. With
    /// `ignore_colours`, with whichever colour they had. Needs a "White" line.
    pub wins_only: bool,
    /// How the player names match.
    pub names_match: TextMatch,
    /// "Tournament": the title or the place.
    pub tournament: Option<String>,
    /// "Annotator".
    pub annotator: Option<String>,
    /// How the tournament, annotator and "any text" fields match.
    pub texts_match: TextsMatch,
    /// "Year": the date the game was played, from and to.
    pub date: DateRange,
    /// "ECO": from and to, sub-codes included.
    pub eco: Option<EcoRange>,
    /// "Moves": the number of moves of the main line, as the header stores it
    /// (the classic format caps it at 255).
    pub moves: Option<Range>,
    /// "Elo": the range and the mode it applies in.
    pub elo: Option<EloQuery>,
    /// "Difference": the gap between the two ratings.
    pub elo_difference: Option<EloDifference>,
    /// "Result": the boxes 1-0, 0-1, ½ and 0-0. None ticked is any result.
    pub results: ResultSet,
    /// "Result": the boxes Mate, Stalemate and Check, about the final position.
    /// None ticked is no criterion.
    pub endings: Endings,
    /// "Text": search the guiding texts instead of playable chess records.
    pub text_records: bool,
    /// Which playable chess record kinds to search (`Games`, `Analysis`, or
    /// `GamesAndAnalysis`). Cannot be combined with `text_records: true` when
    /// set to a non-default scope.
    pub record_scope: RecordScope,
    /// "Any text", with "Not".
    pub any_text: Option<AnyText>,
    /// "Time control".
    pub time_control: Option<TimeControl>,
    /// The "Position" page: a partial position of the main line.
    pub position: Option<PositionQuery>,
}

/// A player line of the dialog: last name, forename, or both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerName {
    /// The last name.
    pub last: String,
    /// The forename.
    pub first: String,
}

impl PlayerName {
    /// A line from `"Last, First"`, `"Last"` or `", First"`.
    pub fn parse(text: &str) -> PlayerName {
        match text.split_once(',') {
            Some((last, first)) => PlayerName {
                last: last.trim().to_owned(),
                first: first.trim().to_owned(),
            },
            None => PlayerName {
                last: text.trim().to_owned(),
                first: String::new(),
            },
        }
    }

    /// Whether the line is empty: then it is no criterion.
    pub fn is_blank(&self) -> bool {
        self.last.trim().is_empty() && self.first.trim().is_empty()
    }
}

/// How the free texts match: tournament, annotator and "any text".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextsMatch(pub TextMatch);

impl Default for TextsMatch {
    fn default() -> TextsMatch {
        TextsMatch(TextMatch::Contains)
    }
}

/// A date of the "Year" fields: a year, optionally a month, optionally a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartialDate {
    /// The year.
    pub year: u16,
    /// The month, 1-12.
    pub month: Option<u8>,
    /// The day, 1-31.
    pub day: Option<u8>,
}

impl PartialDate {
    /// The comparison key of the date as a lower bound: missing parts are the
    /// earliest.
    pub fn low(self) -> i32 {
        date_key(self.year, self.month.unwrap_or(0), self.day.unwrap_or(0))
    }

    /// The comparison key of the date as an upper bound: missing parts are the
    /// latest, so "to 2026.11" keeps all of November.
    pub fn high(self) -> i32 {
        date_key(self.year, self.month.unwrap_or(99), self.day.unwrap_or(99))
    }
}

/// `year`, `month` and `day` as one integer that sorts like the date.
pub fn date_key(year: u16, month: u8, day: u8) -> i32 {
    i32::from(year) * 10_000 + i32::from(month) * 100 + i32::from(day)
}

/// The "Year" fields: either end may be open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateRange {
    /// The earliest date.
    pub from: Option<PartialDate>,
    /// The latest date.
    pub to: Option<PartialDate>,
}

/// An ECO code of the dialog, with an optional sub-code: `B20` or `B20/03`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EcoCode {
    /// 0-499: A00-E99.
    pub code: u16,
    /// The sub-code; `None` is the first as a lower bound and the last as an
    /// upper bound.
    pub sub: Option<u8>,
}

/// The "ECO" fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EcoRange {
    /// The first code.
    pub from: EcoCode,
    /// The last code.
    pub to: EcoCode,
}

/// The mode of the "Elo" range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EloMode {
    /// At least one of the two ratings is in the range.
    #[default]
    One,
    /// Both ratings are in the range.
    Both,
    /// The average of the two ratings is in the range; both must be known.
    Average,
}

/// The "Elo" range and its mode. ChessBase's "None" mode is no `EloQuery`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EloQuery {
    /// The range.
    pub range: Range,
    /// How it applies to the two ratings.
    pub mode: EloMode,
}

/// The "Difference" field: the absolute gap between the two ratings, both of
/// which must be known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EloDifference {
    /// The gap is at most this.
    AtMost(i32),
    /// The gap is at least this.
    AtLeast(i32),
}

/// The result boxes 1-0, 0-1, ½ and 0-0. A forfeit counts with the result it
/// gave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultSet {
    /// 1-0.
    pub white_wins: bool,
    /// 0-1.
    pub black_wins: bool,
    /// ½-½.
    pub draw: bool,
    /// 0-0: both players lost.
    pub both_lost: bool,
}

impl ResultSet {
    /// Whether no box is ticked: then any result matches.
    pub fn is_any(&self) -> bool {
        !(self.white_wins || self.black_wins || self.draw || self.both_lost)
    }
}

/// The result boxes about the final position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Endings {
    /// The side to move is checkmated.
    pub mate: bool,
    /// The side to move is stalemated.
    pub stalemate: bool,
    /// The side to move is in check and has a move.
    pub check: bool,
}

impl Endings {
    /// Whether any box is ticked.
    pub fn is_set(&self) -> bool {
        self.mate || self.stalemate || self.check
    }

    /// Whether `ending` is one of the ticked boxes.
    pub fn accepts(&self, ending: Ending) -> bool {
        match ending {
            Ending::Mate => self.mate,
            Ending::Stalemate => self.stalemate,
            Ending::Check => self.check,
            Ending::Other => false,
        }
    }
}

/// The "Any text" field and its "Not" box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnyText {
    /// The text: matched against the players, the tournament (title and
    /// place), the annotator and the source.
    pub text: String,
    /// "Not": keep the games where the text appears nowhere.
    pub negate: bool,
}

/// The "Time control" choice, from the tournament's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeControl {
    /// Neither blitz, rapid nor correspondence.
    Classical,
    /// Rapid.
    Rapid,
    /// Blitz.
    Blitz,
    /// Correspondence.
    Correspondence,
}

/// How a game's main line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The side to move is checkmated.
    Mate,
    /// The side to move is stalemated.
    Stalemate,
    /// The side to move is in check and has a legal move.
    Check,
    /// None of the above.
    Other,
}

impl MetadataQuery {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let invalid = |why| Err(ValidationError::Invalid(why));
        if self.wins_only && self.white.is_blank() {
            return invalid("wins only needs a White player");
        }
        if let Some(position) = &self.position {
            position.validate()?;
        }
        if self
            .any_text
            .as_ref()
            .is_some_and(|a| a.text.trim().is_empty())
        {
            return invalid("any text must not be blank");
        }
        if self.text_records
            && (!self.white.is_blank()
                || !self.black.is_blank()
                || self.wins_only
                || self.tournament.is_some()
                || self.annotator.is_some()
                || self.eco.is_some()
                || self.moves.is_some()
                || self.elo.is_some()
                || self.elo_difference.is_some()
                || !self.results.is_any()
                || self.endings.is_set()
                || self.any_text.is_some()
                || self.time_control.is_some()
                || self.position.is_some()
                || self.record_scope != RecordScope::Games)
        {
            return invalid("guiding text supports date only");
        }
        for date in [self.date.from, self.date.to].into_iter().flatten() {
            if !date.valid() {
                return invalid("invalid calendar date");
            }
        }
        if self
            .date
            .from
            .zip(self.date.to)
            .is_some_and(|(a, b)| a.low() > b.high())
        {
            return invalid("reversed date range");
        }
        if let Some(r) = self.eco {
            let valid = |c: EcoCode| c.code <= 499 && c.sub.is_none_or(|s| s <= 127);
            if !valid(r.from)
                || !valid(r.to)
                || (r.from.code, r.from.sub.unwrap_or(0)) > (r.to.code, r.to.sub.unwrap_or(127))
            {
                return invalid("invalid ECO range");
            }
        }
        for r in [self.moves, self.elo.map(|e| e.range)]
            .into_iter()
            .flatten()
        {
            if r.from.is_some_and(|x| x < 0)
                || r.to.is_some_and(|x| x < 0)
                || r.from.zip(r.to).is_some_and(|(a, b)| a > b)
                || (r.from.is_none() && r.to.is_none())
            {
                return invalid("invalid numeric range");
            }
        }
        if self.elo_difference.is_some_and(|d| match d {
            EloDifference::AtMost(n) | EloDifference::AtLeast(n) => n < 0,
        }) {
            return invalid("negative Elo difference");
        }
        Ok(())
    }
}

impl PartialDate {
    pub fn valid(self) -> bool {
        if self.year == 0 || (self.month.is_none() && self.day.is_some()) {
            return false;
        }
        let Some(m) = self.month else { return true };
        let leap = self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400));
        let days = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return false,
        };
        self.day.is_none_or(|d| d > 0 && d <= days)
    }
}
/// Common scalar predicate; zero/missing Elo never satisfies a rating test.
#[inline]
pub fn elo_matches(
    elo: Option<EloQuery>,
    difference: Option<EloDifference>,
    w: i32,
    b: i32,
) -> bool {
    let range_ok = match elo {
        None => true,
        Some(EloQuery {
            range,
            mode: EloMode::One,
        }) => (w > 0 && range.contains(w)) || (b > 0 && range.contains(b)),
        Some(EloQuery {
            range,
            mode: EloMode::Both,
        }) => w > 0 && b > 0 && range.contains(w) && range.contains(b),
        Some(EloQuery {
            range,
            mode: EloMode::Average,
        }) => {
            w > 0
                && b > 0
                && range
                    .from
                    .is_none_or(|lo| i64::from(w) + i64::from(b) >= 2 * i64::from(lo))
                && range
                    .to
                    .is_none_or(|hi| i64::from(w) + i64::from(b) <= 2 * i64::from(hi))
        }
    };
    range_ok
        && match difference {
            None => true,
            Some(EloDifference::AtMost(g)) => {
                w > 0 && b > 0 && (i64::from(w) - i64::from(b)).abs() <= i64::from(g)
            }
            Some(EloDifference::AtLeast(g)) => {
                w > 0 && b > 0 && (i64::from(w) - i64::from(b)).abs() >= i64::from(g)
            }
        }
}
/// Shared terminal predicate, preserving the shortcut for check-or-mate.
#[inline]
pub fn matches_ending(board: &Board, wanted: Endings) -> bool {
    let check = board.in_check();
    if !check && !wanted.stalemate || check && !wanted.mate && !wanted.check {
        return false;
    }
    if check && wanted.mate && wanted.check {
        return true;
    }
    let stuck = board.count_legal_moves() == 0;
    if check {
        if stuck { wanted.mate } else { wanted.check }
    } else {
        stuck && wanted.stalemate
    }
}
/// Shared colour/winner logic; resolution of names or IDs remains native.
#[inline]
pub fn players_match(
    straight: bool,
    swapped: bool,
    wins_only: bool,
    white_won: bool,
    black_won: bool,
) -> bool {
    (straight && (!wins_only || white_won)) || (swapped && (!wins_only || black_won))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ratings_missing_and_half_points() {
        let e = Some(EloQuery {
            range: Range::at_least(2400),
            mode: EloMode::Average,
        });
        assert!(!elo_matches(e, None, 2399, 2400));
        assert!(elo_matches(e, None, 2399, 2401));
        assert!(!elo_matches(e, None, 4800, 0));
        assert!(elo_matches(
            Some(EloQuery {
                range: Range::at_least(2400),
                mode: EloMode::One
            }),
            None,
            2400,
            0
        ));
        assert!(!elo_matches(None, Some(EloDifference::AtMost(100)), 0, 0));
    }
    #[test]
    fn dates_and_winners() {
        let d = PartialDate {
            year: 2024,
            month: Some(2),
            day: Some(29),
        };
        assert!(d.valid());
        assert!(!PartialDate { year: 2023, ..d }.valid());
        assert!(players_match(false, true, true, false, true));
        assert!(!players_match(false, true, true, true, false));
    }
}
