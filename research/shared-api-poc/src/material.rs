// SPDX-License-Identifier: MIT
// Copyright (c) 2026 cbvault Contributors. Material search by Tulio Vianna;
// corrections and bitboard optimization by Alexey Streltsov.
// Extracted from cbvault 252ea14d50392a7daf08a700238a60d17b584730; see LICENSE.
//! The "Material" page of ChessBase's search dialog: how many men of each kind
//! each side has, and the shape of the pawns, at some point of a game's main
//! line.
//!
//! [`MaterialCondition`] holds the page's boxes, as ChessBase's own help describes
//! them:
//!
//! - **Per side, a minimum and a maximum** of queens, rooks, bishops, knights,
//!   pawns, minor pieces (bishops and knights together) and the total, which
//!   counts the king and the pieces, pawns not included (as ChessBase counts
//!   it: "No pieces" with Total 1-1 finds the games without pieces). A box left empty accepts any
//!   number.
//! - **Per side, the pawn boxes** Doubled, Passed, Connected, Isolated and
//!   Backward: at least one pawn of the side is so, and their "!" forms: none
//!   is. Several boxes must all hold.
//! - **Ignore colours**: the sides may be swapped, pawn boxes included.
//! - **Difference**: Black's boxes hold Black's count minus White's.
//! - **Total**: White's boxes hold both sides together; Black's are unused.
//! - **Opposite / Even bishops**: each side has a single bishop, on squares of
//!   different / the same colour.
//! - **Good / Bad bishop**: a side has a bishop with most of its own pawns on
//!   the other colour and most of the enemy's on its own (good), or the
//!   reverse (bad). Both boxes: one side has a good bishop, the other a bad
//!   one.
//! - **Symmetric / Not symmetric**: the two sides have as many pawns on every
//!   file, or not.
//! - **Both wings / One wing**: there are pawns on files a-d and on e-h, or all
//!   pawns stand on one half.
//!
//! Temporal windows and persistence belong to PositionSearch, not this board predicate.
//!
//! "Tablebases", "Blocked" and "Not blocked" are refused: what ChessBase finds
//! with them is not established. For "Blocked", every reading tried (one side,
//! both sides, with captures, by any man) missed ChessBase's count on the Mega
//! Database 2026 by 7% or more.

use gigachess::{Board, Color, Role};

use crate::query::QueryError;

/// A minimum and a maximum, both inclusive. Negative values are meaningful
/// only for Black's boxes under [`MaterialCondition::difference`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count {
    /// The minimum.
    pub min: i8,
    /// The maximum.
    pub max: i8,
}

impl Count {
    /// Exactly `n`.
    pub fn exactly(n: i8) -> Count {
        Count { min: n, max: n }
    }

    #[inline]
    fn contains(self, n: i8) -> bool {
        self.min <= n && n <= self.max
    }
}

/// The pawn boxes of one side: `Some(true)` for the box ("at least one pawn
/// is"), `Some(false)` for its "!" form ("no pawn is"), `None` for neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PawnFlags {
    /// Two pawns of the side on one file.
    pub doubled: Option<bool>,
    /// A pawn no enemy pawn can stop: none ahead on its file or the next ones.
    pub passed: Option<bool>,
    /// A pawn with a pawn of the side on a neighbouring file.
    pub connected: Option<bool>,
    /// A pawn with no pawn of the side on the neighbouring files.
    pub isolated: Option<bool>,
    /// A pawn no pawn of its side beside or behind can defend, whose square
    /// in front an enemy pawn attacks.
    pub backward: Option<bool>,
}

impl PawnFlags {
    fn is_empty(&self) -> bool {
        *self == PawnFlags::default()
    }
}

/// One side's boxes. `None` accepts any number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SideMaterial {
    /// Queens.
    pub queens: Option<Count>,
    /// Rooks.
    pub rooks: Option<Count>,
    /// Bishops.
    pub bishops: Option<Count>,
    /// Knights.
    pub knights: Option<Count>,
    /// Pawns.
    pub pawns: Option<Count>,
    /// "Minor pieces": bishops and knights together.
    pub minors: Option<Count>,
    /// "Total": the king and the pieces, pawns not included.
    pub total: Option<Count>,
    /// The pawn boxes.
    pub pawn_flags: PawnFlags,
}

