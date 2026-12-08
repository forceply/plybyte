//! Proposed storage-independent metadata facts and typed predicates.
//! Physical readers must supply facts or explicitly report unsupported capability.
use super::*;
pub use plybyte_core::records::*;
/// Private-engine research projection, not a competing ChessDB record model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordFacts {
    pub kind: RecordKind,
    pub header: Header,
    pub names: [NameParts; 2],
    pub annotator: Option<String>,
    pub source: Option<String>,
    pub eco: Option<(u16, u8)>,
    pub chess960: bool,
    pub moves: Option<u32>,
    pub round: Option<u32>,
    pub subround: Option<u32>,
    pub time_control: Option<TimeControl>,
    pub time_control_flags: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds<T> {
    pub min: Option<T>,
    pub max: Option<T>,
}
impl<T: Copy + Ord> Bounds<T> {
    fn validate(self) -> Result<()> {
        if self.min.is_none() && self.max.is_none()
            || self.min.zip(self.max).is_some_and(|(a, b)| a > b)
        {
            Err(invalid("invalid numeric bounds"))
        } else {
            Ok(())
        }
    }
    fn contains(self, v: T) -> bool {
        self.min.is_none_or(|n| v >= n) && self.max.is_none_or(|n| v <= n)
    }
    fn known(self, v: Option<T>) -> bool {
        v.is_some_and(|v| self.contains(v))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EloMode {
    One,
    Both,
    Average,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EloRange {
    pub range: Bounds<u32>,
    pub mode: EloMode,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateBound {
    pub year: u16,
    pub month: Option<u8>,
    pub day: Option<u8>,
}
impl DateBound {
    fn validate(self) -> Result<()> {
        let leap = self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400));
        let max = match self.month {
            None if self.day.is_none() => 31,
            Some(1 | 3 | 5 | 7 | 8 | 10 | 12) => 31,
            Some(4 | 6 | 9 | 11) => 30,
            Some(2) if leap => 29,
            Some(2) => 28,
            _ => return Err(invalid("invalid date month")),
        };
        if self.year == 0 || self.day.is_some_and(|d| d == 0 || d > max) {
            return Err(invalid("invalid date"));
        }
        Ok(())
    }
    fn key(self, upper: bool) -> u32 {
        u32::from(self.year) * 10000
            + u32::from(self.month.unwrap_or(if upper { 99 } else { 0 })) * 100
            + u32::from(self.day.unwrap_or(if upper { 99 } else { 0 }))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateRange {
    pub min: Option<DateBound>,
    pub max: Option<DateBound>,
}
impl DateRange {
    fn compiled(self) -> Result<Bounds<u32>> {
        for b in [self.min, self.max].into_iter().flatten() {
            b.validate()?;
        }
        let b = Bounds {
            min: self.min.map(|b| b.key(false)),
            max: self.max.map(|b| b.key(true)),
        };
        b.validate()?;
        Ok(b)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EcoBound {
    pub code: u16,
    pub sub: Option<u8>,
}
impl EcoBound {
    fn key(self, upper: bool) -> Result<u32> {
        if self.code > 499 || self.sub.is_some_and(|s| s > 127) {
            return Err(invalid("invalid ECO bound"));
        }
        Ok(u32::from(self.code) * 128 + u32::from(self.sub.unwrap_or(if upper { 127 } else { 0 })))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EcoRange {
    pub min: EcoBound,
    pub max: EcoBound,
}
impl EcoRange {
    fn compiled(self) -> Result<Bounds<u32>> {
        let b = Bounds {
            min: Some(self.min.key(false)?),
            max: Some(self.max.key(true)?),
        };
        b.validate()?;
        Ok(b)
    }
}
// NFD followed by Latin-only accent removal, lowercase, documented non-decomposing
// Latin expansions, Greek final sigma normalization, and NFC. Other scripts retain marks.
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    chessdb::text::fold_into(text, &mut out);
    out
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needle {
    normalized: String,
    mode: TextMatch,
}
impl Needle {
    pub fn new(text: &str, mode: TextMatch) -> Result<Self> {
        let normalized = fold(text.trim());
        if normalized.is_empty() {
            return Err(invalid("blank text predicate; omit it instead"));
        }
        Ok(Self { normalized, mode })
    }
    fn matches(&self, value: Option<&str>) -> bool {
        value.is_some_and(|v| {
            let v = fold(v);
            match self.mode {
                TextMatch::Exact => v == self.normalized,
                TextMatch::Prefix => v.starts_with(&self.normalized),
                TextMatch::Contains => v.contains(&self.normalized),
            }
        })
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Player {
    pub id: Option<EntityId>,
    pub last: Option<Needle>,
    pub first: Option<Needle>,
}
impl Player {
    fn blank(&self) -> bool {
        self.id.is_none() && self.last.is_none() && self.first.is_none()
    }
    fn matches(&self, entity: &Entity, name: &NameParts) -> bool {
        self.id.is_none_or(|i| entity.id == Some(i))
            && self
                .last
                .as_ref()
                .is_none_or(|n| n.matches(name.last.as_deref()))
            && self
                .first
                .as_ref()
                .is_none_or(|n| n.matches(name.first.as_deref()))
    }
}
#[derive(Clone, Debug, Default)]
pub struct Criteria {
    pub scope: Eligibility,
    pub white: Player,
    pub black: Player,
    pub ignore_colours: bool,
    pub wins_only: bool,
    pub tournament: Option<Needle>,
    pub annotator: Option<Needle>,
    pub source: Option<Needle>,
    pub any_text: Option<(Needle, bool)>,
    pub date: Option<DateRange>,
    pub eco: Option<EcoRange>,
    pub elo: Option<EloRange>,
    pub difference: Option<Bounds<u32>>,
    pub moves: Option<Bounds<u32>>,
    pub round: Option<Bounds<u32>>,
    pub subround: Option<Bounds<u32>>,
    pub results: Vec<Score>,
    pub endings: Vec<Ending>,
    pub time_control: Option<TimeControl>,
}
#[derive(Clone, Debug)]
pub struct CompiledMetadata {
    criteria: Criteria,
    date: Option<Bounds<u32>>,
    eco: Option<Bounds<u32>>,
}
impl CompiledMetadata {
    pub fn new(criteria: Criteria) -> Result<Self> {
        let q = &criteria;
        if q.wins_only && q.white.blank() {
            return Err(invalid("wins only requires White player selector"));
        }
        if q.scope == Eligibility::GuidingTexts
            && (!q.white.blank()
                || !q.black.blank()
                || q.wins_only
                || q.tournament.is_some()
                || q.annotator.is_some()
                || q.source.is_some()
                || q.any_text.is_some()
                || q.eco.is_some()
                || q.elo.is_some()
                || q.difference.is_some()
                || q.moves.is_some()
                || q.round.is_some()
                || q.subround.is_some()
                || !q.results.is_empty()
                || !q.endings.is_empty()
                || q.time_control.is_some())
        {
            return Err(invalid(
                "guiding texts support date only in this metadata predicate",
            ));
        }
        let date = q.date.map(DateRange::compiled).transpose()?;
        let eco = q.eco.map(EcoRange::compiled).transpose()?;
        for b in [q.elo.map(|e| e.range), q.difference].into_iter().flatten() {
            b.validate()?;
        }
        for b in [q.moves, q.round, q.subround].into_iter().flatten() {
            b.validate()?;
        }
        Ok(Self {
            criteria,
            date,
            eco,
        })
    }
    pub fn header_matches(&self, r: &RecordFacts) -> bool {
        let q = &self.criteria;
        let h = &r.header;
        if !q.scope.accepts(r.kind) {
            return false;
        }
        let d = &h.date;
        if self.date.is_some_and(|range| {
            !range.known(d.year_opt().filter(|&y| y != 0).map(|y| {
                u32::from(y) * 10000
                    + u32::from(d.month.unwrap_or(0)) * 100
                    + u32::from(d.day.unwrap_or(0))
            }))
        }) {
            return false;
        }
        if q.scope == Eligibility::GuidingTexts {
            return true;
        }
        let normal =
            q.white.matches(&h.white, &r.names[0]) && q.black.matches(&h.black, &r.names[1]);
        let swap = q.ignore_colours
            && q.white.matches(&h.black, &r.names[1])
            && q.black.matches(&h.white, &r.names[0]);
        if !(normal && (!q.wins_only || h.result == Fact::Value(Score::WhiteWin))
            || swap && (!q.wins_only || h.result == Fact::Value(Score::BlackWin)))
        {
            return false;
        }
        if q.tournament.as_ref().is_some_and(|n| {
            !n.matches(h.event.name.as_deref()) && !n.matches(h.site.name.as_deref())
        }) || q
            .annotator
            .as_ref()
            .is_some_and(|n| !n.matches(r.annotator.as_deref()))
            || q.source
                .as_ref()
                .is_some_and(|n| !n.matches(r.source.as_deref()))
        {
            return false;
        }
        if let Some((n, negate)) = &q.any_text {
            let hit = [
                h.white.name.as_deref(),
                h.black.name.as_deref(),
                h.event.name.as_deref(),
                h.site.name.as_deref(),
                r.annotator.as_deref(),
                r.source.as_deref(),
            ]
            .into_iter()
            .any(|v| n.matches(v));
            if hit == *negate {
                return false;
            }
        }
        if self.eco.is_some_and(|b| {
            r.chess960
                || !b.known(
                    r.eco
                        .map(|(code, sub)| u32::from(code) * 128 + u32::from(sub)),
                )
        }) {
            return false;
        }
        let w = known_rating(h.white_elo);
        let b = known_rating(h.black_elo);
        if let Some(e) = q.elo {
            // Native research path; canonical public queries use the shared
            // typed rating predicate and three-valued evaluation.
            let matches = match e.mode {
                EloMode::One => {
                    w.is_some_and(|v| e.range.contains(v)) || b.is_some_and(|v| e.range.contains(v))
                }
                EloMode::Both => {
                    w.is_some_and(|v| e.range.contains(v)) && b.is_some_and(|v| e.range.contains(v))
                }
                EloMode::Average => w.zip(b).is_some_and(|(w, b)| {
                    let sum = u64::from(w) + u64::from(b);
                    e.range.min.is_none_or(|n| sum >= 2 * u64::from(n))
                        && e.range.max.is_none_or(|n| sum <= 2 * u64::from(n))
                }),
            };
            if !matches {
                return false;
            }
        }
        if q.difference
            .is_some_and(|r| !r.known(w.zip(b).map(|(w, b)| w.abs_diff(b))))
        {
            return false;
        }
        if q.moves.is_some_and(|b| !b.known(r.moves))
            || q.round.is_some_and(|b| !b.known(r.round))
            || q.subround.is_some_and(|b| !b.known(r.subround))
        {
            return false;
        }
        (q.results.is_empty() || matches!(h.result, Fact::Value(s) if q.results.contains(&s)))
            && q.time_control.is_none_or(|t| {
                r.time_control_flags
                    .map_or(r.time_control == Some(t), |flags| {
                        plybyte_core::stored_time_controls(flags).contains(t)
                    })
            })
    }
    /// Scope and ending are checked separately; no header facts need to be
    /// cloned for this common record-only query.
    pub fn needs_header_facts(&self) -> bool {
        let q = &self.criteria;
        !q.white.blank()
            || !q.black.blank()
            || q.wins_only
            || q.tournament.is_some()
            || q.annotator.is_some()
            || q.source.is_some()
            || q.any_text.is_some()
            || q.date.is_some()
            || q.eco.is_some()
            || q.elo.is_some()
            || q.difference.is_some()
            || q.moves.is_some()
            || q.round.is_some()
            || q.subround.is_some()
            || !q.results.is_empty()
            || q.time_control.is_some()
    }
    pub fn needs_ending(&self) -> bool {
        !self.criteria.endings.is_empty()
    }
    pub fn accepts_ending(&self, ending: Ending) -> bool {
        !self.needs_ending() || self.criteria.endings.contains(&ending)
    }
    pub fn ending_matches(&self, g: &Game, c: &Cancel) -> Result<bool> {
        c.check()?;
        if !self.needs_ending() {
            return Ok(true);
        }
        Ok(self.accepts_ending(classify_ending(g, c)?))
    }
    pub fn scope(&self) -> Eligibility {
        self.criteria.scope
    }
}
/// Actual terminal mainline classification, independent of the result tag.
pub fn classify_ending(g: &Game, c: &Cancel) -> Result<Ending> {
    c.check()?;
    if g.line.moves.len() != g.header.mainline_plies as usize {
        return Err(Error::Corrupt("ply count".into()));
    }
    let mut board = g.start.board()?;
    for n in &g.line.moves {
        c.check()?;
        board
            .play_checkered(Move::from_word(n.word))
            .map_err(|_| Error::Corrupt("illegal terminal replay".into()))?;
    }
    let check = board.in_check();
    let stuck = board.count_legal_moves() == 0;
    Ok(match (check, stuck) {
        (true, true) => Ending::Mate,
        (false, true) => Ending::Stalemate,
        (true, false) => Ending::Check,
        _ => Ending::Other,
    })
}
/// Adapter contract for typed facts. It must reject a requested field that
/// the backend cannot represent, rather than silently returning missing facts.
pub trait RecordSource: Source {
    fn validate_metadata(&self, criteria: &Criteria) -> Result<()>;
    fn facts(&self, id: GameId) -> Result<RecordFacts>;
}
impl CompiledMetadata {
    pub fn criteria(&self) -> &Criteria {
        &self.criteria
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn facts() -> RecordFacts {
        let mut h = plybyte_conformance::sample_game().header;
        h.white.name = Some("González, Ana".into());
        h.black.name = Some("Test, Bob".into());
        h.white.id = Some(EntityId(42));
        h.white_elo = Fact::Value(2400);
        h.black_elo = Fact::Value(2401);
        h.result = Fact::Value(Score::BlackWin);
        RecordFacts {
            kind: RecordKind::Game,
            header: h,
            names: [
                NameParts {
                    last: Some("González".into()),
                    first: Some("Ana".into()),
                },
                NameParts {
                    last: Some("Test".into()),
                    first: Some("Bob".into()),
                },
            ],
            annotator: None,
            source: None,
            eco: Some((120, 3)),
            chess960: false,
            moves: Some(6),
            round: None,
            subround: None,
            time_control: None,
            time_control_flags: None,
        }
    }
    #[test]
    fn numeric_missing_and_exact_average() {
        let mut r = facts();
        let mut q = Criteria {
            elo: Some(EloRange {
                range: Bounds {
                    min: Some(2400),
                    max: Some(2400),
                },
                mode: EloMode::Average,
            }),
            ..Default::default()
        };
        assert!(!CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        q.elo.as_mut().unwrap().range.max = Some(2401);
        assert!(CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        r.header.black_elo = Fact::Missing;
        assert!(!CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        q.elo.as_mut().unwrap().mode = EloMode::One;
        assert!(CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        q.difference = Some(Bounds {
            min: None,
            max: Some(100),
        });
        assert!(!CompiledMetadata::new(q).unwrap().header_matches(&r));
    }
    #[test]
    fn record_scope_swapped_wins_and_text() {
        let mut r = facts();
        let mut q = Criteria {
            white: Player {
                last: Some(Needle::new("test", TextMatch::Prefix).unwrap()),
                ..Default::default()
            },
            black: Player {
                id: Some(EntityId(42)),
                ..Default::default()
            },
            ignore_colours: true,
            wins_only: true,
            ..Default::default()
        };
        assert!(CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        r.kind = RecordKind::Analysis;
        assert!(!CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        q.scope = Eligibility::GamesAndAnalysis;
        assert!(CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        r.kind = RecordKind::NonPlayable;
        assert!(!CompiledMetadata::new(q).unwrap().header_matches(&r));
        assert_eq!(fold("GONZA\u{301}LEZ"), fold("González"));
        assert_eq!(fold("И\u{306}"), fold("Й"));
        assert_ne!(fold("И"), fold("Й"));
        assert_eq!(fold("Groẞmeister"), "grossmeister");
    }
    #[test]
    fn dates_eco_and_missing_facts() {
        let mut r = facts();
        r.header.date = PartialDate {
            year: 2024,
            month: Some(2),
            day: Some(29),
        };
        let b = DateBound {
            year: 2024,
            month: Some(2),
            day: None,
        };
        let mut q = Criteria {
            date: Some(DateRange {
                min: Some(b),
                max: Some(b),
            }),
            eco: Some(EcoRange {
                min: EcoBound {
                    code: 120,
                    sub: None,
                },
                max: EcoBound {
                    code: 120,
                    sub: None,
                },
            }),
            ..Default::default()
        };
        assert!(CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        r.chess960 = true;
        assert!(!CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        r.chess960 = false;
        q.round = Some(Bounds {
            min: Some(0),
            max: None,
        });
        assert!(!CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        q.round = None;
        q.time_control = Some(TimeControl::Classical);
        assert!(!CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        q.date = Some(DateRange {
            min: Some(DateBound {
                year: 2025,
                month: Some(2),
                day: Some(29),
            }),
            max: None,
        });
        assert!(CompiledMetadata::new(q).is_err());
    }
    #[test]
    fn ending_classification_uses_final_mainline() {
        let c = Cancel::default();
        for (pgn, ending) in [
            ("1. f3 e5 2. g4 Qh4# *", Ending::Mate),
            (
                "[SetUp \"1\"]\n[FEN \"7k/5K2/6Q1/8/8/8/8/8 b - - 0 1\"]\n\n*",
                Ending::Stalemate,
            ),
            (
                "[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4R3/7K b - - 0 1\"]\n\n*",
                Ending::Check,
            ),
        ] {
            let mut g = None;
            plybyte_core::pgn::read_pgn(std::io::Cursor::new(pgn.as_bytes()), &c, |v| {
                g = Some(v);
                Ok(())
            })
            .unwrap();
            for want in [Ending::Mate, Ending::Stalemate, Ending::Check] {
                let q = CompiledMetadata::new(Criteria {
                    endings: vec![want],
                    ..Default::default()
                })
                .unwrap();
                assert_eq!(
                    q.ending_matches(g.as_ref().unwrap(), &c).unwrap(),
                    want == ending
                );
            }
        }
    }
}
