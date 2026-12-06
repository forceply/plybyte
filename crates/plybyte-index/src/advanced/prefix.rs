//! Snapshot-bound, bounded mainline-prefix catalog. Exact membership proofs only;
//! an inconclusive prefix must fall back to canonical full replay.
use super::*;
use roaring::RoaringTreemap as Bitmap;

pub const MAX_PREFIX_PLIES: usize = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixVerdict {
    Match,
    NoMatch,
    Unresolved,
}

#[derive(Clone, Debug)]
pub struct MainlinePrefix {
    start: [u8; 96],
    words: Vec<MoveWord>,
    complete: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrefixFirst {
    Hit(Hit),
    NoMatch,
    Unresolved,
}
impl MainlinePrefix {
    /// Caller supplies a validated prefix from the same immutable game snapshot.
    /// Complete means the entire mainline is present, not that variations are absent.
    pub fn new(start: &Start, words: Vec<MoveWord>, complete: bool) -> Result<Self> {
        if words.len() > MAX_PREFIX_PLIES {
            return Err(invalid("prefix exceeds maximum plies"));
        }
        let start = start
            .board()?
            .to_board96()
            .map_err(|e| Error::Invalid(e.to_string()))?;
        Ok(Self {
            start,
            words,
            complete,
        })
    }
    pub fn from_game(g: &Game, plies: usize) -> Result<Self> {
        if plies > MAX_PREFIX_PLIES {
            return Err(invalid("prefix exceeds maximum plies"));
        }
        if g.header.mainline_plies as usize != g.line.moves.len() {
            return Err(Error::Corrupt("ply count".into()));
        }
        Self::new(
            &g.start,
            g.line.moves.iter().take(plies).map(|n| n.word).collect(),
            g.line.moves.len() <= plies,
        )
    }
    /// Prove the canonical first hit only if its next move is present
    /// (or the line is known complete). Mainline always precedes variations.
    pub fn first_hit(
        &self,
        id: GameId,
        fragment: &CompiledFragment,
        c: &Cancel,
        work: &mut Work,
    ) -> Result<PrefixFirst> {
        c.check()?;
        let mut b = Board::from_board96(&self.start).map_err(|e| Error::Corrupt(e.to_string()))?;
        let (mut number, mut run, verdict) = fragment.prefix_start(&b, work);
        if verdict == PrefixVerdict::NoMatch {
            return Ok(PrefixFirst::NoMatch);
        }
        for i in 0..=self.words.len() {
            c.check()?;
            if run >= fragment.query.length {
                if let Some(&next) = self.words.get(i) {
                    return Ok(PrefixFirst::Hit(Hit {
                        game: id,
                        variation: vec![],
                        ply: i as u32,
                        next: Some(next),
                    }));
                }
                return Ok(if self.complete {
                    PrefixFirst::Hit(Hit {
                        game: id,
                        variation: vec![],
                        ply: i as u32,
                        next: None,
                    })
                } else {
                    PrefixFirst::Unresolved
                });
            }
            if number > u32::from(fragment.query.last) {
                break;
            }
            let Some(&word) = self.words.get(i) else {
                break;
            };
            let black = b.turn() == Color::Black;
            play(&mut b, word)?;
            work.moves_replayed += 1;
            run = fragment.evaluate(&b, number, run, work);
            if black {
                number += 1;
            }
        }
        Ok(
            if self.complete && self.words.is_empty()
                || fragment.query.scope == Scope::Mainline
                    && (self.complete || number > u32::from(fragment.query.last))
            {
                PrefixFirst::NoMatch
            } else {
                PrefixFirst::Unresolved
            },
        )
    }
    pub fn classify(
        &self,
        fragment: &CompiledFragment,
        c: &Cancel,
        work: &mut Work,
    ) -> Result<PrefixVerdict> {
        let board = Board::from_board96(&self.start).map_err(|e| Error::Corrupt(e.to_string()))?;
        let (number, run, verdict) = fragment.prefix_start(&board, work);
        if verdict != PrefixVerdict::Unresolved {
            c.check()?;
            return Ok(verdict);
        }
        fragment.prefix_continue(board, (number, run), &self.words, self.complete, c, work)
    }
}
impl CompiledFragment {
    fn prefix_start(&self, b: &Board, work: &mut Work) -> (u32, u16, PrefixVerdict) {
        let number = match self.query.numbering {
            MoveNumbering::Fen => u32::from(b.fullmove_number()),
            MoveNumbering::Relative => 1,
        };
        let run = self.evaluate(b, number, 0, work);
        let v = if run >= self.query.length {
            PrefixVerdict::Match
        } else if number > u32::from(self.query.last) {
            PrefixVerdict::NoMatch
        } else {
            PrefixVerdict::Unresolved
        };
        (number, run, v)
    }
    fn prefix_continue(
        &self,
        mut board: Board,
        state: (u32, u16),
        words: &[MoveWord],
        complete: bool,
        c: &Cancel,
        work: &mut Work,
    ) -> Result<PrefixVerdict> {
        let (mut number, mut run) = state;
        for &word in words {
            c.check()?;
            if number > u32::from(self.query.last) {
                break;
            }
            let black = board.turn() == Color::Black;
            play(&mut board, word)?;
            work.moves_replayed += 1;
            run = self.evaluate(&board, number, run, work);
            if run >= self.query.length {
                return Ok(PrefixVerdict::Match);
            }
            if black {
                number += 1;
            }
        }
        c.check()?;
        // Alternatives may satisfy a failed mainline prefix. Even a complete
        // mainline is not a complete tree, except an empty mainline.
        Ok(
            if (complete && words.is_empty())
                || (self.query.scope == Scope::Mainline
                    && (complete || number > u32::from(self.query.last)))
            {
                PrefixVerdict::NoMatch
            } else {
                PrefixVerdict::Unresolved
            },
        )
    }
}
#[derive(Default)]
struct StartGroup {
    ids: Bitmap,
    prefixes: BTreeMap<(Vec<MoveWord>, bool), Bitmap>,
}
pub struct PrefixCatalog {
    id: SnapshotId,
    plies: usize,
    max_groups: usize,
    groups: usize,
    universe: Bitmap,
    starts: BTreeMap<[u8; 96], StartGroup>,
}
#[derive(Default)]
pub struct PrefixResolution {
    pub matches: Bitmap,
    pub rejected: Bitmap,
    pub groups_tested: u64,
    pub work: Work,
}
impl PrefixCatalog {
    pub fn new(id: SnapshotId, plies: usize, max_groups: usize) -> Result<Self> {
        if plies > MAX_PREFIX_PLIES || max_groups == 0 {
            return Err(invalid("invalid prefix catalog limits"));
        }
        Ok(Self {
            id,
            plies,
            max_groups,
            groups: 0,
            universe: Bitmap::new(),
            starts: BTreeMap::new(),
        })
    }
    pub fn snapshot(&self) -> SnapshotId {
        self.id
    }
    pub fn plies(&self) -> usize {
        self.plies
    }
    pub fn games(&self) -> u64 {
        self.universe.len()
    }
    pub fn start_groups(&self) -> usize {
        self.starts.len()
    }
    pub fn prefix_groups(&self) -> usize {
        self.groups
    }
    pub fn universe(&self) -> &Bitmap {
        &self.universe
    }
    /// Encoded logical payload estimate, excludes allocation and map overhead.
    pub fn payload_bytes(&self) -> usize {
        self.universe.serialized_size()
            + self
                .starts
                .values()
                .map(|s| {
                    96 + s.ids.serialized_size()
                        + s.prefixes
                            .iter()
                            .map(|((words, _), ids)| 2 + 2 * words.len() + ids.serialized_size())
                            .sum::<usize>()
                })
                .sum::<usize>()
    }
    pub fn observe(&mut self, id: GameId, prefix: MainlinePrefix, c: &Cancel) -> Result<()> {
        c.check()?;
        if prefix.words.len() > self.plies || (!prefix.complete && prefix.words.len() != self.plies)
        {
            return Err(invalid("prefix does not cover catalog depth"));
        }
        if !self.universe.insert(id.0) {
            return Err(Error::Corrupt("duplicate prefix catalog ID".into()));
        }
        // Bound both start groups and prefix groups. Omitted groups remain in
        // universe, so they are unresolved, never silently rejected.
        if !self.starts.contains_key(&prefix.start) && self.starts.len() >= self.max_groups {
            return Ok(());
        }
        let s = self.starts.entry(prefix.start).or_default();
        s.ids.insert(id.0);
        let key = (prefix.words, prefix.complete);
        if let Some(ids) = s.prefixes.get_mut(&key) {
            ids.insert(id.0);
        } else if self.groups < self.max_groups {
            let mut ids = Bitmap::new();
            ids.insert(id.0);
            s.prefixes.insert(key, ids);
            self.groups += 1;
        }
        Ok(())
    }
    pub fn resolve(&self, fragment: &CompiledFragment, c: &Cancel) -> Result<PrefixResolution> {
        c.check()?;
        let mut r = PrefixResolution::default();
        for (start, s) in &self.starts {
            c.check()?;
            let b = Board::from_board96(start).map_err(|e| Error::Corrupt(e.to_string()))?;
            let (number, run, verdict) = fragment.prefix_start(&b, &mut r.work);
            r.groups_tested += 1;
            match verdict {
                PrefixVerdict::Match => r.matches |= &s.ids,
                PrefixVerdict::NoMatch => r.rejected |= &s.ids,
                PrefixVerdict::Unresolved => {
                    for ((words, complete), ids) in &s.prefixes {
                        c.check()?;
                        r.groups_tested += 1;
                        match fragment.prefix_continue(
                            b,
                            (number, run),
                            words,
                            *complete,
                            c,
                            &mut r.work,
                        )? {
                            PrefixVerdict::Match => r.matches |= ids,
                            PrefixVerdict::NoMatch => r.rejected |= ids,
                            PrefixVerdict::Unresolved => {}
                        }
                    }
                }
            }
        }
        c.check()?;
        Ok(r)
    }
}