impl SideMaterial {
    fn counts(&self) -> [Option<Count>; 7] {
        [
            self.queens,
            self.rooks,
            self.bishops,
            self.knights,
            self.pawns,
            self.minors,
            self.total,
        ]
    }
}

/// The "Material" search predicate.
///
/// Defaults: every box empty and unticked. Windows are separate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialCondition {
    /// White's boxes.
    pub white: SideMaterial,
    /// Black's boxes.
    pub black: SideMaterial,
    /// "Ignore colours".
    pub ignore_colours: bool,
    /// "Difference": Black's boxes hold Black's count minus White's.
    pub difference: bool,
    /// "Total": White's boxes hold both sides together.
    pub total: bool,
    /// "Tablebases": refused, its meaning is not established.
    pub tablebases: bool,
    /// "Opposite bishops".
    pub opposite_bishops: bool,
    /// "Even bishops".
    pub even_bishops: bool,
    /// "Good bishop".
    pub good_bishop: bool,
    /// "Bad bishop".
    pub bad_bishop: bool,
    /// "Blocked": refused, no reading measured matches ChessBase.
    pub blocked: bool,
    /// "Not blocked": refused, ChessBase's two descriptions disagree.
    pub not_blocked: bool,
    /// "Symmetric".
    pub symmetric: bool,
    /// "Not symmetric".
    pub not_symmetric: bool,
    /// "Both wings".
    pub both_wings: bool,
    /// "One wing".
    pub one_wing: bool,
}

impl MaterialCondition {
    /// The material of `board`, exactly: ChessBase's "Position Setup" button.
    pub fn from_board(board: &Board) -> MaterialCondition {
        let side = |c: Color| {
            let n = |r: Role| Some(Count::exactly(board.piece_bb(c, r).count_ones() as i8));
            SideMaterial {
                queens: n(Role::Queen),
                rooks: n(Role::Rook),
                bishops: n(Role::Bishop),
                knights: n(Role::Knight),
                pawns: n(Role::Pawn),
                ..SideMaterial::default()
            }
        };
        MaterialCondition {
            white: side(Color::White),
            black: side(Color::Black),
            ..MaterialCondition::default()
        }
    }

    /// Checks the page is answerable, before any database I/O.
    pub fn validate(&self) -> Result<(), QueryError> {
        use QueryError::{Invalid, Unsupported};
        if self.tablebases {
            return Err(Unsupported(
                "\"Tablebases\": what ChessBase finds with it is not established",
            ));
        }
        if self.blocked {
            return Err(Unsupported(
                "\"Blocked\": no reading measured matches what ChessBase finds",
            ));
        }
        if self.not_blocked {
            return Err(Unsupported(
                "\"Not blocked\": ChessBase's descriptions of it disagree",
            ));
        }
        if self.total && self.difference {
            return Err(Invalid("Total and Difference exclude each other"));
        }
        // i8::MIN represents an open lower bound in the text parser.
        // Absolute ranges cannot explicitly require negative counts.
        let invalid_absolute = |c: Count| c.max < 0 || (c.min < 0 && c.min != i8::MIN);
        if self
            .white
            .counts()
            .into_iter()
            .flatten()
            .any(invalid_absolute)
            || (!self.total
                && !self.difference
                && self
                    .black
                    .counts()
                    .into_iter()
                    .flatten()
                    .any(invalid_absolute))
        {
            return Err(Invalid("negative absolute material count"));
        }
        let all = self.white.counts().into_iter().chain(self.black.counts());
        if all.flatten().any(|c| c.min > c.max) {
            return Err(Invalid("a material box has its minimum above its maximum"));
        }
        let pairs = [
            (
                self.opposite_bishops,
                self.even_bishops,
                "\"Opposite bishops\" and \"Even bishops\" exclude each other",
            ),
            (
                self.symmetric,
                self.not_symmetric,
                "\"Symmetric\" and \"Not symmetric\" exclude each other",
            ),
            (
                self.both_wings,
                self.one_wing,
                "\"Both wings\" and \"One wing\" exclude each other",
            ),
        ];
        if let Some((_, _, why)) = pairs.into_iter().find(|(a, b, _)| *a && *b) {
            return Err(Invalid(why));
        }
        Ok(())
    }
}

