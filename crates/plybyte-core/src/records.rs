//! Typed record eligibility and metadata shared by import, search and storage.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordKind {
    Game,
    Analysis,
    GuidingText,
    NonPlayable,
    Inactive,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordScope {
    #[default]
    Games,
    Analysis,
    GamesAndAnalysis,
    GuidingTexts,
}
impl RecordScope {
    pub fn accepts(self, kind: RecordKind) -> bool {
        matches!(
            (self, kind),
            (Self::Games | Self::GamesAndAnalysis, RecordKind::Game)
                | (
                    Self::Analysis | Self::GamesAndAnalysis,
                    RecordKind::Analysis
                )
                | (Self::GuidingTexts, RecordKind::GuidingText)
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Score {
    WhiteWin,
    BlackWin,
    Draw,
    BothLost,
    Unfinished,
    Unknown,
}
impl From<GameResult> for Score {
    fn from(v: GameResult) -> Self {
        match v {
            GameResult::WhiteWin => Self::WhiteWin,
            GameResult::BlackWin => Self::BlackWin,
            GameResult::Draw => Self::Draw,
            GameResult::Unfinished => Self::Unfinished,
            GameResult::Unknown => Self::Unknown,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeControl {
    Classical,
    Rapid,
    Blitz,
    Correspondence,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ending {
    Mate,
    Stalemate,
    Check,
    Other,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameParts {
    pub last: Option<String>,
    pub first: Option<String>,
}
/// Do not infer these facts from a proprietary record-kind byte or a flattened name.
/// Score is normalized (forfeits retain the winner); loss/loss is distinct.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordFacts {
    pub kind: RecordKind,
    pub header: Header,
    pub names: [NameParts; 2],
    pub annotator: Option<String>,
    pub source: Option<String>,
    pub score: Score,
    pub eco: Option<(u16, u8)>,
    pub chess960: bool,
    pub moves: Option<u32>,
    pub round: Option<u32>,
    pub subround: Option<u32>,
    pub time_control: Option<TimeControl>,
    /// Native tournament flags may select several categories at once.
    pub time_control_flags: Option<u8>,
}

impl TimeControl {
    pub fn matches_flags(self, flags: u8) -> bool {
        match self {
            Self::Classical => flags & 0xe0 == 0,
            Self::Blitz => flags & 0x20 != 0,
            Self::Rapid => flags & 0x40 != 0,
            Self::Correspondence => flags & 0x80 != 0,
        }
    }
}
/// Storage-independent source metadata. No native record layout escapes the
/// importer; source IDs are distinct from the local stable GameId.
/// Missing facts are not inferred from a name, score, or position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordAttributes {
    pub kind: RecordKind,
    pub source_record: Option<GameId>,
    pub source_game_id: Option<u64>,
    pub names: [NameParts; 2],
    pub author: Option<NameParts>,
    pub annotator: Option<String>,
    pub source: Option<String>,
    pub score: Score,
    pub native_result_code: Option<u8>,
    pub eco: Option<(u16, u8)>,
    pub native_eco_code: Option<u16>,
    pub chess960: bool,
    pub moves: Option<u32>,
    pub round: Option<u32>,
    pub subround: Option<u32>,
    pub time_control_flags: Option<u8>,
}
impl RecordAttributes {
    /// Ordinary, explicitly authored Game, not a guessed native record kind.
    pub fn authored(game: &Game) -> Result<Self> {
        Ok(Self {
            kind: RecordKind::Game,
            source_record: None,
            source_game_id: None,
            names: Default::default(),
            author: None,
            annotator: None,
            source: None,
            score: game.header.result.into(),
            native_result_code: None,
            eco: None,
            native_eco_code: None,
            chess960: game.start.board()?.is_chess960(),
            moves: None,
            round: None,
            subround: None,
            time_control_flags: None,
        })
    }
    pub fn facts(&self, header: Header) -> RecordFacts {
        RecordFacts {
            kind: self.kind,
            header,
            names: self.names.clone(),
            annotator: self.annotator.clone(),
            source: self.source.clone(),
            score: self.score,
            eco: self.eco,
            chess960: self.chess960,
            moves: self.moves,
            round: self.round,
            subround: self.subround,
            time_control: None,
            time_control_flags: self.time_control_flags,
        }
    }
    pub fn validate_playable(&self, game: &Game) -> Result<()> {
        if !matches!(self.kind, RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::Invalid(
                "non-playable record has no game body".into(),
            ));
        }
        if self.chess960 != game.start.board()?.is_chess960() {
            return Err(Error::Invalid("record variant mismatch".into()));
        }
        let expected: Score = game.header.result.into();
        if self.score != expected && !(self.score == Score::BothLost && expected == Score::Unknown)
        {
            return Err(Error::Invalid("record score mismatch".into()));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableRecord {
    pub game: Game,
    pub attributes: RecordAttributes,
}
