//! Conservative game-level reachability summaries; never a proof of position equivalence.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialRange {
    pub color: u8,
    pub role: u8,
    pub min: u8,
    pub max: u8,
}
/// Experimental extension, not a change to P0's Position enum.
#[derive(Clone, Debug, Default)]
pub struct Pattern {
    pub masks: Vec<PieceMask>,
    pub turn: Option<u8>,
    pub material: Vec<MaterialRange>,
    /// Exact pawn bitboards, independently optional for white/black.
    pub pawns: [Option<u64>; 2],
}
impl Pattern {
    pub fn validate(&self) -> Result<()> {
        if self.turn.is_some_and(|t| t > 1)
            || self
                .masks
                .iter()
                .any(|m| m.color > 1 || m.role > 5 || m.required & m.forbidden != 0)
            || self
                .material
                .iter()
                .any(|m| m.color > 1 || m.role > 5 || m.min > m.max || m.max > 64)
        {
            return Err(Error::Invalid("invalid pattern".into()));
        }
        Ok(())
    }
    /// Shared exact pattern replay used by native and lab qualification.
    pub fn visit_hits(
        &self,
        g: &Game,
        scope: Scope,
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut advanced::Work,
        mut visit: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        self.validate()?;
        let mut n = 0u64;
        walk_until(g, scope, c, |key, hit| {
            work.positions_tested += 1;
            let base = hit
                .variation
                .chunks_exact(2)
                .map(|p| u64::from(p[0]))
                .sum::<u64>();
            if u64::from(hit.ply) > base {
                work.moves_replayed += 1;
            }
            if self.matches(&key) {
                visit(hit)?;
                n += 1;
                Ok(occurrences == Occurrences::All)
            } else {
                Ok(true)
            }
        })?;
        c.check()?;
        Ok(n)
    }
    /// Evaluate only the board information requested by this pattern.
    /// Castling/EP identity and hashes belong to exact position searches,
    /// not material, placement or pawn predicates.
    pub fn matches_standard_start(&self) -> Result<bool> {
        self.validate()?;
        Ok(self.holds_board(&Board::startpos()))
    }
    fn holds_board(&self, b: &Board) -> bool {
        if self
            .turn
            .is_some_and(|t| t != u8::from(b.turn() == Color::Black))
        {
            return false;
        }
        self.masks.iter().all(|m| {
            let bb = b.piece_bb(COLORS[m.color as usize], ROLES[m.role as usize]);
            bb & m.required == m.required && bb & m.forbidden == 0
        }) && self.material.iter().all(|m| {
            chessdb_core_poc::matcher::material_holds(
                b,
                COLORS[m.color as usize],
                ROLES[m.role as usize],
                m.min,
                m.max,
            )
        }) && self
            .pawns
            .iter()
            .enumerate()
            .all(|(i, p)| chessdb_core_poc::matcher::pawns_hold(b, COLORS[i], *p))
    }
    /// Borrow an exact-sized mainline moves2 stream. First/all endpoints are
    /// identical to the original key-based visitor; no full position key or
    /// annotated Node allocation is needed.
    pub fn visit_mainline_bytes(
        &self,
        source: (GameId, &Start, &[u8]),
        occurrences: Occurrences,
        c: &Cancel,
        work: &mut advanced::Work,
        mut visit: impl FnMut(Hit) -> Result<()>,
    ) -> Result<u64> {
        self.validate()?;
        c.check()?;
        let (id, start, words) = source;
        if !words.len().is_multiple_of(2) || words.len() / 2 > u32::MAX as usize {
            return Err(Error::Invalid("pattern moves2 length".into()));
        }
        let mut b = start.board()?;
        let mut n = 0u64;
        for (i, word) in words.chunks_exact(2).enumerate() {
            c.check()?;
            let word = u16::from_le_bytes([word[0], word[1]]);
            work.positions_tested += 1;
            if self.holds_board(&b) {
                visit(Hit {
                    game: id,
                    variation: vec![],
                    ply: i as u32,
                    next: Some(word),
                })?;
                n += 1;
                if occurrences == Occurrences::FirstPerGame {
                    return Ok(n);
                }
            }
            b.play_fast(Move::from_word(word))
                .map_err(|_| Error::Corrupt("illegal pattern move".into()))?;
            work.moves_replayed += 1;
        }
        c.check()?;
        work.positions_tested += 1;
        if self.holds_board(&b) {
            visit(Hit {
                game: id,
                variation: vec![],
                ply: (words.len() / 2) as u32,
                next: None,
            })?;
            n += 1;
        }
        c.check()?;
        Ok(n)
    }
    pub(super) fn matches(&self, key: &Key) -> bool {
        if self.turn.is_some_and(|t| t != key.0[32]) {
            return false;
        }
        if self.masks.is_empty()
            && self.material.is_empty()
            && self.pawns.iter().all(Option::is_none)
        {
            return true;
        }
        let b = key.pieces();
        self.masks.iter().all(|m| {
            let x = b[m.color as usize * 6 + m.role as usize];
            x & m.required == m.required && x & m.forbidden == 0
        }) && self.material.iter().all(|m| {
            let n = b[m.color as usize * 6 + m.role as usize].count_ones();
            n >= u32::from(m.min) && n <= u32::from(m.max)
        }) && self
            .pawns
            .iter()
            .enumerate()
            .all(|(i, p)| p.is_none_or(|p| p == b[i * 6]))
    }
}
#[derive(Clone, Debug)]
pub(super) struct Reach {
    ever: [u64; 12],
    always: [u64; 12],
    min: [u8; 12],
    max: [u8; 12],
    turns: u8,
}
impl Default for Reach {
    fn default() -> Self {
        Self {
            ever: [0; 12],
            always: [u64::MAX; 12],
            min: [64; 12],
            max: [0; 12],
            turns: 0,
        }
    }
}
impl Reach {
    pub(super) fn fragment_possible(&self, p: &crate::advanced::CompiledFragment) -> bool {
        p.possible(self.ever, self.always)
    }
    pub fn observe(&mut self, key: &Key) {
        self.turns |= 1 << key.0[32];
        for (i, b) in key.pieces().into_iter().enumerate() {
            self.ever[i] |= b;
            self.always[i] &= b;
            let n = b.count_ones() as u8;
            self.min[i] = self.min[i].min(n);
            self.max[i] = self.max[i].max(n);
        }
    }
    pub(super) fn encode(&self) -> [u8; 217] {
        let mut out = [0; 217];
        for (i, v) in self.ever.iter().chain(self.always.iter()).enumerate() {
            out[i * 8..i * 8 + 8].copy_from_slice(&v.to_le_bytes());
        }
        out[192..204].copy_from_slice(&self.min);
        out[204..216].copy_from_slice(&self.max);
        out[216] = self.turns;
        out
    }
    pub(super) fn decode(b: &[u8]) -> Result<Self> {
        if b.len() != 217 || b[216] == 0 || b[216] > 3 {
            return Err(Error::Corrupt("reach record shape".into()));
        }
        let mut r = Self::default();
        for i in 0..12 {
            r.ever[i] = u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
            r.always[i] = u64::from_le_bytes(b[96 + i * 8..104 + i * 8].try_into().unwrap());
            r.min[i] = b[192 + i];
            r.max[i] = b[204 + i];
            if r.always[i] & !r.ever[i] != 0
                || r.min[i] > r.max[i]
                || u32::from(r.min[i]) < r.always[i].count_ones()
                || u32::from(r.max[i]) > r.ever[i].count_ones()
            {
                return Err(Error::Corrupt("reach record bounds".into()));
            }
        }
        r.turns = b[216];
        Ok(r)
    }
    pub(super) fn possible(&self, p: &Pattern) -> bool {
        p.turn.is_none_or(|t| self.turns & (1 << t) != 0)
            && p.masks.iter().all(|m| {
                let i = m.color as usize * 6 + m.role as usize;
                self.ever[i] & m.required == m.required && self.always[i] & m.forbidden == 0
            })
            && p.material.iter().all(|m| {
                let i = m.color as usize * 6 + m.role as usize;
                self.min[i] <= m.max && self.max[i] >= m.min
            })
            && p.pawns.iter().enumerate().all(|(i, p)| {
                p.is_none_or(|p| {
                    let i = i * 6;
                    self.ever[i] & p == p
                        && self.always[i] & !p == 0
                        && u32::from(self.min[i]) <= p.count_ones()
                        && u32::from(self.max[i]) >= p.count_ones()
                })
            })
    }
}
impl Index {
    pub fn reach_payload_bytes(&self) -> usize {
        self.reach.len() * (12 * 8 * 2 + 12 * 2 + 1 + 8)
    }
    pub fn pattern_candidates(
        &self,
        source: &impl Source,
        p: &Pattern,
        cancel: &Cancel,
    ) -> Result<Vec<GameId>> {
        self.check(source, cancel)?;
        p.validate()?;
        let mut ids = vec![];
        for &id in &self.ids {
            cancel.check()?;
            if self.reach.get(&id).is_none_or(|r| r.possible(p)) {
                ids.push(id);
            }
        }
        Ok(ids)
    }
    pub fn pattern_hits(
        &self,
        source: &impl Source,
        p: &Pattern,
        scope: Scope,
        occ: Occurrences,
        cancel: &Cancel,
    ) -> Result<BTreeMap<GameId, Vec<Hit>>> {
        let candidates = self.pattern_candidates(source, p, cancel)?;
        let mut out = BTreeMap::<GameId, Vec<Hit>>::new();
        for id in candidates {
            cancel.check()?;
            let g = source.game(id, cancel)?;
            if g.header.id != id {
                return Err(Error::Corrupt("source id mismatch".into()));
            }
            walk(&g, scope, cancel, |k, h| {
                if p.matches(&k) {
                    let hits = out.entry(id).or_default();
                    if occ == Occurrences::All || hits.is_empty() {
                        hits.push(h);
                    }
                }
                Ok(())
            })?;
        }
        Ok(out)
    }
}