/// Conservative all-position count and square coverage. Never establishes membership.
/// Necessary-condition proof ported from P3 ade6e0a.
#[derive(Clone, Copy, Debug)]
pub struct MaterialBounds {
    pub min: [i16; 12],
    pub max: [i16; 12],
    pub ever: [u64; 12],
    pub always: [u64; 12],
}
impl MaterialBounds {
    pub fn intersect_early(&mut self, ever: [u64; 12]) {
        for (i, e) in ever.into_iter().enumerate() {
            self.ever[i] &= e;
            self.max[i] = self.max[i].min(e.count_ones() as i16);
        }
    }
    // Q,R,B,N,P,minor,non-pawn total. The king is one on every
    // legal board; actual king bounds also retain conservative custom starts.
    fn counts(&self, side: usize) -> ([i16; 7], [i16; 7]) {
        let project = |v: [i16; 12]| {
            let i = side * 6;
            let (p, n, b, r, q, k) = (v[i], v[i + 1], v[i + 2], v[i + 3], v[i + 4], v[i + 5]);
            [q, r, b, n, p, b + n, k + q + r + b + n]
        };
        (project(self.min), project(self.max))
    }
}
const FILE_A: u64 = 0x0101_0101_0101_0101;
const QUEEN_SIDE: u64 = 0x0f0f_0f0f_0f0f_0f0f;
const KING_SIDE: u64 = !QUEEN_SIDE;
const DARK: u64 = 0xaa55_aa55_aa55_aa55;
/// Index of a colour in the per-side arrays: White 0, Black 1.
const W: usize = 0;
const B: usize = 1;

/// The files of the pawns in `pawns`, one bit per file.
#[inline]
fn files(pawns: u64) -> u8 {
    let mut f = pawns;
    f |= f >> 32;
    f |= f >> 16;
    f |= f >> 8;
    f as u8
}

/// All adjacent-file squares on the same rank; never wrap at a/h.
#[inline]
fn neighbours(bits: u64) -> u64 {
    ((bits & !FILE_A) >> 1) | ((bits & !(FILE_A << 7)) << 1)
}

/// Fill along files, including the source squares.
#[inline]
fn fill_files(mut bits: u64, north: bool) -> u64 {
    if north {
        bits |= bits << 8;
        bits |= bits << 16;
        bits | (bits << 32)
    } else {
        bits |= bits >> 8;
        bits |= bits >> 16;
        bits | (bits >> 32)
    }
}

/// The squares `side`'s pawns attack.
#[inline]
fn pawn_attacks(pawns: u64, white: bool) -> u64 {
    let not_a = !FILE_A;
    let not_h = !(FILE_A << 7);
    if white {
        ((pawns & not_a) << 7) | ((pawns & not_h) << 9)
    } else {
        ((pawns & not_a) >> 9) | ((pawns & not_h) >> 7)
    }
}

/// Evaluate only requested pawn facts, with board-wide bit operations.
/// Geometry is independently checked against a square-coordinate oracle.
#[inline]
fn pawn_flags_hold(own: u64, enemy: u64, white: bool, flags: &PawnFlags) -> bool {
    let own_files = files(own);
    if let Some(want) = flags.doubled
        && (own.count_ones() > own_files.count_ones()) != want
    {
        return false;
    }
    if flags.connected.is_some() || flags.isolated.is_some() {
        let adjacent = (own_files << 1) | (own_files >> 1);
        if flags
            .connected
            .is_some_and(|want| want != (own_files & adjacent != 0))
            || flags
                .isolated
                .is_some_and(|want| want != (own_files & !adjacent != 0))
        {
            return false;
        }
    }
    if let Some(want) = flags.passed {
        // For White, enemy pawns strictly north of us exclude our square;
        // project enemy pawns south, then include adjacent files. Reverse
        // the directions for Black. The first shift excludes equal ranks.
        let ahead = if white { enemy >> 8 } else { enemy << 8 };
        let blocked = fill_files(ahead, !white);
        if (own & !(blocked | neighbours(blocked)) != 0) != want {
            return false;
        }
    }
    if let Some(want) = flags.backward {
        // A neighbouring friendly pawn on the same rank or behind may
        // defend us. Project that support forward, excluding our own file.
        let support = neighbours(fill_files(own, white));
        let attacks = pawn_attacks(enemy, !white);
        let attacked_stop = if white { attacks >> 8 } else { attacks << 8 };
        if (own & !support & attacked_stop != 0) != want {
            return false;
        }
    }
    true
}

/// Every count of one side: Q, R, B, N, P, minors, total.
type Counts = [i8; 7];

