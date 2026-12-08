//! Experimental canonical fragment membership contract, reconciled with CBVault ADR-009.
//! Deliberately separate from exact occurrence enumeration and physical record representation.
use super::*;
mod compact;
mod prefix;
pub use prefix::{
    MainlinePrefix, PrefixCatalog, PrefixFirst, PrefixResolution, PrefixVerdict, MAX_PREFIX_PLIES,
};
pub mod records;
pub use chessdb::{Man, MoveNumbering};
pub use compact::{EarlySummary, EARLY_LABELS};
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fragment(pub Vec<(u8, Man)>);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FragmentQuery {
    pub look_for: Fragment,
    pub either: Fragment,
    pub exclude: Fragment,
    pub horizontal: bool,
    pub vertical: bool,
    pub first: u16,
    pub last: u16,
    pub length: u16,
    pub numbering: MoveNumbering,
    pub scope: Scope,
}
impl Default for FragmentQuery {
    fn default() -> Self {
        Self {
            look_for: Fragment::default(),
            either: Fragment::default(),
            exclude: Fragment::default(),
            horizontal: false,
            vertical: false,
            first: 1,
            last: 40,
            length: 1,
            numbering: MoveNumbering::Fen,
            scope: Scope::Mainline,
        }
    }
}
fn invalid(s: &str) -> Error {
    Error::Invalid(s.into())
}
fn man_lane(m: Man) -> usize {
    let color = match m {
        Man::Piece(c, _) | Man::Any(c) => c,
    };
    let c = usize::from(color == Color::Black);
    match m {
        Man::Any(_) => 12 + c,
        Man::Piece(_, role) => 6 * c + ROLES.iter().position(|&r| r == role).unwrap(),
    }
}
fn masks(f: &[(u8, Man)], h: bool, v: bool) -> [u64; 14] {
    let mut a = [0; 14];
    for &(sq, man) in f {
        let m = if h {
            match man {
                Man::Piece(c, r) => Man::Piece(c.other(), r),
                Man::Any(c) => Man::Any(c.other()),
            }
        } else {
            man
        };
        a[man_lane(m)] |= 1u64 << (sq ^ (if h { 56 } else { 0 }) ^ (if v { 7 } else { 0 }));
    }
    a
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Orientation {
    required: [u64; 14],
    alternatives: [u64; 14],
    forbidden: [u64; 14],
    has_or: bool,
    active: Vec<usize>,
}
impl Orientation {
    // For exact evaluation lower=upper=actual. For candidate rejection, lower and
    // upper are conservative per-game always/ever masks, including joker unions.
    fn possible(&self, lower: &[u64; 14], upper: &[u64; 14]) -> bool {
        let mut or_match = !self.has_or;
        for &i in &self.active {
            if upper[i] & self.required[i] != self.required[i] || lower[i] & self.forbidden[i] != 0
            {
                return false;
            }
            or_match |= upper[i] & self.alternatives[i] != 0;
        }
        or_match
    }
}
fn lanes(pieces: [u64; 12]) -> [u64; 14] {
    let mut a = [0; 14];
    a[..12].copy_from_slice(&pieces);
    for c in 0..2 {
        a[12 + c] = pieces[c * 6..c * 6 + 6].iter().fold(0, |a, b| a | b);
    }
    a
}
#[derive(Clone, Copy, Debug)]
struct FragmentSettings {
    first: u16,
    last: u16,
    length: u16,
    numbering: MoveNumbering,
    scope: Scope,
    horizontal: bool,
    vertical: bool,
    has_exclude: bool,
}
#[derive(Clone, Debug)]
pub struct CompiledFragment {
    query: FragmentSettings,
    orientations: Vec<Orientation>,
    touches: [u64; 64],
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub positions_tested: u64,
    pub moves_replayed: u64,
    /// Actual full predicate evaluations, as opposed to logical tested boards.
    pub predicate_checks: u64,
    /// Moves avoided by an exact window bound or conservative false suffix.
    /// Counts only the new validated-mainline visitor's early decisions.
    pub moves_avoided: u64,
    pub touch_words_examined: u64,
}
impl CompiledFragment {
    pub fn new(q: FragmentQuery) -> Result<Self> {
        Self::compile_borrowed(
            &q.look_for.0,
            &q.either.0,
            &q.exclude.0,
            FragmentSettings {
                first: q.first,
                last: q.last,
                length: q.length,
                numbering: q.numbering,
                scope: q.scope,
                horizontal: q.horizontal,
                vertical: q.vertical,
                has_exclude: !q.exclude.0.is_empty(),
            },
        )
    }
    fn compile_borrowed(
        look: &[(u8, Man)],
        either: &[(u8, Man)],
        exclude: &[(u8, Man)],
        q: FragmentSettings,
    ) -> Result<Self> {
        if q.first == 0 || q.first > q.last || q.length == 0 {
            return Err(invalid("invalid inclusive fragment window or persistence"));
        }
        if [look, either, exclude].iter().all(|f| f.is_empty()) {
            return Err(invalid("empty fragment"));
        }
        if [look, either, exclude]
            .iter()
            .any(|f| f.iter().any(|(s, _)| *s >= 64))
        {
            return Err(invalid("fragment square outside board"));
        }
        let mut seen = 0u64;
        for &(s, _) in look {
            let bit = 1u64 << s;
            if seen & bit != 0 {
                return Err(invalid("multiple required men on one square"));
            }
            seen |= bit;
        }
        let mut orientations = vec![];
        for (h, v) in [(false, false), (true, false), (false, true), (true, true)] {
            if h && !q.horizontal || v && !q.vertical {
                continue;
            }
            let mut o = Orientation {
                required: masks(look, h, v),
                alternatives: masks(either, h, v),
                forbidden: masks(exclude, h, v),
                has_or: !either.is_empty(),
                active: vec![],
            };
            o.active = (0..14)
                .filter(|&i| o.required[i] | o.forbidden[i] | o.alternatives[i] != 0)
                .collect();
            if !orientations.contains(&o) {
                orientations.push(o);
            }
        }
        let relevant = orientations.iter().fold(0u64, |bits, o| {
            o.active.iter().fold(bits, |b, &i| {
                b | o.required[i] | o.alternatives[i] | o.forbidden[i]
            })
        });
        // For any packed from/to word, overestimate all squares that could
        // change. Ordinary moves/promotions affect from/to. A king-to-rook
        // castle can affect any square on its home rank (including 960);
        // an en-passant capture can additionally remove a pawn behind to.
        // No move geometry or legality is inferred from this table.
        let touches = std::array::from_fn(|from| {
            if relevant & (1u64 << from) != 0 {
                return u64::MAX;
            }
            let rank = from / 8;
            let row = 0xffu64 << (rank * 8);
            let mut to = relevant;
            if (rank == 0 || rank == 7) && relevant & row != 0 {
                to |= row;
            }
            if rank == 3 {
                to |= (relevant & row) >> 8;
            }
            if rank == 4 {
                to |= (relevant & row) << 8;
            }
            to
        });
        Ok(Self {
            query: q,
            orientations,
            touches,
        })
    }
    pub fn scope(&self) -> Scope {
        self.query.scope
    }
    /// A cheap plan hint, never a semantic proof about an individual game.
    /// Very short windows and broad initial patterns are cheaper to replay
    /// directly on the qualified ordinary corpus. A terminal predicate
    /// or selective metadata plan may override this performance hint.
    pub fn prefers_direct_replay(&self) -> bool {
        self.query.scope == Scope::Mainline
            && (self.query.last <= 2
                || (self.query.first == 1
                    && self.query.last <= 5
                    && self.holds(&Board::startpos())))
    }
    /// A standard start already qualifies; for first-hit mainline queries
    /// summary decoding usually costs more than the immediate proof.
    /// This is a cost hint only: custom starts still use exact replay.
    pub fn prefers_initial_first(&self, occurrences: Occurrences) -> bool {
        occurrences == Occurrences::FirstPerGame
            && self.query.scope == Scope::Mainline
            && self.query.first == 1
            && self.query.length == 1
            && self.holds(&Board::startpos())
    }
    /// Cost-only hint: bounded mainline first-hit searches can be cheaper
    /// to replay directly when summaries reject almost nothing.
    pub fn short_first_window(&self, occurrences: Occurrences) -> bool {
        occurrences == Occurrences::FirstPerGame
            && self.query.scope == Scope::Mainline
            && self.query.last <= 20
    }
    pub fn is_temporal(&self) -> bool {
        self.query.length > 1
            || self.query.first > 1
            || self.query.last < 40
            || self.query.scope == Scope::AllVariations
    }
    pub fn holds(&self, b: &Board) -> bool {
        self.orientations.iter().any(|o| {
            chessdb::matcher::holds_lanes(
                b,
                &o.required,
                &o.alternatives,
                &o.forbidden,
                &o.active,
                o.has_or,
            )
        })
    }
    /// Mainline-only visitor on an exact-sized borrowed moves2 byte stream.
    /// The next word is read before emitting an endpoint, including at the
    /// inclusive window boundary. No Node or annotation allocation.
    pub fn visit_mainline_bytes(
        &self,
        source: (GameId, &Start, &[u8]),
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut Work,
        mut emit: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        let (id, start, words) = source;
        if self.query.scope != Scope::Mainline
            || !words.len().is_multiple_of(2)
            || words.len() / 2 > u32::MAX as usize
        {
            return Err(invalid("mainline bytes/scope"));
        }
        c.check()?;
        let mut board = start.board()?;
        let mut number = match self.query.numbering {
            MoveNumbering::Fen => u32::from(board.fullmove_number()),
            MoveNumbering::Relative => 1,
        };
        let mut run = self.evaluate(&board, number, 0, work);
        let mut count = 0;
        for (ply, word) in words.chunks_exact(2).enumerate() {
            c.check()?;
            let word = u16::from_le_bytes([word[0], word[1]]);
            if run >= self.query.length {
                emit(Hit {
                    game: id,
                    variation: vec![],
                    ply: ply as u32,
                    next: Some(word),
                })?;
                count += 1;
                if occurrences == Occurrences::FirstPerGame {
                    return Ok(count);
                }
            }
            if number > u32::from(self.query.last) {
                return Ok(count);
            }
            let black = board.turn() == Color::Black;
            // The fast checked GigaChess path skips hash and checker caches.
            // Neither is observed by this pure piece-square visitor.
            board
                .play_fast(Move::from_word(word))
                .map_err(|_| Error::Corrupt("illegal moves2".into()))?;
            work.moves_replayed += 1;
            run = self.evaluate(&board, number, run, work);
            if black {
                number += 1;
            }
        }
        if run >= self.query.length {
            emit(Hit {
                game: id,
                variation: vec![],
                ply: (words.len() / 2) as u32,
                next: None,
            })?;
            count += 1;
        }
        c.check()?;
        Ok(count)
    }
    #[inline]
    fn touches_query(&self, word: u16) -> bool {
        word != Move::NULL.word()
            && self.touches[usize::from(word & 63)] & (1u64 << ((word >> 6) & 63)) != 0
    }

    /// Native validated-record search path. The ordinary checked visitor is
    /// retained as an oracle. This path may skip an irrelevant suffix or
    /// infeasible window, so it is not a replacement for full stream validation.
    /// Every actually replayed move is still checked by GigaChess.
    pub fn visit_validated_mainline_bytes(
        &self,
        source: (GameId, &Start, &[u8]),
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut Work,
        emit: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        if self.query.scope != Scope::Mainline {
            return Err(invalid("mainline bytes/scope"));
        }
        self.visit_validated_branchless_bytes(source, occurrences, c, work, emit)
    }

    /// For an all-variation query the caller must establish absence of
    /// alternate branches in the pinned, validated record.
    pub fn visit_validated_branchless_bytes(
        &self,
        source: (GameId, &Start, &[u8]),
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut Work,
        mut emit: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        let (id, start, words) = source;
        if !words.len().is_multiple_of(2) || words.len() / 2 > u32::MAX as usize {
            return Err(invalid("mainline bytes"));
        }
        c.check()?;
        let mut board = start.board()?;
        let initial = match self.query.numbering {
            MoveNumbering::Fen => i64::from(board.fullmove_number()),
            MoveNumbering::Relative => 1,
        };
        let black = i64::from(board.turn() == Color::Black);
        // Initial board has the FEN/relative initial label. A move
        // endpoint inherits the label of the move just played. For p>0
        // label=initial+floor((p-1+black)/2), including null moves.
        let len = words.len() / 2;
        let lo = if i64::from(self.query.first) <= initial {
            0
        } else {
            (2 * (i64::from(self.query.first) - initial) + 1 - black) as usize
        };
        let hi = if i64::from(self.query.last) < initial {
            -1
        } else {
            2 * (i64::from(self.query.last) - initial) + 2 - black
        };
        if hi < 0
            || lo > len
            || lo > hi as usize
            || (len.min(hi as usize) - lo + 1) < usize::from(self.query.length)
        {
            work.moves_avoided += len as u64;
            return Ok(0);
        }
        let hi = len.min(hi as usize);
        let mut last_touch = hi;
        // All-occurrence long windows cannot stop at the first match.
        // Scan backwards only until the last potentially relevant move.
        // This permits exact early rejection of a remaining false suffix.
        if occurrences == Occurrences::All && hi >= 16 {
            last_touch = 0;
            for (i, w) in words[..hi * 2].chunks_exact(2).enumerate().rev() {
                if i % 256 == 0 {
                    c.check()?;
                }
                work.touch_words_examined += 1;
                if self.touches_query(u16::from_le_bytes([w[0], w[1]])) {
                    last_touch = i + 1;
                    break;
                }
            }
        }
        let mut dirty = true;
        let mut holds = false;
        let mut run = 0u16;
        let mut count = 0;
        for ply in 0..=hi {
            c.check()?;
            if ply >= lo {
                work.positions_tested += 1;
                if dirty {
                    holds = self.holds(&board);
                    dirty = false;
                    work.predicate_checks += 1;
                }
                run = if holds { run.saturating_add(1) } else { 0 };
                if run >= self.query.length {
                    let next = words
                        .get(ply * 2..ply * 2 + 2)
                        .map(|w| u16::from_le_bytes([w[0], w[1]]));
                    emit(Hit {
                        game: id,
                        variation: vec![],
                        ply: ply as u32,
                        next,
                    })?;
                    count += 1;
                    if occurrences == Occurrences::FirstPerGame {
                        return Ok(count);
                    }
                }
                if (!holds && ply >= last_touch)
                    || usize::from(run) + hi - ply < usize::from(self.query.length)
                {
                    work.moves_avoided += (hi - ply) as u64;
                    return Ok(count);
                }
            }
            if ply == hi {
                break;
            }
            let w = &words[ply * 2..ply * 2 + 2];
            let word = u16::from_le_bytes([w[0], w[1]]);
            board
                .play_fast(Move::from_word(word))
                .map_err(|_| Error::Corrupt("illegal moves2".into()))?;
            work.moves_replayed += 1;
            dirty |= self.touches_query(word);
        }
        c.check()?;
        Ok(count)
    }
    pub(super) fn possible(&self, ever: [u64; 12], always: [u64; 12]) -> bool {
        let upper = lanes(ever);
        let lower = lanes(always);
        self.orientations.iter().any(|o| o.possible(&lower, &upper))
    }
    fn evaluate(&self, b: &Board, label: u32, run: u16, work: &mut Work) -> u16 {
        if label < u32::from(self.query.first) || label > u32::from(self.query.last) {
            return 0;
        }
        work.positions_tested += 1;
        work.predicate_checks += 1;
        chessdb::matcher::persistence(run, self.holds(b))
    }

    /// Visit matching occurrence endpoints in canonical mainline-first order.
    /// A run qualifies on its Length-th board and every continuing match;
    /// branch roots inherit their already-counted streak without incrementing it.
    /// A branch-root alternate next move is a distinct occurrence if that root
    /// already qualifies. This is an extension beyond CBVault game membership.
    pub fn visit_hits(
        &self,
        g: &Game,
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut Work,
        visitor: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        c.check()?;
        if g.line.moves.len() != g.header.mainline_plies as usize {
            return Err(Error::Corrupt("ply count".into()));
        }
        self.line_hits(
            (g.header.id, &g.start, &g.line),
            occurrences,
            c,
            work,
            false,
            visitor,
        )
    }
    /// A validated native move tree, without unrelated game header or
    /// annotation fields. The pure placement matcher never reads cached
    /// hashes/checkers; full checked replay remains the independent control.
    pub fn visit_validated_line_hits(
        &self,
        source: (GameId, &Start, &Line),
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut Work,
        visitor: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        self.line_hits(source, occurrences, c, work, true, visitor)
    }
    fn line_hits(
        &self,
        source: (GameId, &Start, &Line),
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut Work,
        validated: bool,
        mut visitor: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        c.check()?;
        let (id, start, line) = source;
        let b = start.board()?;
        let number = match self.query.numbering {
            MoveNumbering::Fen => u32::from(b.fullmove_number()),
            MoveNumbering::Relative => 1,
        };
        let run = self.evaluate(&b, number, 0, work);
        let mut count = 0u64;
        let mut walker = FragmentWalker {
            pattern: self,
            id,
            validated,
            c,
            work,
            emit: |hit| {
                visitor(hit)?;
                count = count
                    .checked_add(1)
                    .ok_or_else(|| invalid("fragment occurrence count overflow"))?;
                Ok(occurrences == Occurrences::All)
            },
        };
        walker.line(
            b,
            line,
            BranchState {
                next: number,
                run,
                base: 0,
            },
            &[],
        )?;
        c.check()?;
        Ok(count)
    }
    pub fn matches(&self, g: &Game, c: &Cancel, work: &mut Work) -> Result<bool> {
        Ok(self.visit_hits(g, Occurrences::FirstPerGame, c, work, |_| Ok(()))? != 0)
    }
}
#[derive(Clone, Copy)]
struct BranchState {
    next: u32,
    run: u16,
    base: u32,
}
struct FragmentWalker<'a, F> {
    pattern: &'a CompiledFragment,
    id: GameId,
    validated: bool,
    c: &'a Cancel,
    work: &'a mut Work,
    emit: F,
}
impl<F: FnMut(Hit) -> Result<bool>> FragmentWalker<'_, F> {
    fn line(
        &mut self,
        mut b: Board,
        line: &Line,
        state: BranchState,
        path: &[u32],
    ) -> Result<bool> {
        if path.len() > 256 {
            return Err(invalid("fragment variation depth"));
        }
        let BranchState {
            mut next,
            mut run,
            base,
        } = state;
        let mut branches = vec![];
        for (i, node) in line.moves.iter().enumerate() {
            self.c.check()?;
            let i = u32::try_from(i).map_err(|_| invalid("fragment ply overflow"))?;
            let ply = base
                .checked_add(i)
                .ok_or_else(|| invalid("fragment ply overflow"))?;
            if run >= self.pattern.query.length
                && !(self.emit)(Hit {
                    game: self.id,
                    variation: path.to_vec(),
                    ply,
                    next: Some(node.word),
                })?
            {
                return Ok(false);
            }
            if self.pattern.query.scope == Scope::AllVariations && !node.alternatives.is_empty() {
                branches.push((
                    b,
                    BranchState {
                        next,
                        run,
                        base: ply,
                    },
                    i,
                    &node.alternatives,
                ));
            }
            if next > u32::from(self.pattern.query.last) {
                // Root/last eligible position already emitted. Preserve its
                // alternate edges but never decode the next out-of-window move.
                return self.branches(branches, path);
            }
            let black = b.turn() == Color::Black;
            if self.validated {
                b.play_fast(Move::from_word(node.word))
                    .map_err(|_| Error::Corrupt("illegal variation moves2".into()))?;
            } else {
                play(&mut b, node.word)?;
            }
            self.work.moves_replayed += 1;
            run = self.pattern.evaluate(&b, next, run, self.work);
            if black {
                next += 1;
            }
        }
        let ply = base
            .checked_add(
                u32::try_from(line.moves.len()).map_err(|_| invalid("fragment ply overflow"))?,
            )
            .ok_or_else(|| invalid("fragment ply overflow"))?;
        if run >= self.pattern.query.length
            && !(self.emit)(Hit {
                game: self.id,
                variation: path.to_vec(),
                ply,
                next: None,
            })?
        {
            return Ok(false);
        }
        self.branches(branches, path)
    }
    fn branches(
        &mut self,
        branches: Vec<(Board, BranchState, u32, &Vec<Line>)>,
        path: &[u32],
    ) -> Result<bool> {
        for (b, state, i, alts) in branches {
            for (j, alt) in alts.iter().enumerate() {
                self.c.check()?;
                let mut p = path.to_vec();
                p.extend([
                    i,
                    u32::try_from(j).map_err(|_| invalid("fragment alternative overflow"))?,
                ]);
                if !self.line(b, alt, state, &p)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}
/// Storage-neutral, conservative all-variation game summary. Version 1 payload
/// matches the existing 217-byte reach record; the owning store versions its schema.
#[derive(Clone, Debug)]
pub struct FragmentSummary(reach::Reach);
impl FragmentSummary {
    pub const VERSION: u32 = 1;
    pub const BYTES: usize = 217;
    pub fn build(g: &Game, c: &Cancel) -> Result<Self> {
        let mut r = reach::Reach::default();
        walk(g, Scope::AllVariations, c, |k, _| {
            r.observe(&k);
            Ok(())
        })?;
        Ok(Self(r))
    }
    pub fn encode(&self) -> [u8; 217] {
        self.0.encode()
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        Ok(Self(reach::Reach::decode(bytes)?))
    }
    pub fn may_match(&self, fragment: &CompiledFragment) -> bool {
        self.0.fragment_possible(fragment)
    }
}
/// Isolated 56-byte conservative structural screen, inspired by the
/// specialized footprint evaluated in Brett, not its wire format.
/// Six pawn/knight/bishop reachability planes and the two home-rank
/// always-pawn subsets. Unrepresented facts remain unknown, never false.
#[doc(hidden)]
pub struct ExperimentalStructural56([u64; 7]);
impl ExperimentalStructural56 {
    pub fn from_full(full: &FragmentSummary) -> Self {
        let bytes = full.encode();
        let word = |i: usize| u64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap());
        Self([
            word(0),
            word(1),
            word(2),
            word(6),
            word(7),
            word(8),
            (word(12) & 0xff00) | (word(18) & 0x00ff000000000000),
        ])
    }
    pub fn may_match(&self, fragment: &CompiledFragment) -> bool {
        let mut upper = [u64::MAX; 12];
        let mut lower = [0; 12];
        upper[..3].copy_from_slice(&self.0[..3]);
        upper[6..9].copy_from_slice(&self.0[3..6]);
        lower[0] = self.0[6] & 0xff00;
        lower[6] = self.0[6] & 0x00ff000000000000;
        fragment.possible(upper, lower)
    }
}

/// Membership-only experimental query with existing composable metadata filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plan {
    #[default]
    Auto,
    Replay,
    ReachScan,
    MetadataFirst,
    Inverted,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Diagnostics {
    pub plan: Plan,
    pub sampled_summaries: u64,
    pub sampled_possible: u64,
    pub records: u64,
    pub summaries: u64,
    pub headers: u64,
    pub bodies: u64,
    pub matches: u64,
    pub work: Work,
}
pub fn replay_memberships<'a>(
    games: impl IntoIterator<Item = &'a Game>,
    fragment: &CompiledFragment,
    f: &Filter,
    c: &Cancel,
) -> Result<(Vec<GameId>, Diagnostics)> {
    let mut d = Diagnostics {
        plan: Plan::Replay,
        ..Default::default()
    };
    let mut ids = vec![];
    for g in games {
        c.check()?;
        d.headers += 1;
        if !filter(&g.header, f) {
            continue;
        }
        d.bodies += 1;
        if fragment.matches(g, c, &mut d.work)? {
            ids.push(g.header.id);
        }
    }
    ids.sort_unstable();
    ids.dedup();
    d.matches = ids.len() as u64;
    Ok((ids, d))
}

