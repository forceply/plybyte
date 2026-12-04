//! Proposed storage-independent metadata facts and typed predicates.
//! Physical readers must supply facts or explicitly report unsupported capability.
use super::*;
pub use chessdb_core_poc::metadata::MetadataQuery;
pub use plybyte_core::records::*;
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
    pub range: Bounds<u16>,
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
    chessdb_core_poc::text::fold_into(text, &mut out);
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
    pub scope: RecordScope,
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
    pub difference: Option<Bounds<u16>>,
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
    /// Compile the portable query into native typed predicates. Native
    /// extensions remain in Criteria; the source query is never copied.
    /// A separately compiled position is required if q.position is present.
    pub fn from_shared(q: &MetadataQuery) -> Result<Self> {
        use chessdb_core_poc::metadata as m;
        q.validate().map_err(|e| match e {
            chessdb_core_poc::ValidationError::Invalid(s) => invalid(s),
            chessdb_core_poc::ValidationError::Unsupported(s) => Error::Unsupported(s),
        })?;
        let mode = |x| match x {
            m::TextMatch::Exact => TextMatch::Exact,
            m::TextMatch::Prefix => TextMatch::Prefix,
            m::TextMatch::Contains => TextMatch::Contains,
        };
        let needle = |text: &str, how: m::TextMatch| -> Result<Option<Needle>> {
            if text.trim().is_empty() {
                Ok(None)
            } else {
                Ok(Some(Needle::new(text, mode(how))?))
            }
        };
        let player = |p: &m::PlayerName| -> Result<Player> {
            Ok(Player {
                id: None,
                last: needle(&p.last, q.names_match)?,
                first: needle(&p.first, q.names_match)?,
            })
        };
        let text = |p: Option<&str>| -> Result<Option<Needle>> {
            p.map(|s| needle(s, q.texts_match.0))
                .transpose()
                .map(Option::flatten)
        };
        let date_bound = |b: m::PartialDate| DateBound {
            year: b.year,
            month: b.month,
            day: b.day,
        };
        let bounds16 = |b: m::Range| -> Result<Bounds<u16>> {
            // No silent narrowing or altered result semantics. Full wide
            // bounds remain a follow-up if a caller requires them.
            let one = |x: i32| {
                u16::try_from(x)
                    .map_err(|_| Error::Unsupported("metadata bound outside native u16 range"))
            };
            Ok(Bounds {
                min: b.from.map(one).transpose()?,
                max: b.to.map(one).transpose()?,
            })
        };
        let mut results = Vec::with_capacity(4);
        for (set, score) in [
            (q.results.white_wins, Score::WhiteWin),
            (q.results.black_wins, Score::BlackWin),
            (q.results.draw, Score::Draw),
            (q.results.both_lost, Score::BothLost),
        ] {
            if set {
                results.push(score);
            }
        }
        let mut endings = Vec::with_capacity(3);
        for (set, e) in [
            (q.endings.mate, Ending::Mate),
            (q.endings.stalemate, Ending::Stalemate),
            (q.endings.check, Ending::Check),
        ] {
            if set {
                endings.push(e);
            }
        }
        Self::new(Criteria {
            scope: if q.text_records {
                RecordScope::GuidingTexts
            } else {
                match q.record_scope {
                    m::RecordScope::Games => RecordScope::Games,
                    m::RecordScope::Analysis => RecordScope::Analysis,
                    m::RecordScope::GamesAndAnalysis => RecordScope::GamesAndAnalysis,
                }
            },
            white: player(&q.white)?,
            black: player(&q.black)?,
            ignore_colours: q.ignore_colours,
            wins_only: q.wins_only,
            tournament: text(q.tournament.as_deref())?,
            annotator: text(q.annotator.as_deref())?,
            any_text: q
                .any_text
                .as_ref()
                .map(|a| -> Result<_> {
                    Ok((Needle::new(&a.text, mode(q.texts_match.0))?, a.negate))
                })
                .transpose()?,
            date: if q.date.from.is_none() && q.date.to.is_none() {
                None
            } else {
                Some(DateRange {
                    min: q.date.from.map(date_bound),
                    max: q.date.to.map(date_bound),
                })
            },
            eco: q.eco.map(|e| EcoRange {
                min: EcoBound {
                    code: e.from.code,
                    sub: e.from.sub,
                },
                max: EcoBound {
                    code: e.to.code,
                    sub: e.to.sub,
                },
            }),
            elo: q
                .elo
                .map(|e| -> Result<_> {
                    Ok(EloRange {
                        range: bounds16(e.range)?,
                        mode: match e.mode {
                            m::EloMode::One => EloMode::One,
                            m::EloMode::Both => EloMode::Both,
                            m::EloMode::Average => EloMode::Average,
                        },
                    })
                })
                .transpose()?,
            difference: q
                .elo_difference
                .map(|d| {
                    bounds16(match d {
                        m::EloDifference::AtMost(n) => m::Range::at_most(n),
                        m::EloDifference::AtLeast(n) => m::Range::at_least(n),
                    })
                })
                .transpose()?,
            moves: q.moves.map(|b| Bounds {
                min: b.from.map(|n| n as u32),
                max: b.to.map(|n| n as u32),
            }),
            results,
            endings,
            time_control: q.time_control.map(|t| match t {
                m::TimeControl::Classical => TimeControl::Classical,
                m::TimeControl::Rapid => TimeControl::Rapid,
                m::TimeControl::Blitz => TimeControl::Blitz,
                m::TimeControl::Correspondence => TimeControl::Correspondence,
            }),
            ..Default::default()
        })
    }
    pub fn new(criteria: Criteria) -> Result<Self> {
        let q = &criteria;
        if q.wins_only && q.white.blank() {
            return Err(invalid("wins only requires White player selector"));
        }
        if q.scope == RecordScope::GuidingTexts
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
            !range.known(d.year.filter(|&y| y != 0).map(|y| {
                u32::from(y) * 10000
                    + u32::from(d.month.unwrap_or(0)) * 100
                    + u32::from(d.day.unwrap_or(0))
            }))
        }) {
            return false;
        }
        if q.scope == RecordScope::GuidingTexts {
            return true;
        }
        let normal =
            q.white.matches(&h.white, &r.names[0]) && q.black.matches(&h.black, &r.names[1]);
        let swap = q.ignore_colours
            && q.white.matches(&h.black, &r.names[1])
            && q.black.matches(&h.white, &r.names[0]);
        if !chessdb_core_poc::metadata::players_match(
            normal,
            swap,
            q.wins_only,
            r.score == Score::WhiteWin,
            r.score == Score::BlackWin,
        ) {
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
        let w = h.white_elo.filter(|&x| x > 0);
        let b = h.black_elo.filter(|&x| x > 0);
        if let Some(e) = q.elo {
            use chessdb_core_poc::metadata as m;
            let range = m::Range {
                from: e.range.min.map(i32::from),
                to: e.range.max.map(i32::from),
            };
            let mode = match e.mode {
                EloMode::One => m::EloMode::One,
                EloMode::Both => m::EloMode::Both,
                EloMode::Average => m::EloMode::Average,
            };
            if !m::elo_matches(
                Some(m::EloQuery { range, mode }),
                None,
                i32::from(w.unwrap_or(0)),
                i32::from(b.unwrap_or(0)),
            ) {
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
        (q.results.is_empty() || q.results.contains(&r.score))
            && q.time_control.is_none_or(|t| {
                r.time_control_flags
                    .map_or(r.time_control == Some(t), |flags| t.matches_flags(flags))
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
    pub fn scope(&self) -> RecordScope {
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
mod shared_query_tests {
    use super::*;
    use chessdb_core_poc::metadata as m;
    #[test]
    fn portable_metadata_missing_and_colour() {
        let mut g = plybyte_conformance::sample_game();
        g.header.white_elo = Some(2399);
        g.header.black_elo = Some(2401);
        g.header.result = GameResult::BlackWin;
        let mut a = RecordAttributes::authored(&g).unwrap();
        a.names[0].last = Some("González".into());
        a.names[1].last = Some("Ljubojević".into());
        let mut q = m::MetadataQuery {
            white: m::PlayerName::parse("LJUBOJEVIC"),
            black: m::PlayerName::parse("gonzalez"),
            ignore_colours: true,
            wins_only: true,
            elo: Some(m::EloQuery {
                range: m::Range::at_least(2400),
                mode: m::EloMode::Average,
            }),
            ..Default::default()
        };
        let facts = a.facts(g.header.clone());
        assert!(CompiledMetadata::from_shared(&q)
            .unwrap()
            .header_matches(&facts));
        q.ignore_colours = false;
        assert!(!CompiledMetadata::from_shared(&q)
            .unwrap()
            .header_matches(&facts));
        q.ignore_colours = true;
        g.header.white_elo = None;
        assert!(!CompiledMetadata::from_shared(&q)
            .unwrap()
            .header_matches(&a.facts(g.header)));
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
        h.white_elo = Some(2400);
        h.black_elo = Some(2401);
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
            score: Score::BlackWin,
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
        r.header.black_elo = None;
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
        q.scope = RecordScope::GamesAndAnalysis;
        assert!(CompiledMetadata::new(q.clone()).unwrap().header_matches(&r));
        r.kind = RecordKind::Inactive;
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
            year: Some(2024),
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