fn counts(board: &Board, c: Color) -> Counts {
    let n = |r: Role| board.piece_bb(c, r).count_ones() as i8;
    let (q, r, b, k, p) = (
        n(Role::Queen),
        n(Role::Rook),
        n(Role::Bishop),
        n(Role::Knight),
        n(Role::Pawn),
    );
    [q, r, b, k, p, b + k, 1 + q + r + b + k]
}

/// A [`MaterialCondition`] ready to test positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Material {
    query: MaterialCondition,
    white: [Option<Count>; 7],
    black: [Option<Count>; 7],
    shapes: bool,
}

impl Material {
    pub fn new(query: &MaterialCondition) -> Result<Self, QueryError> {
        query.validate()?;
        Ok(Self {
            query: query.clone(),
            white: query.white.counts(),
            black: query.black.counts(),
            shapes: !query.white.pawn_flags.is_empty() || !query.black.pawn_flags.is_empty(),
        })
    }

    /// Pure count and bishop-colour conditions are unchanged by quiet
    /// moves. Pawn geometry conditions also depend on pawn relocation.
    pub fn pawn_geometry_sensitive(&self) -> bool {
        let q = &self.query;
        self.shapes
            || q.good_bishop
            || q.bad_bishop
            || q.symmetric
            || q.not_symmetric
            || q.one_wing
            || q.both_wings
    }

    /// The count boxes with `us` as White and `them` as Black.
    fn count_boxes(&self, us: usize, counts: &[Counts; 2]) -> bool {
        let them = 1 - us;
        let q = &self.query;
        if q.total {
            let sum: Counts = std::array::from_fn(|i| counts[W][i] + counts[B][i]);
            if !self
                .white
                .iter()
                .zip(sum)
                .all(|(c, n)| c.is_none_or(|c| c.contains(n)))
            {
                return false;
            }
        } else {
            if !self
                .white
                .iter()
                .zip(counts[us])
                .all(|(c, n)| c.is_none_or(|c| c.contains(n)))
            {
                return false;
            }
            let black: Counts = if q.difference {
                std::array::from_fn(|i| counts[them][i] - counts[us][i])
            } else {
                counts[them]
            };
            if !self
                .black
                .iter()
                .zip(black)
                .all(|(c, n)| c.is_none_or(|c| c.contains(n)))
            {
                return false;
            }
        }
        true
    }

    /// The boxes of the right column, which name no side.
    fn structure(&self, board: &Board) -> bool {
        let q = &self.query;
        let pawns = [
            board.piece_bb(Color::White, Role::Pawn),
            board.piece_bb(Color::Black, Role::Pawn),
        ];
        let bishops = [
            board.piece_bb(Color::White, Role::Bishop),
            board.piece_bb(Color::Black, Role::Bishop),
        ];
        if q.opposite_bishops || q.even_bishops {
            if bishops[W].count_ones() != 1 || bishops[B].count_ones() != 1 {
                return false;
            }
            let same = (bishops[W] & DARK != 0) == (bishops[B] & DARK != 0);
            if same != q.even_bishops {
                return false;
            }
        }
        if q.good_bishop || q.bad_bishop {
            let kind = |side: usize| bishop_kinds(bishops[side], pawns[side], pawns[1 - side]);
            let (w, b) = (kind(W), kind(B));
            let ok = match (q.good_bishop, q.bad_bishop) {
                (true, true) => (w.0 && b.1) || (w.1 && b.0),
                (true, false) => w.0 || b.0,
                _ => w.1 || b.1,
            };
            if !ok {
                return false;
            }
        }
        if q.symmetric || q.not_symmetric {
            let symmetric = (0..8).all(|f| {
                let column = FILE_A << f;
                (pawns[W] & column).count_ones() == (pawns[B] & column).count_ones()
            });
            if symmetric != q.symmetric {
                return false;
            }
        }
        if q.both_wings || q.one_wing {
            let all = pawns[W] | pawns[B];
            let both = all & QUEEN_SIDE != 0 && all & KING_SIDE != 0;
            if (q.both_wings && !both) || (q.one_wing && (all == 0 || both)) {
                return false;
            }
        }
        true
    }