/// Parse CBVault's compact human-facing fragment syntax; typed callers can
/// construct Fragment directly. Empty boards are allowed individually.
pub fn parse_fragment(text: &str) -> Result<Fragment> {
    let mut men = vec![];
    for token in text
        .split(|c: char| c.is_ascii_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
    {
        let b = token.as_bytes();
        if b.len() < 3 || b.len() % 2 != 1 {
            return Err(invalid("invalid fragment token"));
        }
        let color = if b[0].is_ascii_uppercase() {
            Color::White
        } else {
            Color::Black
        };
        let man = match b[0].to_ascii_lowercase() {
            b'p' => Man::Piece(color, Role::Pawn),
            b'n' => Man::Piece(color, Role::Knight),
            b'b' => Man::Piece(color, Role::Bishop),
            b'r' => Man::Piece(color, Role::Rook),
            b'q' => Man::Piece(color, Role::Queen),
            b'k' => Man::Piece(color, Role::King),
            b'x' => Man::Any(color),
            _ => return Err(invalid("unknown fragment man")),
        };
        for pair in b[1..].chunks_exact(2) {
            let file = pair[0].to_ascii_lowercase();
            let rank = pair[1];
            if !(b'a'..=b'h').contains(&file) || !(b'1'..=b'8').contains(&rank) {
                return Err(invalid("invalid square"));
            }
            men.push(((rank - b'1') * 8 + file - b'a', man));
        }
    }
    Ok(Fragment(men))
}

/// Borrow the native occurrence's existing branch path; no second vector.
pub fn occurrence_ref(hit: &Hit) -> chessdb::OccurrenceRef<'_> {
    chessdb::OccurrenceRef {
        game: hit.game,
        variation: &hit.variation,
        ply: hit.ply,
        next: hit.next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(pgn: &str) -> Game {
        let mut g = None;
        plybyte_core::pgn::read_pgn(
            std::io::Cursor::new(pgn.as_bytes()),
            &Cancel::default(),
            |v| {
                g = Some(v);
                Ok(())
            },
        )
        .unwrap();
        g.unwrap()
    }
    fn sq(s: &str) -> u8 {
        let b = s.as_bytes();
        (b[1] - b'1') * 8 + b[0] - b'a'
    }
    fn f(s: &str, c: Color, r: Role) -> Fragment {
        Fragment(vec![(sq(s), Man::Piece(c, r))])
    }
    fn hit(g: &Game, q: FragmentQuery) -> bool {
        CompiledFragment::new(q)
            .unwrap()
            .matches(g, &Cancel::default(), &mut Work::default())
            .unwrap()
    }
    #[test]
    fn exact_window_initial_final_and_custom_black() {
        let g = game("1. e4 e5 2. Nf3 *");
        let q = FragmentQuery {
            look_for: f("f3", Color::White, Role::Knight),
            last: 1,
            ..Default::default()
        };
        assert!(!hit(&g, q.clone()));
        assert!(hit(
            &g,
            FragmentQuery {
                first: 2,
                last: 2,
                ..q
            }
        ));
        let q = FragmentQuery {
            look_for: f("e2", Color::White, Role::Pawn),
            last: 1,
            ..Default::default()
        };
        assert!(hit(&game("*"), q.clone()));
        assert!(!hit(&g, FragmentQuery { length: 2, ..q }));
        let g =
            game("[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 b - - 0 10\"]\n\n10... Kd8 11. e4 *");
        let q = FragmentQuery {
            look_for: f("e4", Color::White, Role::Pawn),
            first: 10,
            last: 10,
            ..Default::default()
        };
        assert!(!hit(&g, q.clone()));
        assert!(hit(
            &g,
            FragmentQuery {
                first: 11,
                last: 11,
                ..q.clone()
            }
        ));
        assert!(!hit(
            &g,
            FragmentQuery {
                first: 1,
                last: 1,
                numbering: MoveNumbering::Relative,
                ..q.clone()
            }
        ));
        assert!(hit(
            &g,
            FragmentQuery {
                first: 2,
                last: 2,
                numbering: MoveNumbering::Relative,
                ..q
            }
        ));
    }
    #[test]
    fn null_moves_and_mirror_union() {
        let mut g = game("1. e4 e5 2. Nf3 Nf6 *");
        g.line.moves[2].word = Move::NULL.word();
        let mut board = g.start.board().unwrap();
        play(&mut board, g.line.moves[0].word).unwrap();
        play(&mut board, g.line.moves[1].word).unwrap();
        play(&mut board, Move::NULL.word()).unwrap();
        assert_eq!(board.fullmove_number(), 2);
        play(&mut board, Move::NULL.word()).unwrap();
        assert_eq!(board.fullmove_number(), 3);
        let q = FragmentQuery {
            look_for: f("f6", Color::Black, Role::Knight),
            first: 2,
            last: 2,
            ..Default::default()
        };
        assert!(hit(&g, q.clone()));
        assert!(!hit(
            &g,
            FragmentQuery {
                first: 3,
                last: 3,
                ..q
            }
        ));
        let g = game("[SetUp \"1\"]\n[FEN \"7k/8/8/8/8/8/8/4K3 w - - 0 1\"]\n\n1. Kd1 *");
        let q = FragmentQuery {
            look_for: f("e1", Color::White, Role::King),
            last: 1,
            length: 2,
            ..Default::default()
        };
        assert!(!hit(&g, q.clone()));
        assert!(hit(
            &g,
            FragmentQuery {
                vertical: true,
                ..q
            }
        ));
    }
    #[test]
    fn branch_local_persistence_and_window() {
        let g = game("1. e4 e5 2. Nf3 (2. Bc4 Nf6 (2... Bc5 3. d3)) Nc6 3. d3 *");
        let q = FragmentQuery {
            look_for: f("c4", Color::White, Role::Bishop),
            first: 2,
            last: 3,
            length: 3,
            ..Default::default()
        };
        assert!(!hit(&g, q.clone()));
        assert!(hit(
            &g,
            FragmentQuery {
                scope: Scope::AllVariations,
                ..q.clone()
            }
        ));
        assert!(!hit(
            &g,
            FragmentQuery {
                first: 3,
                scope: Scope::AllVariations,
                ..q
            }
        ));
        let q = FragmentQuery {
            either: Fragment(vec![
                (sq("f6"), Man::Piece(Color::Black, Role::Knight)),
                (sq("c5"), Man::Piece(Color::Black, Role::Bishop)),
            ]),
            first: 2,
            last: 2,
            length: 2,
            scope: Scope::AllVariations,
            ..Default::default()
        };
        assert!(!hit(&g, q));
        let g = game("1. e4 (1. d4) *");
        let q = FragmentQuery {
            look_for: f("e2", Color::White, Role::Pawn),
            last: 1,
            length: 3,
            scope: Scope::AllVariations,
            ..Default::default()
        };
        assert!(!hit(&g, q));
    }
    #[test]
    fn disjunction_jokers_exclusion_and_validation() {
        let g = game("1. e4 e5 2. Nf3 Nc6 3. Bc4 *");
        let q = FragmentQuery {
            look_for: Fragment(vec![(sq("c4"), Man::Any(Color::White))]),
            either: Fragment(vec![
                (sq("f3"), Man::Piece(Color::White, Role::Knight)),
                (sq("b8"), Man::Any(Color::Black)),
            ]),
            exclude: f("e2", Color::White, Role::Pawn),
            ..Default::default()
        };
        assert!(hit(&g, q.clone()));
        assert!(!hit(
            &g,
            FragmentQuery {
                exclude: f("c4", Color::White, Role::Bishop),
                ..q.clone()
            }
        ));
        assert!(CompiledFragment::new(FragmentQuery::default()).is_err());
        assert!(CompiledFragment::new(FragmentQuery {
            look_for: Fragment(vec![(64, Man::Any(Color::White))]),
            ..q.clone()
        })
        .is_err());
        assert!(CompiledFragment::new(FragmentQuery {
            look_for: Fragment(vec![
                (0, Man::Any(Color::White)),
                (0, Man::Any(Color::Black))
            ]),
            ..q
        })
        .is_err());
    }
    #[test]
    fn qualifying_endpoints_and_summary_roundtrip() {
        let g = game("1. e4 e5 2. Nf3 (2. Bc4 Nf6) Nc6 *");
        let q = CompiledFragment::new(FragmentQuery {
            look_for: f("e4", Color::White, Role::Pawn),
            first: 1,
            last: 2,
            length: 2,
            scope: Scope::AllVariations,
            ..Default::default()
        })
        .unwrap();
        let c = Cancel::default();
        let mut hits = Vec::new();
        let mut work = Work::default();
        assert_eq!(
            q.visit_hits(&g, Occurrences::All, &c, &mut work, |h| {
                hits.push(h);
                Ok(())
            })
            .unwrap(),
            6
        );
        let alt = &g.line.moves[2].alternatives[0];
        let expected = vec![
            (vec![], 2, Some(g.line.moves[2].word)),
            (vec![], 3, Some(g.line.moves[3].word)),
            (vec![], 4, None),
            (vec![2, 0], 2, Some(alt.moves[0].word)),
            (vec![2, 0], 3, Some(alt.moves[1].word)),
            (vec![2, 0], 4, None),
        ];
        assert_eq!(
            hits.iter()
                .map(|h| (h.variation.clone(), h.ply, h.next))
                .collect::<Vec<_>>(),
            expected
        );
        let mut first = Vec::new();
        assert_eq!(
            q.visit_hits(
                &g,
                Occurrences::FirstPerGame,
                &c,
                &mut Work::default(),
                |h| {
                    first.push(h);
                    Ok(())
                }
            )
            .unwrap(),
            1
        );
        assert_eq!(first, hits[..1]);
        let encoded = FragmentSummary::build(&g, &c).unwrap().encode();
        assert_eq!(encoded.len(), FragmentSummary::BYTES);
        assert!(FragmentSummary::decode(&encoded).unwrap().may_match(&q));
        assert!(FragmentSummary::decode(&encoded[..216]).is_err());
    }
}
