//! Provisional native material experiment. The board evaluator is the pinned
//! corrected CBVault contributor implementation, not a competing matcher.
//! The reachability proof deliberately over-approximates joint states.
#[doc(hidden)]
pub mod events;
mod semantics;
use crate::advanced::{FragmentSummary, MoveNumbering, Work};
use gigachess::{Board, Color, Move};
use plybyte_core::*;
pub use semantics::{Count, Material, MaterialQuery, PawnFlags, SideMaterial};

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: [i16; 12],
    pub max: [i16; 12],
    pub ever: [u64; 12],
    pub always: [u64; 12],
}
impl Bounds {
    pub(crate) fn from_full(s: &FragmentSummary) -> Self {
        let b = s.encode();
        Self {
            min: std::array::from_fn(|i| i16::from(b[192 + i])),
            max: std::array::from_fn(|i| i16::from(b[204 + i])),
            ever: std::array::from_fn(|i| {
                u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap())
            }),
            always: std::array::from_fn(|i| {
                u64::from_le_bytes(b[96 + i * 8..104 + i * 8].try_into().unwrap())
            }),
        }
    }
    pub(crate) fn intersect_early(&mut self, ever: [u64; 12]) {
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
#[derive(Clone, Debug)]
pub struct CompiledMaterial {
    query: MaterialQuery,
    matcher: Material,
}
impl CompiledMaterial {
    pub fn new(query: MaterialQuery) -> Result<Self> {
        query.validate()?;
        let matcher = Material::new(&query);
        Ok(Self { query, matcher })
    }
    pub fn query(&self) -> &MaterialQuery {
        &self.query
    }
    pub fn holds(&self, b: &Board) -> bool {
        self.matcher.holds(b)
    }
    pub fn standard_start(&self) -> bool {
        self.holds(&Board::startpos())
    }
    pub fn may_match(&self, b: &Bounds) -> bool {
        if b.min.iter().zip(b.max).any(|(l, h)| *l > h) {
            return false;
        }
        let q = &self.query;
        let overlap = |r: Option<Count>, lo: i16, hi: i16| {
            r.is_none_or(|c| i16::from(c.min) <= hi && i16::from(c.max) >= lo)
        };
        let orientation = |us: usize| {
            let (l, h) = b.counts(us);
            let (tl, th) = b.counts(1 - us);
            for i in 0..7 {
                let w = q.white.counts()[i];
                let black = q.black.counts()[i];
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
        if q.good_bishop || q.bad_bishop {
            if b.max[0] == 0 || b.max[6] == 0 || b.max[2] + b.max[8] == 0 {
                return false;
            }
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
    /// Mainline-only canonical material endpoints, with the same inclusive
    /// labels and initial-board rule as the existing fragment visitor.
    /// Input is already validated native moves2; the full checked control
    /// remains available via the independent fixture oracle.
    pub fn visit_mainline(
        &self,
        source: (GameId, &Start, &[u8]),
        occ: Occurrences,
        c: &Cancel,
        work: &mut Work,
        mut emit: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        let (id, start, words) = source;
        if !words.len().is_multiple_of(2) || words.len() / 2 > u32::MAX as usize {
            return Err(Error::Corrupt("material moves2 size".into()));
        }
        c.check()?;
        let mut b = start.board()?;
        let first = match self.query.numbering {
            MoveNumbering::Fen => u32::from(b.fullmove_number()),
            MoveNumbering::Relative => 1,
        };
        let mut next = first;
        let mut label = first;
        let mut run = 0u16;
        let mut hits = 0u64;
        for i in 0..=words.len() / 2 {
            c.check()?;
            if label > u32::from(self.query.last) {
                break;
            }
            work.positions_tested += 1;
            work.predicate_checks += 1;
            run = if self.holds(&b) {
                run.saturating_add(1)
            } else {
                0
            };
            let word = words
                .get(i * 2..i * 2 + 2)
                .map(|w| u16::from_le_bytes([w[0], w[1]]));
            if run >= self.query.length {
                emit(Hit {
                    game: id,
                    variation: vec![],
                    ply: i as u32,
                    next: word,
                })?;
                hits += 1;
                if occ == Occurrences::FirstPerGame {
                    return Ok(hits);
                }
            }
            if next > u32::from(self.query.last) || self.matcher.hopeless(&b) {
                break;
            }
            let Some(word) = word else {
                break;
            };
            let black = b.turn() == Color::Black;
            b.play_fast(Move::from_word(word))
                .map_err(|_| Error::Corrupt("material moves2".into()))?;
            work.moves_replayed += 1;
            label = next;
            if black {
                next += 1;
            }
        }
        c.check()?;
        Ok(hits)
    }
}

/// Internal experiment arms, not consumer planner choices.
#[derive(Clone, Copy, Debug)]
pub enum Plan {
    Replay,
    Summary,
    Early,
    Auto,
}