    /// Whether no later position can match: men are never added, pawns only
    /// turn into pieces.
    fn hopeless_for(&self, counts: &Counts, boxes: &[Option<Count>; 7]) -> bool {
        let pawns = counts[4];
        // Pawns never grow; the pieces and the total grow only by promotion.
        (0..4).any(|i| boxes[i].is_some_and(|c| counts[i] + pawns < c.min))
            || boxes[4].is_some_and(|c| pawns < c.min)
            || boxes[5].is_some_and(|c| counts[5] + pawns < c.min)
            || boxes[6].is_some_and(|c| counts[6] + pawns < c.min)
    }
}

/// Whether one of `bishops` is good / bad, by the majority rule of the help.
fn bishop_kinds(bishops: u64, own: u64, enemy: u64) -> (bool, bool) {
    let mut good = false;
    let mut bad = false;
    for colour in [DARK, !DARK] {
        if bishops & colour == 0 {
            continue;
        }
        let (own_on, own_n) = ((own & colour).count_ones(), own.count_ones());
        let (enemy_on, enemy_n) = ((enemy & colour).count_ones(), enemy.count_ones());
        // A strict majority of own pawns off / on the bishop's colour, and of
        // the enemy's on / off it.
        good |= 2 * (own_n - own_on) > own_n && 2 * enemy_on > enemy_n;
        bad |= 2 * own_on > own_n && 2 * (enemy_n - enemy_on) > enemy_n;
    }
    (good, bad)
}

impl Material {
    #[inline]
    pub fn holds(&self, board: &Board) -> bool {
        let counts = [counts(board, Color::White), counts(board, Color::Black)];
        let matches = |us: usize| {
            if !self.count_boxes(us, &counts) {
                return false;
            }
            if !self.shapes {
                return true;
            }
            let color = if us == W { Color::White } else { Color::Black };
            let own = board.piece_bb(color, Role::Pawn);
            let enemy = board.piece_bb(color.other(), Role::Pawn);
            pawn_flags_hold(own, enemy, us == W, &self.query.white.pawn_flags)
                && pawn_flags_hold(enemy, own, us != W, &self.query.black.pawn_flags)
        };
        if !(matches(W) || self.query.ignore_colours && matches(B)) {
            return false;
        }
        self.structure(board)
    }

