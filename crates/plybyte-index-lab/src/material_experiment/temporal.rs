//! Private low-level temporal helpers; no public manoeuvre semantics.
use gigachess::{Board, Move, Role, Square};
use plybyte_core::{Error, Result};
use std::collections::VecDeque;

/// Piece identity within one replay tree. IDs are assigned from original
/// squares (1..=64), survive promotion and castling, and disappear on capture.
/// Clone this state at a fork. IDs are never database-global.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PieceTracks {
    squares: [u8; 64],
}
impl PieceTracks {
    pub fn new(board: &Board) -> Self {
        let occupied = board.occupied();
        Self {
            squares: std::array::from_fn(|i| {
                if occupied & (1u64 << i) != 0 {
                    i as u8 + 1
                } else {
                    0
                }
            }),
        }
    }
    pub fn at(&self, square: Square) -> Option<u8> {
        let id = self.squares[square.0 as usize];
        (id != 0).then_some(id)
    }
    fn occupied(&self) -> u64 {
        self.squares
            .iter()
            .enumerate()
            .fold(0, |mask, (i, &id)| mask | (u64::from(id != 0) << i))
    }
    /// Use actual before/after boards supplied by the canonical replay.
    /// Chess960 moves2 castling encodes king-to-own-rook. A rook/king may
    /// already be on its destination, so clear both sources before writing.
    pub fn advance(&mut self, before: &Board, word: u16, after: &Board) -> Result<()> {
        if self.occupied() != before.occupied() {
            return Err(Error::Corrupt("temporal identity start".into()));
        }
        let m = Move::from_word(word);
        let mut next = self.clone();
        if !m.is_null() {
            let from = m.from();
            let to = m.to();
            let mover = before
                .piece_at(from)
                .ok_or_else(|| Error::Corrupt("temporal move source".into()))?;
            if mover.color != before.turn() {
                return Err(Error::Corrupt("temporal mover colour".into()));
            }
            let id = next.squares[from.0 as usize];
            if mover.role == Role::King
                && before
                    .piece_at(to)
                    .is_some_and(|p| p.color == mover.color && p.role == Role::Rook)
            {
                let rook = next.squares[to.0 as usize];
                let rank = from.0 / 8 * 8;
                let kingside = to.0 > from.0;
                let king_to = rank + if kingside { 6 } else { 2 };
                let rook_to = rank + if kingside { 5 } else { 3 };
                next.squares[from.0 as usize] = 0;
                next.squares[to.0 as usize] = 0;
                next.squares[king_to as usize] = id;
                next.squares[rook_to as usize] = rook;
            } else {
                // The enemy occupancy delta also handles an off-target EP capture.
                let mut captured =
                    before.occ_color(mover.color.other()) & !after.occ_color(mover.color.other());
                while captured != 0 {
                    let square = captured.trailing_zeros() as usize;
                    next.squares[square] = 0;
                    captured &= captured - 1;
                }
                next.squares[from.0 as usize] = 0;
                next.squares[to.0 as usize] = id;
            }
        }
        if next.occupied() != after.occupied() {
            return Err(Error::Corrupt("temporal identity endpoint".into()));
        }
        *self = next;
        Ok(())
    }
}

/// Branch-local bounded-distance start-event history. Caller chooses event
/// meaning; this is not a manoeuvre query. Distances are plies, inclusive;
/// same-ply pairs are possible only if min is zero. Never grows beyond one
/// recorded start per ply in the active maximum-distance window.
#[derive(Clone, Debug)]
pub struct BoundedEvents {
    min: u32,
    max: u32,
    last: Option<u32>,
    starts: VecDeque<u32>,
}
impl BoundedEvents {
    pub fn new(min: u32, max: u32) -> Result<Self> {
        if min > max {
            return Err(Error::Invalid("temporal distance bounds".into()));
        }
        Ok(Self {
            min,
            max,
            last: None,
            starts: VecDeque::new(),
        })
    }
    pub fn advance(&mut self, ply: u32, start: bool) -> Result<()> {
        if self.last.is_some_and(|last| ply < last) {
            return Err(Error::Invalid("nonmonotonic temporal event".into()));
        }
        self.last = Some(ply);
        while self.starts.front().is_some_and(|&p| ply - p > self.max) {
            self.starts.pop_front();
        }
        if start && self.starts.back() != Some(&ply) {
            self.starts.push_back(ply);
        }
        Ok(())
    }
    /// Every eligible starting ply, not only the newest witness.
    pub fn eligible(&self) -> impl Iterator<Item = u32> + '_ {
        let ply = self.last.unwrap_or(0);
        self.starts
            .iter()
            .copied()
            .take_while(move |&p| ply - p >= self.min)
    }
}

/// A conservative necessary condition for a mainline sequence: each
/// requested position predicate must be individually reachable, and the
/// line must be long enough for the minimum total distance. No correlation,
/// ordering or branch compatibility is inferred from union summaries.
pub fn sequence_possible(
    summary: &crate::advanced::FragmentSummary,
    required: &[crate::advanced::CompiledFragment],
    mainline_plies: Option<u32>,
    minimum_span: u32,
) -> bool {
    mainline_plies.is_none_or(|n| n >= minimum_span)
        && required.iter().all(|p| summary.may_match(p))
}
