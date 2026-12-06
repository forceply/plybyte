//! Unpublished shared-type proof of concept. Extracted from CBVault v0.4.0 (MIT).
#![forbid(unsafe_code)]
use gigachess::{Color, Role};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationError {
    Invalid(&'static str),
    Unsupported(&'static str),
}
/// What may stand on a square of a fragment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Man {
    /// A piece of a colour.
    Piece(Color, Role),
    /// Any man of a colour: the dialog's white or black joker.
    Any(Color),
}

impl Man {
    /// The man with its colour swapped.
    pub fn swapped(self) -> Man {
        match self {
            Man::Piece(c, r) => Man::Piece(c.other(), r),
            Man::Any(c) => Man::Any(c.other()),
        }
    }
}

/// One board of the page: men on squares (0 = a1 … 63 = h8).
///
/// On the "Or" and "Exclude" boards a square may hold several men.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fragment {
    /// The men and their squares.
    pub men: Vec<(u8, Man)>,
}

impl Fragment {
    /// Whether nothing is set on this board.
    pub fn is_empty(&self) -> bool {
        self.men.is_empty()
    }
}

/// How move numbers are assigned to positions during a position search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveNumbering {
    /// Use each position's game/FEN fullmove number: starts at the initial
    /// board's fullmove number and advances after each Black move.
    #[default]
    Fen,
    /// Number moves relative to the start of the record: the initial board and
    /// first move are labelled move 1 regardless of a custom FEN fullmove
    /// number, advancing after each Black move (preserving turn semantics).
    Relative,
}

/// The "Position" search predicate: a partial board that must stand on the
/// board within the bounded move window `first..=last`.
///
/// Defaults: empty boards, no mirror, moves 1 to 40, `length` 1,
/// [`MoveNumbering::Fen`], mainline only (`include_variations: false`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionQuery {
    /// The "Look for" board.
    pub look_for: Fragment,
    /// The "Or" board.
    pub or: Fragment,
    /// The "Exclude" board.
    pub exclude: Fragment,
    /// "Mirror: Horizontal": also look for the fragment reflected across the
    /// horizontal axis (ranks 1↔8), with the colours swapped.
    pub mirror_horizontal: bool,
    /// "Mirror: Vertical": also look for the fragment reflected across the
    /// vertical axis (files a↔h).
    pub mirror_vertical: bool,
    /// First counted move number (inclusive, >= 1).
    pub first: u16,
    /// "Length": how many consecutive counted positions (plies) within
    /// `first..=last` the fragment must stand in.
    pub length: u16,
    /// Last counted move number (inclusive, >= `first`).
    pub last: u16,
    /// Whether `first` and `last` refer to FEN fullmove numbers or
    /// record-relative move numbers.
    pub numbering: MoveNumbering,
    /// Also search variation branches (branch-local state; persistence never
    /// spans unrelated branches). Default `false` (main line only).
    pub include_variations: bool,
    /// "Sacrifice": unsupported without an independently specified algorithm.
    pub sacrifice: bool,
}

impl Default for PositionQuery {
    fn default() -> PositionQuery {
        PositionQuery {
            look_for: Fragment::default(),
            or: Fragment::default(),
            exclude: Fragment::default(),
            mirror_horizontal: false,
            mirror_vertical: false,
            first: 1,
            length: 1,
            last: 40,
            numbering: MoveNumbering::default(),
            include_variations: false,
            sacrifice: false,
        }
    }
}

impl PositionQuery {
    /// Checks the page is answerable, before any database I/O.
    pub fn validate(&self) -> Result<(), ValidationError> {
        use ValidationError::{Invalid, Unsupported};
        if self.sacrifice {
            return Err(Unsupported(
                "\"Sacrifice\": which sacrifices ChessBase finds is not established",
            ));
        }
        if self.look_for.is_empty() && self.or.is_empty() && self.exclude.is_empty() {
            return Err(Invalid(
                "a position search needs at least one man on a board",
            ));
        }
        let boards = [&self.look_for, &self.or, &self.exclude];
        if boards.iter().any(|b| b.men.iter().any(|&(sq, _)| sq > 63)) {
            return Err(Invalid("a square is outside the board"));
        }
        for (i, &(sq, _)) in self.look_for.men.iter().enumerate() {
            if self.look_for.men[..i].iter().any(|&(s, _)| s == sq) {
                return Err(Invalid("the \"Look for\" board has two men on one square"));
            }
        }
        if self.first == 0 || self.length == 0 || self.first > self.last {
            return Err(Invalid(
                "First, Length and Last need 1 <= First <= Last and Length >= 1",
            ));
        }
        Ok(())
    }
}

