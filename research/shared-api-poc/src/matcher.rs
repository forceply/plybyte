//! Experimental extraction of CBVault v0.4.0's compiled position matcher.
//! Original source: cbvault query/position.rs, contributor Tulio Vianna and
//! maintainer integration (MIT), revision 09326bbcd8232ac766ff0d5530d38267db956930.
//! Call Pattern::new only after validating the PositionQuery. Native replay
//! and branch traversal stay in the caller.
use super::{Fragment, Man, MoveNumbering, PositionQuery};
use gigachess::{Board, Color, Role};

/// One board compiled for one orientation: bitboards per colour and role
/// (`[colour][role]`, colours as `Color::index`) and per colour for jokers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Masks {
    pieces: [[u64; 6]; 2],
    any: [u64; 2],
}

impl Masks {
    fn of(fragment: &Fragment, flip_files: bool, flip_ranks: bool) -> Masks {
        let mut m = Masks::default();
        for &(sq, man) in &fragment.men {
            let mut sq = sq;
            if flip_files {
                sq ^= 7;
            }
            let man = if flip_ranks {
                sq ^= 56;
                man.swapped()
            } else {
                man
            };
            let bit = 1u64 << sq;
            match man {
                Man::Piece(c, r) => m.pieces[c.index()][r.index()] |= bit,
                Man::Any(c) => m.any[c.index()] |= bit,
            }
        }
        m
    }

    fn is_empty(&self) -> bool {
        self.any == [0; 2] && self.pieces.iter().all(|p| *p == [0; 6])
    }
}

const COLOURS: [Color; 2] = [Color::Black, Color::White];
const ROLES: [Role; 6] = [
    Role::Pawn,
    Role::Knight,
    Role::Bishop,
    Role::Rook,
    Role::Queen,
    Role::King,
];

/// A fragment in one orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Oriented {
    look_for: Masks,
    or: Option<Masks>,
    exclude: Masks,
}

impl Oriented {
    #[inline]
    fn holds(&self, board: &Board) -> bool {
        let mut any_or = self.or.is_none();
        for c in COLOURS {
            let i = c.index();
            let own = board.occ_color(c);
            if own & self.look_for.any[i] != self.look_for.any[i] || own & self.exclude.any[i] != 0
            {
                return false;
            }
            if let Some(or) = &self.or {
                any_or |= own & or.any[i] != 0;
            }
            for r in ROLES {
                let j = r.index();
                let (need, banned) = (self.look_for.pieces[i][j], self.exclude.pieces[i][j]);
                let or_bits = self.or.as_ref().map_or(0, |o| o.pieces[i][j]);
                if need | banned | or_bits == 0 {
                    continue;
                }
                let have = board.piece_bb(c, r);
                if have & need != need || have & banned != 0 {
                    return false;
                }
                any_or |= have & or_bits != 0;
            }
        }
        any_or
    }
}

/// A [`PositionQuery`] ready to test positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    orientations: Vec<Oriented>,
    first: u16,
    length: u16,
    last: u16,
    numbering: MoveNumbering,
    include_variations: bool,
}

impl Pattern {
    pub fn new(query: &PositionQuery) -> Pattern {
        debug_assert!(query.validate().is_ok());
        let mut orientations: Vec<Oriented> = Vec::with_capacity(4);
        let mut add = |flip_files: bool, flip_ranks: bool| {
            let or = Masks::of(&query.or, flip_files, flip_ranks);
            let o = Oriented {
                look_for: Masks::of(&query.look_for, flip_files, flip_ranks),
                or: (!or.is_empty()).then_some(or),
                exclude: Masks::of(&query.exclude, flip_files, flip_ranks),
            };
            // A symmetric fragment reflects onto itself: test it once.
            if !orientations.contains(&o) {
                orientations.push(o);
            }
        };
        add(false, false);
        // The axis is the one each box names: "Vertical" reflects the files
        // across the vertical axis, "Horizontal" the ranks (and colours)
        // across the horizontal one.
        if query.mirror_vertical {
            add(true, false);
        }
        if query.mirror_horizontal {
            add(false, true);
        }
        if query.mirror_horizontal && query.mirror_vertical {
            add(true, true);
        }
        Pattern {
            orientations,
            first: query.first,
            length: query.length,
            last: query.last,
            numbering: query.numbering,
            include_variations: query.include_variations,
        }
    }

