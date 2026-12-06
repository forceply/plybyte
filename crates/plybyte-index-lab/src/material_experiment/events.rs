//! Experimental ordered board/edge events. Branch callers must own and
//! restore their temporal state at the fork; this is not a manoeuvre language.
use crate::advanced::MoveNumbering;
use gigachess::{Board, Color, Move};
use plybyte_core::*;

pub struct Event<'a> {
    pub board: &'a Board,
    pub ply: u32,
    pub label: u32,
    pub next: Option<MoveWord>,
}
/// Borrow one validated moves2 line. The initial event and terminal event
/// are included, and the callback may stop without decoding the suffix.
/// A caller implementing branch-local state must seed each branch with
/// the corresponding fork board and inherited state, not the last sibling.
pub fn visit_mainline_events(
    start: &Start,
    words: &[u8],
    numbering: MoveNumbering,
    c: &Cancel,
    mut visit: impl FnMut(Event<'_>) -> Result<bool>,
) -> Result<()> {
    if !words.len().is_multiple_of(2) || words.len() / 2 > u32::MAX as usize {
        return Err(Error::Corrupt("event moves2 size".into()));
    }
    c.check()?;
    let mut b = start.board()?;
    let mut next = match numbering {
        MoveNumbering::Fen => u32::from(b.fullmove_number()),
        MoveNumbering::Relative => 1,
    };
    let mut label = next;
    for i in 0..=words.len() / 2 {
        c.check()?;
        let word = words
            .get(i * 2..i * 2 + 2)
            .map(|w| u16::from_le_bytes([w[0], w[1]]));
        if !visit(Event {
            board: &b,
            ply: i as u32,
            label,
            next: word,
        })? {
            break;
        }
        let Some(word) = word else {
            break;
        };
        let black = b.turn() == Color::Black;
        b.play_fast(Move::from_word(word))
            .map_err(|_| Error::Corrupt("event moves2".into()))?;
        label = next;
        if black {
            next += 1;
        }
    }
    c.check()
}

/// Exact piece-plane changes, not inferred capture squares or piece identities.
/// This includes castling, en passant, promotions and null moves as naturally
/// represented by GigaChess. A future manoeuvre tracker can maintain its own
/// piece identities and fork-local state using the actual before/after boards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementDelta {
    pub removed: [u64; 12],
    pub added: [u64; 12],
}
pub fn placement_delta(before: &Board, after: &Board) -> PlacementDelta {
    let old: [u64; 12] =
        std::array::from_fn(|i| before.piece_bb(crate::COLORS[i / 6], crate::ROLES[i % 6]));
    let new: [u64; 12] =
        std::array::from_fn(|i| after.piece_bb(crate::COLORS[i / 6], crate::ROLES[i % 6]));
    PlacementDelta {
        removed: std::array::from_fn(|i| old[i] & !new[i]),
        added: std::array::from_fn(|i| new[i] & !old[i]),
    }
}

/// Qualification-only mainline page composition. Keep independent page
/// endpoints separate from the explicitly requested same-board endpoints.
/// A simultaneous run length is experimental and deliberately not inferred
/// from the two independent page lengths. No public combined-query type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CombinedEndpoints {
    pub material: Vec<Hit>,
    pub position: Vec<Hit>,
    pub simultaneous: Vec<Hit>,
}
pub fn combined_mainline(
    id: GameId,
    start: &Start,
    words: &[u8],
    material: &super::CompiledMaterial,
    position: crate::advanced::FragmentQuery,
    simultaneous_length: u16,
    c: &Cancel,
) -> Result<CombinedEndpoints> {
    if position.scope != Scope::Mainline
        || position.numbering != material.query().numbering
        || simultaneous_length == 0
    {
        return Err(Error::Invalid(
            "experimental combined mainline window".into(),
        ));
    }
    let pattern = crate::advanced::CompiledFragment::new(position.clone())?;
    let mut out = CombinedEndpoints {
        material: vec![],
        position: vec![],
        simultaneous: vec![],
    };
    let (mut mr, mut pr, mut both) = (0u16, 0u16, 0u16);
    visit_mainline_events(start, words, position.numbering, c, |e| {
        let m = e.label <= u32::from(material.query().last) && material.holds(e.board);
        let p = e.label >= u32::from(position.first)
            && e.label <= u32::from(position.last)
            && pattern.holds(e.board);
        mr = if m { mr.saturating_add(1) } else { 0 };
        pr = if p { pr.saturating_add(1) } else { 0 };
        both = if m && p { both.saturating_add(1) } else { 0 };
        let hit = || Hit {
            game: id,
            variation: vec![],
            ply: e.ply,
            next: e.next,
        };
        if mr >= material.query().length {
            out.material.push(hit());
        }
        if pr >= position.length {
            out.position.push(hit());
        }
        if both >= simultaneous_length {
            out.simultaneous.push(hit());
        }
        Ok(e.label <= u32::from(position.last.max(material.query().last)))
    })?;
    Ok(out)
}