/// Native cancellation and range options; callbacks are borrowed.
#[derive(Clone, Copy, Default)]
pub struct SearchOptions<'a> {
    pub threads: usize,
    pub first: u32,
    pub last: u32,
    pub cancelled: Option<&'a (dyn Fn() -> bool + Sync)>,
}
/// Shared membership result; backend identity width stays native.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Membership<I> {
    pub ids: Vec<I>,
    pub records: u64,
    pub replayed: u64,
    pub failed: u64,
    pub complete: bool,
}
/// Optional generic trait. Native inherent/free functions remain available.
pub trait ReadSearch<Q> {
    type Id;
    type Error;
    fn search(&self, q: &Q, opts: SearchOptions<'_>) -> Result<Membership<Self::Id>, Self::Error>;
}

/// Reusable query primitives, not a storage/query planner.
pub mod matcher;

/// Experimental candidate for a unified public source-local identity.
/// Internal format slots remain private.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameId(pub u64);
impl From<u32> for GameId {
    fn from(v: u32) -> Self {
        Self(u64::from(v))
    }
}
impl TryFrom<GameId> for u32 {
    type Error = std::num::TryFromIntError;
    fn try_from(v: GameId) -> Result<Self, Self::Error> {
        u32::try_from(v.0)
    }
}

#[cfg(test)]
mod matcher_tests;

pub mod metadata;
pub mod text;

/// A branch-path pair is (zero-based replacement ply in its parent line,
/// zero-based sibling ordinal). Ply is absolute from the record start.
/// A next move is the canonical moves2 word; None denotes a terminal board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OccurrenceRef<'a> {
    pub game: GameId,
    pub variation: &'a [u32],
    pub ply: u32,
    pub next: Option<u16>,
}
impl OccurrenceRef<'_> {
    pub fn well_formed(&self) -> bool {
        self.variation.len().is_multiple_of(2)
            && self
                .variation
                .chunks_exact(2)
                .map(|p| u64::from(p[0]))
                .sum::<u64>()
                <= u64::from(self.ply)
    }
}
/// Borrowed game access may require reusable format-native scratch.
pub trait BorrowedRecords {
    type Error;
    type Scratch: Default;
    type Header<'a>
    where
        Self: 'a;
    type Record<'a>
    where
        Self: 'a;
    fn header(&self, id: GameId) -> Result<Self::Header<'_>, Self::Error>;
    fn record<'a>(
        &'a self,
        id: GameId,
        scratch: &'a mut Self::Scratch,
    ) -> Result<Self::Record<'a>, Self::Error>;
}

pub mod parse;

pub mod annotation;
pub mod events;
pub mod material;
pub mod query;

/// A line of canonical moves2 words, borrowed either from native mapped
/// little-endian bytes or reusable decoded words. The callback lifetime
/// is deliberately transient on both backends.
#[derive(Clone, Copy, Debug)]
pub struct VariationLine<'a>(LineWords<'a>);
#[derive(Clone, Copy, Debug)]
enum LineWords<'a> {
    LittleEndian(&'a [u8]),
    Native(&'a [u16]),
}
impl<'a> VariationLine<'a> {
    pub fn from_le_bytes(words: &'a [u8]) -> Result<Self, ValidationError> {
        if !words.len().is_multiple_of(2) {
            return Err(ValidationError::Invalid("odd moves2 line"));
        }
        Ok(Self(LineWords::LittleEndian(words)))
    }
    pub fn from_words(words: &'a [u16]) -> Self {
        Self(LineWords::Native(words))
    }
    pub fn len(self) -> usize {
        match self.0 {
            LineWords::LittleEndian(b) => b.len() / 2,
            LineWords::Native(w) => w.len(),
        }
    }
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
    pub fn moves(self) -> impl ExactSizeIterator<Item = u16> + DoubleEndedIterator + 'a {
        (0..self.len()).map(move |i| match self.0 {
            LineWords::LittleEndian(b) => u16::from_le_bytes([b[i * 2], b[i * 2 + 1]]),
            LineWords::Native(w) => w[i],
        })
    }
}
/// Backend-native variation access. Each callback receives a transient
/// branch path and line view, never an owned annotated game. Native
/// delivery order may differ; path identity is canonical, ordering is not
/// promised. A visitor error stops delivery; an error from the underlying
/// stream can follow an already delivered prefix.
pub trait BorrowedVariations: BorrowedRecords {
    fn visit_variations(
        &self,
        id: GameId,
        scratch: &mut Self::Scratch,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<(), Self::Error>,
    ) -> Result<(), Self::Error>;
}
#[cfg(test)]
mod variation_view_tests {
    use super::*;
    #[test]
    fn borrowed_native_and_mapped_words_are_identical() {
        let words = [12, 0xffff, 257];
        let bytes = [12, 0, 255, 255, 1, 1];
        assert_eq!(
            VariationLine::from_words(&words)
                .moves()
                .collect::<Vec<_>>(),
            words
        );
        assert_eq!(
            VariationLine::from_le_bytes(&bytes)
                .unwrap()
                .moves()
                .rev()
                .collect::<Vec<_>>(),
            vec![257, 0xffff, 12]
        );
        assert!(VariationLine::from_le_bytes(&[1]).is_err());
    }
}