    pub fn may_match_bounds(&self, b: &MaterialBounds) -> bool {
        if b.min.iter().zip(b.max).any(|(l, h)| *l > h) {
            return true;
        }
        let q = &self.query;
        let overlap = |r: Option<Count>, lo: i16, hi: i16| {
            r.is_none_or(|c| i16::from(c.min) <= hi && i16::from(c.max) >= lo)
        };
        let orientation = |us: usize| {
            let (l, h) = b.counts(us);
            let (tl, th) = b.counts(1 - us);
            for i in 0..7 {
                let w = self.white[i];
                let black = self.black[i];
                if q.total {
                    if !overlap(w, l[i] + tl[i], h[i] + th[i]) {
                        return false;
                    }
                } else {
                    if !overlap(w, l[i], h[i]) {
                        return false;
                    }
                    let (lo, hi) = if q.difference {
                        (tl[i] - h[i], th[i] - l[i])
                    } else {
                        (tl[i], th[i])
                    };
                    if !overlap(black, lo, hi) {
                        return false;
                    }
                }
            }
            // A positive pawn predicate implies at least one pawn;
            // doubled/connected imply at least two. Nothing is inferred
            // from an uncertain negative pawn property.
            let pawns = |side: usize, f: PawnFlags| {
                let need = if f.doubled == Some(true) || f.connected == Some(true) {
                    2
                } else if [f.passed, f.isolated, f.backward].contains(&Some(true)) {
                    1
                } else {
                    0
                };
                b.max[side * 6] >= need
            };
            pawns(us, q.white.pawn_flags) && pawns(1 - us, q.black.pawn_flags)
        };
        if !(orientation(0) || q.ignore_colours && orientation(1)) {
            return false;
        }
        if q.opposite_bishops || q.even_bishops {
            for i in [2, 8] {
                if b.min[i] > 1 || b.max[i] < 1 {
                    return false;
                }
            }
            const DARK: u64 = 0xaa55_aa55_aa55_aa55;
            let w = b.ever[2];
            let black = b.ever[8];
            let dark = w & DARK != 0;
            let light = w & !DARK != 0;
            let bd = black & DARK != 0;
            let bl = black & !DARK != 0;
            if q.opposite_bishops && !(dark && bl || light && bd)
                || q.even_bishops && !(dark && bd || light && bl)
            {
                return false;
            }
        }
        if (q.good_bishop || q.bad_bishop)
            && (b.max[0] == 0 || b.max[6] == 0 || b.max[2] + b.max[8] == 0)
        {
            return false;
        }
        let pawns = b.ever[0] | b.ever[6];
        const LEFT: u64 = 0x0f0f_0f0f_0f0f_0f0f;
        if q.both_wings && (pawns & LEFT == 0 || pawns & !LEFT == 0) {
            return false;
        }
        if q.one_wing {
            let a = b.always[0] | b.always[6];
            if pawns == 0 || a & LEFT != 0 && a & !LEFT != 0 {
                return false;
            }
        }
        if q.symmetric {
            const FILE: u64 = 0x0101_0101_0101_0101;
            for f in 0..8 {
                let col = FILE << f;
                if (b.always[0] & col).count_ones() > (b.ever[6] & col).count_ones()
                    || (b.always[6] & col).count_ones() > (b.ever[0] & col).count_ones()
                {
                    return false;
                }
            }
        }
        true
    }
    /// Conservative forward impossibility; promotions are included.
    /// Never use this positive-leaf bound to reject a negated predicate.
    pub fn hopeless(&self, board: &Board) -> bool {
        let q = &self.query;
        if q.total || q.difference {
            return false;
        }
        let counts = [counts(board, Color::White), counts(board, Color::Black)];
        let as_is = self.hopeless_for(&counts[W], &self.white)
            || self.hopeless_for(&counts[B], &self.black);
        let swapped = self.hopeless_for(&counts[B], &self.white)
            || self.hopeless_for(&counts[W], &self.black);
        as_is && (!q.ignore_colours || swapped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gigachess::fen::parse_fen;

    fn holds(q: &MaterialCondition, fen: &str) -> bool {
        Material::new(q).unwrap().holds(&parse_fen(fen).unwrap())
    }

    fn rook_endings() -> MaterialCondition {
        let side = SideMaterial {
            queens: Some(Count::exactly(0)),
            rooks: Some(Count::exactly(1)),
            minors: Some(Count::exactly(0)),
            ..SideMaterial::default()
        };
        MaterialCondition {
            white: side,
            black: side,
            ..MaterialCondition::default()
        }
    }

    #[test]
    fn counts_minors_and_total() {
        let q = rook_endings();
        assert!(holds(&q, "6k1/5ppp/8/8/8/8/r4PPP/R5K1 w - - 0 1"));
        assert!(
            !holds(&q, "6k1/5ppp/8/8/8/8/r4PPP/RB4K1 w - - 0 1"),
            "a white bishop"
        );
        let mut q = MaterialCondition::default();
        q.white.total = Some(Count::exactly(1));
        q.black.total = Some(Count::exactly(2));
        assert!(
            !holds(&q, "4k3/4p3/8/8/8/8/4P3/4K3 w - - 0 1"),
            "the black total is the king alone"
        );
        assert!(
            holds(&q, "4k3/4p3/8/8/8/8/4P3/4K1n1 w - - 0 1"),
            "king and knight, pawns not counted"
        );
    }

    #[test]
    fn ignore_colours_difference_and_total() {
        let mut q = MaterialCondition::default();
        q.white.rooks = Some(Count::exactly(1));
        q.black.rooks = Some(Count::exactly(0));
        let black_rook = "4k3/8/8/8/8/8/r7/4K3 w - - 0 1";
        assert!(!holds(&q, black_rook));
        q.ignore_colours = true;
        assert!(holds(&q, black_rook));

        // Black has a pawn for the exchange: a rook down, a pawn up.
        let mut q = MaterialCondition {
            difference: true,
            ..MaterialCondition::default()
        };
        q.black.rooks = Some(Count::exactly(-1));
        q.black.pawns = Some(Count::exactly(1));
        assert!(holds(&q, "4k3/pp6/8/8/8/8/P7/R3K3 w - - 0 1"));
        assert!(!holds(&q, "4k3/p7/8/8/8/8/P7/R3K3 w - - 0 1"));

        let mut q = MaterialCondition {
            total: true,
            ..MaterialCondition::default()
        };
        q.white.rooks = Some(Count::exactly(2));
        assert!(
            holds(&q, "4k3/8/8/8/8/8/r7/R3K3 w - - 0 1"),
            "one rook each makes two"
        );
    }

    #[test]
    fn pawn_boxes() {
        let side = |flags: PawnFlags| MaterialCondition {
            white: SideMaterial {
                pawn_flags: flags,
                ..SideMaterial::default()
            },
            ..MaterialCondition::default()
        };
        let yes = Some(true);
        let no = Some(false);
        // White: a2 (isolated, passed), c2 c3 (doubled), e4 backward-free.
        let fen = "4k3/8/8/8/8/2P5/P1P5/4K3 w - - 0 1";
        assert!(holds(
            &side(PawnFlags {
                doubled: yes,
                ..PawnFlags::default()
            }),
            fen
        ));
        assert!(holds(
            &side(PawnFlags {
                isolated: yes,
                passed: yes,
                ..PawnFlags::default()
            }),
            fen
        ));
        assert!(!holds(
            &side(PawnFlags {
                connected: yes,
                ..PawnFlags::default()
            }),
            fen
        ));
        assert!(holds(
            &side(PawnFlags {
                doubled: no,
                ..PawnFlags::default()
            }),
            "4k3/8/8/8/8/8/PP6/4K3 w - - 0 1"
        ));
        // d3 behind c4 and e4, d4 attacked by the black pawn on c5: backward.
        let backward = "4k3/8/8/2p5/2P1P3/3P4/8/4K3 w - - 0 1";
        assert!(holds(
            &side(PawnFlags {
                backward: yes,
                ..PawnFlags::default()
            }),
            backward
        ));
        let supported = "4k3/8/8/2p5/2P1P3/3P4/8/4K3 w - - 0 1".replace("2P1P3/3P4", "2PPP3/8");
        assert!(holds(
            &side(PawnFlags {
                backward: no,
                ..PawnFlags::default()
            }),
            &supported
        ));
    }

    #[test]
    fn backward_pawns_only_consider_adjacent_files() {
        let q = MaterialCondition {
            white: SideMaterial {
                pawn_flags: PawnFlags {
                    backward: Some(true),
                    ..PawnFlags::default()
                },
                ..SideMaterial::default()
            },
            ..MaterialCondition::default()
        };
        assert!(holds(&q, "4k3/8/8/2p5/2P1P3/3P3P/8/4K3 w - - 0 1"));
        assert!(!holds(&q, "4k3/8/8/2p5/4P3/2PP3P/8/4K3 w - - 0 1"));
        // The same geometry with colours and ranks reversed.
        let q = MaterialCondition {
            white: SideMaterial::default(),
            black: q.white,
            ..q
        };
        assert!(holds(&q, "4k3/8/3p3p/2p1p3/2P5/8/8/4K3 b - - 0 1"));
    }

    #[test]
    fn combined_total_keeps_colour_independent_pawn_boxes() {
        let mut q = MaterialCondition {
            total: true,
            ignore_colours: true,
            ..MaterialCondition::default()
        };
        q.white.pawns = Some(Count::exactly(2));
        q.white.pawn_flags.doubled = Some(true);
        let fen = "4k3/p7/p7/8/8/8/8/4K3 w - - 0 1";
        assert!(q.validate().is_ok());
        assert!(holds(&q, fen));
        q.ignore_colours = false;
        assert!(!holds(&q, fen));
        q.difference = true;
        assert!(q.validate().is_err());
    }

    #[test]
    fn signed_counts_and_open_absolute_ranges() {
        let mut q = MaterialCondition::default();
        q.white.pawns = Some(Count {
            min: i8::MIN,
            max: 8,
        });
        assert!(q.validate().is_ok());
        q.white.pawns = Some(Count::exactly(-1));
        assert!(q.validate().is_err());
        q.white.pawns = None;
        q.black.rooks = Some(Count::exactly(-1));
        assert!(q.validate().is_err());
        q.difference = true;
        assert!(q.validate().is_ok());
    }

    #[test]
    fn pawn_shapes_match_independent_coordinate_reference() {
        // The reference uses file/rank distances, not production masks/spans.
        fn reference(own: u64, enemy: u64, white: bool) -> [bool; 5] {
            let squares = |bb: u64| -> Vec<(i32, i32)> {
                (0..64)
                    .filter(|i| bb & (1u64 << i) != 0)
                    .map(|i| (i % 8, i / 8))
                    .collect()
            };
            let own = squares(own);
            let enemy = squares(enemy);
            let d = if white { 1 } else { -1 };
            let mut out = [false; 5];
            for &(f, r) in &own {
                let adjacent = |x: i32| (x - f).abs() == 1;
                let connected = own.iter().any(|&(x, _)| adjacent(x));
                out[0] |= own.iter().filter(|&&(x, _)| x == f).count() > 1;
                out[1] |= !enemy
                    .iter()
                    .any(|&(x, y)| (x - f).abs() <= 1 && d * (y - r) > 0);
                out[2] |= connected;
                out[3] |= !connected;
                out[4] |= !own.iter().any(|&(x, y)| adjacent(x) && d * (y - r) <= 0)
                    && enemy.iter().any(|&(x, y)| adjacent(x) && y == r + 2 * d);
            }
            out
        }
        let mut seed = 0x91f0_6812_468a_c51du64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..4096 {
            let own = random() & random() & 0x00ff_ffff_ffff_ff00;
            let enemy = random() & random() & !own & 0x00ff_ffff_ffff_ff00;
            for (own, enemy, white) in [(own, enemy, true), (enemy, own, false)] {
                let facts = reference(own, enemy, white);
                let flags = |mask: u8, invert: bool| {
                    let want = |i: usize| (mask & (1 << i) != 0).then_some(facts[i] ^ invert);
                    PawnFlags {
                        doubled: want(0),
                        passed: want(1),
                        connected: want(2),
                        isolated: want(3),
                        backward: want(4),
                    }
                };
                for mask in 0..32 {
                    assert!(
                        pawn_flags_hold(own, enemy, white, &flags(mask, false)),
                        "own={own:016x} enemy={enemy:016x} white={white} mask={mask}"
                    );
                    if mask != 0 {
                        assert!(
                            !pawn_flags_hold(own, enemy, white, &flags(mask, true)),
                            "negated facts: own={own:016x} enemy={enemy:016x} white={white} mask={mask}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn right_column() {
        let q = MaterialCondition {
            opposite_bishops: true,
            ..MaterialCondition::default()
        };
        assert!(
            holds(&q, "4k3/8/8/8/8/8/8/2B1Kb2 w - - 0 1"),
            "c1 is dark, f1 light"
        );
        assert!(!holds(
            &MaterialCondition {
                even_bishops: true,
                ..MaterialCondition::default()
            },
            "4k3/8/8/8/8/8/8/2B1Kb2 w - - 0 1"
        ));
        // White bishop on light squares, white pawns on dark, black on light.
        let good = "4k3/8/p1p5/8/1P1P4/8/8/4KB2 w - - 0 1";
        assert!(holds(
            &MaterialCondition {
                good_bishop: true,
                ..MaterialCondition::default()
            },
            good
        ));
        assert!(!holds(
            &MaterialCondition {
                bad_bishop: true,
                ..MaterialCondition::default()
            },
            good
        ));
        let blocked = "4k3/8/8/2pp4/2PP4/8/8/4K3 w - - 0 1";
        assert!(holds(
            &MaterialCondition {
                symmetric: true,
                ..MaterialCondition::default()
            },
            blocked
        ));
        assert!(holds(
            &MaterialCondition {
                one_wing: true,
                ..MaterialCondition::default()
            },
            blocked
        ));
        assert!(!holds(
            &MaterialCondition {
                both_wings: true,
                ..MaterialCondition::default()
            },
            blocked
        ));
    }

    #[test]
    fn hopeless_and_refusals() {
        let mut q = MaterialCondition::default();
        q.white.pawns = Some(Count { min: 3, max: 8 });
        let m = Material::new(&q).unwrap();
        assert!(m.hopeless(&parse_fen("4k3/8/8/8/8/8/PP6/4K3 w - - 0 1").unwrap()));
        assert!(!m.hopeless(&parse_fen("4k3/8/8/8/8/8/PPP5/4K3 w - - 0 1").unwrap()));
        assert!(q.validate().is_ok());
        q.white.rooks = Some(Count { min: 2, max: 1 });
        assert!(q.validate().is_err());
        for refused in [
            MaterialCondition {
                tablebases: true,
                ..MaterialCondition::default()
            },
            MaterialCondition {
                blocked: true,
                ..MaterialCondition::default()
            },
            MaterialCondition {
                not_blocked: true,
                ..MaterialCondition::default()
            },
        ] {
            assert!(matches!(
                refused.validate(),
                Err(crate::query::QueryError::Unsupported(_))
            ));
        }
    }
}