    #[inline]
    pub fn include_variations(&self) -> bool {
        self.include_variations
    }

    #[inline]
    pub fn holds(&self, board: &Board) -> bool {
        self.orientations.iter().any(|o| o.holds(board))
    }
}

/// Follows a game's line(s) through a [`Pattern`].
#[derive(Clone, Copy, Debug)]
pub struct Tracker<'a> {
    pattern: &'a Pattern,
    run: u16,
    /// `Some` once the answer for the whole record is known.
    decided: Option<bool>,
}

impl<'a> Tracker<'a> {
    pub fn new(pattern: &'a Pattern) -> Tracker<'a> {
        Tracker {
            pattern,
            run: 0,
            decided: None,
        }
    }

    #[inline]
    pub fn numbering(&self) -> MoveNumbering {
        self.pattern.numbering
    }

    #[inline]
    pub fn run(&self) -> u16 {
        self.run
    }

    /// Restore branch-local persistence run when resuming a pending variation.
    #[inline]
    pub fn restore_branch(&mut self, run: u16) {
        self.run = run;
    }

    /// Evaluates the initial board at its configured starting move number.
    #[inline]
    pub fn start(&mut self, board: &Board, start_move: u16) {
        self.position(board, start_move);
    }

    /// Evaluates a position at `move_number` against the bounded window
    /// `first..=last`.
    #[inline]
    pub fn position(&mut self, board: &Board, move_number: u16) {
        if self.decided.is_some() {
            return;
        }
        if move_number < self.pattern.first {
            self.run = 0;
            return;
        }
        if move_number > self.pattern.last {
            if !self.pattern.include_variations {
                self.decided = Some(false);
            }
            self.run = 0;
            return;
        }
        if self.pattern.holds(board) {
            self.run = persistence(self.run, true);
            if self.run >= self.pattern.length {
                self.decided = Some(true);
            }
        } else {
            self.run = 0;
        }
    }

    /// The move to come is `next_move`: past `last` on a mainline-only search,
    /// no further counted position can follow.
    #[inline]
    pub fn passed(&mut self, next_move: u16) {
        if !self.pattern.include_variations
            && self.decided.is_none()
            && next_move > self.pattern.last
        {
            self.decided = Some(false);
        }
    }

    /// Whether the answer is known before the walk ends.
    #[inline]
    pub fn decided(&self) -> bool {
        self.decided.is_some()
    }

    /// Whether the fragment matched.
    #[inline]
    pub fn matched(&self) -> bool {
        self.decided == Some(true)
    }
}

/// P3's selective bitboard primitive. Lane order matches PlyByte's existing
/// conservative reachability summary: white roles, black roles, white and
/// black occupancy. Only the precompiled active lanes are read.
#[inline]
pub fn holds_lanes(
    board: &Board,
    required: &[u64; 14],
    alternatives: &[u64; 14],
    forbidden: &[u64; 14],
    active: &[usize],
    has_or: bool,
) -> bool {
    const COLORS: [Color; 2] = [Color::White, Color::Black];
    const ROLES: [Role; 6] = [
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
        Role::King,
    ];
    let mut or_match = !has_or;
    for &i in active {
        let have = if i < 12 {
            board.piece_bb(COLORS[i / 6], ROLES[i % 6])
        } else {
            board.occ_color(COLORS[i - 12])
        };
        if have & required[i] != required[i] || have & forbidden[i] != 0 {
            return false;
        }
        or_match |= have & alternatives[i] != 0;
    }
    or_match
}

/// One counted-position transition; callers restore run on branch entry.
/// The move label is the move just played, not the board's next fullmove.
#[inline]
pub fn persistence(run: u16, matched: bool) -> u16 {
    if matched {
        run.saturating_add(1)
    } else {
        0
    }
}
