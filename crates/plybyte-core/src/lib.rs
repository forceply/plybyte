#![forbid(unsafe_code)]
//! Versioned logical contracts; no physical storage assumptions.
use gigachess::{Board, BOARD96_SIZE};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

pub mod records;

pub const CONTRACT_VERSION: u32 = 1;
pub type MoveWord = u16;
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Invalid(String),
    Corrupt(String),
    Unsupported(&'static str),
    ReadOnly,
    Conflict,
    /// Retryable resource admission refusal; no transaction was started.
    Busy,
    Cancelled,
    NotFound,
    StaleCursor,
    Io(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GameId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EntityId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapshotId {
    pub source: [u8; 16],
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Start {
    Standard,
    Fen { fen: String, chess960: bool },
    Board96(Vec<u8>),
}
impl Start {
    pub fn board(&self) -> Result<Board> {
        match self {
            Self::Standard => Ok(Board::startpos()),
            Self::Fen { fen, chess960 } => fen_with_variant(fen, *chess960),
            Self::Board96(bytes) => {
                if bytes.len() != BOARD96_SIZE {
                    return Err(Error::Invalid("Board96 length".into()));
                }
                Board::from_board96(bytes).map_err(|e| Error::Invalid(format!("{e:?}")))
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameResult {
    WhiteWin,
    BlackWin,
    Draw,
    Unfinished,
    Unknown,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartialDate {
    pub year: Option<u16>,
    pub month: Option<u8>,
    pub day: Option<u8>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub id: Option<EntityId>,
    pub name: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub id: GameId,
    pub white: Entity,
    pub black: Entity,
    pub event: Entity,
    pub site: Entity,
    pub date: PartialDate,
    pub white_elo: Option<u16>,
    pub black_elo: Option<u16>,
    pub result: GameResult,
    pub eco: Option<String>,
    pub round: Option<String>,
    pub tags: BTreeMap<String, String>,
    pub mainline_plies: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotation {
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub nags: Vec<u16>,
}
/// Variations at a node replace that node's move, starting from its preceding position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub word: MoveWord,
    pub annotation: Annotation,
    pub alternatives: Vec<Line>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub initial_comments: Vec<String>,
    pub moves: Vec<Node>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub header: Header,
    pub start: Start,
    pub line: Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    White,
    Black,
    EitherPlayer,
    Event,
    Site,
    Eco,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextMatch {
    Exact,
    Prefix,
    Contains,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    All,
    Text {
        field: Field,
        mode: TextMatch,
        value: String,
    },
    Year {
        min: u16,
        max: u16,
    },
    EloBoth {
        min: u16,
        max: u16,
    },
    Result(GameResult),
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Not(Box<Filter>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    Mainline,
    AllVariations,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Occurrences {
    FirstPerGame,
    All,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceMask {
    pub color: u8,
    pub role: u8,
    pub required: u64,
    pub forbidden: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    Exact(Start),
    Partial {
        masks: Vec<PieceMask>,
        turn: Option<u8>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionQuery {
    pub position: Position,
    pub scope: Scope,
    pub occurrences: Occurrences,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Hit {
    pub game: GameId,
    pub variation: Vec<u32>,
    pub ply: u32,
    pub next: Option<MoveWord>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    Id,
    YearAscending,
    YearDescending,
    WhiteEloDescending,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    pub filter: Filter,
    pub position: Option<PositionQuery>,
    pub sort: Sort,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub snapshot: SnapshotId,
    pub opaque: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageRequest {
    pub limit: u32,
    pub after: Option<Cursor>,
    pub exact_total: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub header: Header,
    pub hits: Vec<Hit>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub rows: Vec<Row>,
    pub next: Option<Cursor>,
    pub exact_total: Option<u64>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningStats {
    pub count: u64,
    pub white_wins: u64,
    pub black_wins: u64,
    pub draws: u64,
    pub unfinished: u64,
    pub unknown: u64,
    pub rating_sum: u64,
    pub rating_count: u64,
}

#[derive(Clone, Default)]
pub struct Cancel(
    Arc<AtomicBool>,
    Option<std::time::Instant>,
    Option<Arc<[Cancel; 2]>>,
);
impl Cancel {
    pub fn with_deadline(deadline: std::time::Instant) -> Self {
        Self(Arc::new(AtomicBool::new(false)), Some(deadline), None)
    }
    /// A scoped operation observes both caller and resource-policy cancellation.
    pub fn linked(&self, other: &Self) -> Self {
        Self(
            Arc::new(AtomicBool::new(false)),
            None,
            Some(Arc::new([self.clone(), other.clone()])),
        )
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn check(&self) -> Result<()> {
        if self.0.load(Ordering::Acquire)
            || self
                .1
                .is_some_and(|deadline| std::time::Instant::now() >= deadline)
            || self
                .2
                .as_ref()
                .is_some_and(|parents| parents.iter().any(|c| c.check().is_err()))
        {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub writable: bool,
    pub durable: bool,
    pub seal: bool,
    pub variations: bool,
    pub partial_positions: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    ReadOnly,
    ReadWrite,
    CreateNew,
}
#[derive(Clone, Copy, Debug)]
pub struct ResourcePolicy {
    pub max_memory_bytes: u64,
    pub max_workers: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExchangeFormat {
    Pgn,
    CanonicalV1,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyReport {
    pub games: u64,
    pub issues: Vec<String>,
}

pub trait Snapshot: Send + Sync {
    fn id(&self) -> SnapshotId;
    fn header(&self, id: GameId) -> Result<Header>;
    fn game(&self, id: GameId, cancel: &Cancel) -> Result<Game>;
    fn query(&self, query: &Query, page: &PageRequest, cancel: &Cancel) -> Result<Page>;
    fn stream(&self, cancel: &Cancel, visitor: &mut dyn FnMut(Game) -> Result<()>) -> Result<()>;
    fn aggregate(
        &self,
        query: &Query,
        cancel: &Cancel,
    ) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>>;
    fn export(&self, format: ExchangeFormat, out: &mut dyn Write, cancel: &Cancel) -> Result<()>;
    fn verify(&self, cancel: &Cancel) -> Result<VerifyReport>;
}
pub trait Transaction {
    /// Allocates a fresh, never-reused source-local identity.
    fn insert(&mut self, game: Game) -> Result<GameId>;
    fn update(&mut self, game: Game) -> Result<()>;
    fn delete(&mut self, id: GameId) -> Result<()>;
    fn import(
        &mut self,
        format: ExchangeFormat,
        input: &mut dyn Read,
        cancel: &Cancel,
    ) -> Result<u64>;
    fn commit(self: Box<Self>) -> Result<SnapshotId>;
    fn rollback(self: Box<Self>) -> Result<()>;
}
pub trait Database: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn snapshot(&self) -> Result<Box<dyn Snapshot>>;
    fn begin_write(&self) -> Result<Box<dyn Transaction + '_>> {
        Err(Error::ReadOnly)
    }
    fn seal(&self, _snapshot: &dyn Snapshot, _destination: &Path, _cancel: &Cancel) -> Result<()> {
        Err(Error::Unsupported("seal"))
    }
}
pub trait Backend: Send + Sync {
    fn open(
        &self,
        path: &Path,
        mode: OpenMode,
        resources: ResourcePolicy,
    ) -> Result<Box<dyn Database>>;
}

pub mod pgn;

pub mod projection;
/// FEN cannot always express the variant (e.g. no castling rights). The
/// explicit Chess960 flag is authoritative in that case.
pub fn fen_with_variant(fen: &str, chess960: bool) -> Result<Board> {
    use gigachess::{Board96Fields, Color, Role};
    let b = gigachess::fen::parse_fen(fen).map_err(|e| Error::Invalid(e.to_string()))?;
    if b.is_chess960() == chess960 {
        b.to_board96().map_err(|e| Error::Invalid(e.to_string()))?;
        return Ok(b);
    }
    if !chess960 {
        return Err(Error::Invalid("FEN variant mismatch".into()));
    }
    let roles = [
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
        Role::King,
    ];
    let rights = b.castling_rights();
    Board::from_board96_fields(Board96Fields {
        roles: roles.map(|r| b.piece_bb(Color::Black, r) | b.piece_bb(Color::White, r)),
        colors: [b.occ_color(Color::Black), b.occ_color(Color::White)],
        kings: [b.king_square(Color::Black).0, b.king_square(Color::White).0],
        castling_rooks: std::array::from_fn(|i| {
            if rights & (1 << i) != 0 {
                b.castling_rook_square(i as u8).0
            } else {
                0
            }
        }),
        turn: b.turn(),
        rights,
        ep: b.en_passant().map_or(gigachess::types::NO_EP, |s| s.0),
        halfmove: b.halfmove_clock(),
        fullmove: b.fullmove_number(),
        chess960,
    })
    .map_err(|e| Error::Invalid(e.to_string()))
}
