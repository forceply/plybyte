#![forbid(unsafe_code)]
//! Versioned logical contracts; no physical storage assumptions.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
};

pub const CONTRACT_VERSION: u32 = 1;
pub use chessdb::record::*;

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
    Result(Fact<Score>),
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
    pub snapshot: Snapshot,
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

pub trait StorageSnapshot: Send + Sync {
    fn id(&self) -> Snapshot;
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
    fn commit(self: Box<Self>) -> Result<Snapshot>;
    fn rollback(self: Box<Self>) -> Result<()>;
}
pub trait Database: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn snapshot(&self) -> Result<Box<dyn StorageSnapshot>>;
    fn begin_write(&self) -> Result<Box<dyn Transaction + '_>> {
        Err(Error::ReadOnly)
    }
    fn seal(
        &self,
        _snapshot: &dyn StorageSnapshot,
        _destination: &Path,
        _cancel: &Cancel,
    ) -> Result<()> {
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

/// Interpret existing persisted legacy tournament flag bytes. This mapping is
/// owned by PlyByte's storage codec, not by ChessDB's semantic query contract.
pub fn stored_time_controls(flags: u8) -> chessdb::metadata::TimeControls {
    use chessdb::metadata::{TimeControl as T, TimeControls as Set};
    let mut classes = None;
    for (bit, class) in [
        (0x20, T::Blitz),
        (0x40, T::Rapid),
        (0x80, T::Correspondence),
    ] {
        if flags & bit != 0 {
            classes =
                Some(classes.map_or(Set::single(class), |s: Set| s.union(Set::single(class))));
        }
    }
    classes.unwrap_or(Set::single(T::Classical))
}

#[cfg(test)]
mod explicit_variant_tests {
    use super::*;
    #[test]
    fn explicit_variant_roundtrips_without_castling_rights() {
        let fen = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";
        let a = fen_with_variant(fen, false).unwrap();
        let b = fen_with_variant(fen, true).unwrap();
        assert_eq!(a.to_fen(), b.to_fen());
        assert!(!a.is_chess960());
        assert!(b.is_chess960());
        assert_ne!(a.to_board96().unwrap(), b.to_board96().unwrap());
        assert!(Start::Board96(b.to_board96().unwrap().to_vec())
            .board()
            .unwrap()
            .is_chess960());
    }
}
