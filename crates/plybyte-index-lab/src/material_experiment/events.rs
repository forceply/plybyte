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