/// Borrowed alternative move lanes, indexed by canonical pairs of fork ply
/// (relative to its parent lane) and sibling ordinal. No owned move tree.
type Lane<'a> = (u32, u32, &'a [u8]);
#[derive(Default)]
pub struct BranchLanes<'a> {
    lanes: std::collections::BTreeMap<Vec<u32>, Vec<Lane<'a>>>,
}
impl<'a> BranchLanes<'a> {
    pub fn insert(&mut self, path: &[u32], words: &'a [u8]) -> Result<()> {
        if path.len() < 2
            || path.len() > 256
            || !path.len().is_multiple_of(2)
            || !words.len().is_multiple_of(2)
            || words.len() / 2 > u32::MAX as usize
        {
            return Err(Error::Corrupt("experimental branch lane".into()));
        }
        let n = path.len();
        let (fork, sibling) = (path[n - 2], path[n - 1]);
        let entries = self.lanes.entry(path[..n - 2].to_vec()).or_default();
        if entries
            .last()
            .is_some_and(|&(f, s, _)| (f, s) >= (fork, sibling))
        {
            return Err(Error::Corrupt("experimental branch order".into()));
        }
        entries.push((fork, sibling, words));
        Ok(())
    }
}

pub struct BranchEvent<'a> {
    pub board: &'a Board,
    pub path: &'a [u32],
    pub ply: u32,
    pub label: u32,
    pub next: Option<MoveWord>,
    /// The board has already been observed in the parent lane. Preserve the
    /// inherited run, but allow emission of this distinct alternative edge.
    pub inherited: bool,
}
#[derive(Clone)]
struct ForkState<S> {
    board: Board,
    state: S,
    base: u32,
    label: u32,
    next: u32,
}
struct TreeWalker<'a, S, F> {
    lanes: &'a BranchLanes<'a>,
    limit: u32,
    terminal_mainline: bool,
    cancel: &'a Cancel,
    visit: F,
    work: &'a mut crate::advanced::Work,
    marker: std::marker::PhantomData<S>,
}
impl<S: Clone, F: FnMut(&mut S, BranchEvent<'_>) -> Result<()>> TreeWalker<'_, S, F> {
    fn line(&mut self, words: &[u8], path: &mut Vec<u32>, mut s: ForkState<S>) -> Result<()> {
        let mut alternatives = self
            .lanes
            .lanes
            .get(path.as_slice())
            .into_iter()
            .flatten()
            .peekable();
        let mut forks = Vec::new();
        for i in 0..=words.len() / 2 {
            self.cancel.check()?;
            let ply = s
                .base
                .checked_add(i as u32)
                .ok_or_else(|| Error::Corrupt("event ply overflow".into()))?;
            let word = words
                .get(i * 2..i * 2 + 2)
                .map(|w| u16::from_le_bytes([w[0], w[1]]));
            let inherited = i == 0 && !path.is_empty();
            (self.visit)(
                &mut s.state,
                BranchEvent {
                    board: &s.board,
                    path,
                    ply,
                    label: s.label,
                    next: word,
                    inherited,
                },
            )?;
            if s.label <= self.limit {
                while alternatives.peek().is_some_and(|&&(f, _, _)| f == i as u32) {
                    let &(f, j, lane) = alternatives.next().unwrap();
                    if word.is_none() {
                        return Err(Error::Corrupt("branch at terminal".into()));
                    }
                    let mut saved = s.clone();
                    saved.base = ply;
                    forks.push((f, j, lane, saved));
                }
            }
            let Some(word) = word else { break };
            if s.next > self.limit && !(path.is_empty() && self.terminal_mainline) {
                break;
            }
            let black = s.board.turn() == Color::Black;
            let m = Move::from_word(word);
            if path.is_empty() && self.terminal_mainline {
                s.board.play_checkered(m)
            } else {
                s.board.play_fast(m)
            }
            .map_err(|_| Error::Corrupt("experimental branch moves2".into()))?;
            self.work.moves_replayed += 1;
            s.label = s.next;
            if black {
                s.next += 1;
            }
        }
        // Match FragmentWalker: emit the complete parent lane before its
        // children, each seeded from its own fork rather than a sibling.
        for (f, j, lane, saved) in forks {
            path.extend([f, j]);
            self.line(lane, path, saved)?;
            path.truncate(path.len() - 2);
        }
        Ok(())
    }
}

/// The caller supplies already validated borrowed variation lanes. This
/// experiment intentionally has no sequence grammar or stable query type.
#[allow(clippy::too_many_arguments)]
pub fn visit_branch_events<S: Clone>(
    start: &Start,
    words: &[u8],
    lanes: &BranchLanes<'_>,
    numbering: MoveNumbering,
    limit: u32,
    terminal_mainline: bool,
    state: S,
    c: &Cancel,
    work: &mut crate::advanced::Work,
    visit: impl FnMut(&mut S, BranchEvent<'_>) -> Result<()>,
) -> Result<()> {
    if !words.len().is_multiple_of(2) || words.len() / 2 > u32::MAX as usize {
        return Err(Error::Corrupt("experimental mainline lane".into()));
    }
    let board = start.board()?;
    let label = match numbering {
        MoveNumbering::Fen => u32::from(board.fullmove_number()),
        MoveNumbering::Relative => 1,
    };
    TreeWalker {
        lanes,
        limit,
        terminal_mainline,
        cancel: c,
        visit,
        work,
        marker: std::marker::PhantomData,
    }
    .line(
        words,
        &mut Vec::new(),
        ForkState {
            board,
            state,
            base: 0,
            label,
            next: label,
        },
    )?;
    c.check()
}

/// Mainline Material, scoped Position, and explicitly simultaneous
/// mainline witnesses. Terminal classification is optional and exact.
#[allow(clippy::too_many_arguments)]
pub fn combined_borrowed(
    id: GameId,
    start: &Start,
    words: &[u8],
    lanes: &BranchLanes<'_>,
    material: &super::CompiledMaterial,
    position: &crate::advanced::FragmentQuery,
    pattern: &crate::advanced::CompiledFragment,
    simultaneous_length: u16,
    classify_terminal: bool,
    c: &Cancel,
    work: &mut crate::advanced::Work,
) -> Result<(CombinedEndpoints, Option<crate::advanced::records::Ending>)> {
    use crate::advanced::records::Ending;
    if position.numbering != material.query().numbering || simultaneous_length == 0 {
        return Err(Error::Invalid("experimental combined window".into()));
    }
    let mut out = CombinedEndpoints {
        material: vec![],
        position: vec![],
        simultaneous: vec![],
    };
    let mut ending = None;
    let empty = BranchLanes::default();
    let lanes = if position.scope == Scope::Mainline {
        &empty
    } else {
        lanes
    };
    let mut local_work = crate::advanced::Work::default();
    visit_branch_events(
        start,
        words,
        lanes,
        position.numbering,
        u32::from(position.last.max(material.query().last)),
        classify_terminal,
        (0u16, 0u16, 0u16),
        c,
        work,
        |runs, e| {
            let main = e.path.is_empty();
            if !e.inherited {
                let m =
                    main && e.label <= u32::from(material.query().last) && material.holds(e.board);
                let p = e.label >= u32::from(position.first)
                    && e.label <= u32::from(position.last)
                    && pattern.holds(e.board);
                runs.0 = if m { runs.0.saturating_add(1) } else { 0 };
                runs.1 = if p { runs.1.saturating_add(1) } else { 0 };
                runs.2 = if m && p { runs.2.saturating_add(1) } else { 0 };
                local_work.positions_tested += 1;
            }
            let hit = || Hit {
                game: id,
                variation: e.path.to_vec(),
                ply: e.ply,
                next: e.next,
            };
            if main && runs.0 >= material.query().length {
                out.material.push(hit());
            }
            if runs.1 >= position.length {
                out.position.push(hit());
            }
            if main && runs.2 >= simultaneous_length {
                out.simultaneous.push(hit());
            }
            if main && e.next.is_none() && classify_terminal {
                ending = Some(
                    match (e.board.in_check(), e.board.count_legal_moves() == 0) {
                        (true, true) => Ending::Mate,
                        (false, true) => Ending::Stalemate,
                        (true, false) => Ending::Check,
                        _ => Ending::Other,
                    },
                );
            }
            Ok(())
        },
    )?;
    work.positions_tested += local_work.positions_tested;
    Ok((out, ending))
}
