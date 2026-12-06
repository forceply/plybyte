//! Borrowed move-event and sequence-witness extension contracts.
//! These are not executable predicates or claims of backend capability.
//! The native decoder remains responsible for GigaChess-derived facts.
use crate::{
    GameId, MoveNumbering, OccurrenceRef,
    query::{Fact, QueryError, Result, Snapshot, VariationScope},
};
use gigachess::{Board, Color, Role};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceRef {
    pub color: Color,
    pub role: Role,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapturedPiece {
    pub piece: PieceRef,
    pub square: u8,
}
/// Actual king/rook endpoints, not the king-to-rook encoding of castling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastleEffect {
    pub king_from: u8,
    pub king_to: u8,
    pub rook_from: u8,
    pub rook_to: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveEffects {
    pub mover: Option<PieceRef>,
    pub captured: Option<CapturedPiece>,
    pub promotion: Option<Role>,
    pub en_passant: bool,
    pub castling: Option<CastleEffect>,
    pub null: bool,
}
/// Request only facts needed by compiled predicates. None in the event
/// means unrequested; requested but missing/unsupported is a Fact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventDemand {
    pub effects: bool,
    pub check: bool,
    pub mate: bool,
    pub stalemate: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventFacts {
    pub check: Option<Fact<bool>>,
    pub mate: Option<Fact<bool>>,
    pub stalemate: Option<Fact<bool>>,
}
/// The endpoint is the position immediately before the move. Its next
/// word is the canonical moves2 identity, including a genuine null move.
/// The after-board is at endpoint.ply+1. The record start is independent
/// from the branch start. Boards and paths never escape the callback.
pub struct MoveEventRef<'a> {
    pub snapshot: Snapshot,
    pub record_start: &'a Board,
    pub before: &'a Board,
    pub after: &'a Board,
    pub endpoint: OccurrenceRef<'a>,
    pub numbering: MoveNumbering,
    pub move_number: u32,
    pub effects: Option<Fact<MoveEffects>>,
    pub facts: EventFacts,
}
impl MoveEventRef<'_> {
    /// Check transport structure, not move legality or native fact truth.
    /// Backends derive those facts through GigaChess and their replay.
    pub fn validate(&self, demand: EventDemand) -> Result<()> {
        if self.endpoint.next.is_none()
            || !self.endpoint.well_formed()
            || self.endpoint.ply == u32::MAX
            || self.endpoint.variation.len() > 256
            || self.move_number
                != crate::query::MoveLabels::new(self.record_start)
                    .at(self.endpoint.ply + 1, self.numbering)
        {
            return Err(QueryError::Invalid("move event endpoint"));
        }
        if (demand.effects && self.effects.is_none())
            || (demand.check && self.facts.check.is_none())
            || (demand.mate && self.facts.mate.is_none())
            || (demand.stalemate && self.facts.stalemate.is_none())
        {
            return Err(QueryError::Invalid("missing requested event fact"));
        }
        Ok(())
    }
}
/// Independent existentials and simultaneous board expressions do not
/// imply either of these sequence modes. Persistence is a separate run
/// of consecutive positions, not a subsequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequenceMode {
    OrderedSubsequence,
    UnorderedDistinctWitnesses,
}
/// Bounds supplied by the compiling backend; no DP size or matching
/// algorithm is made part of the shared public contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceLimits {
    pub max_steps: u16,
    pub max_span_plies: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceShape {
    pub mode: SequenceMode,
    pub steps: u16,
    pub first: u32,
    pub last: u32,
    pub max_span_plies: u32,
    pub numbering: MoveNumbering,
    pub scope: VariationScope,
}
impl SequenceShape {
    pub fn validate(self, limits: SequenceLimits) -> Result<()> {
        if self.steps == 0
            || self.first == 0
            || self.last < self.first
            || self.max_span_plies < u32::from(self.steps)
        {
            return Err(QueryError::Invalid("sequence window or steps"));
        }
        if self.steps > limits.max_steps || self.max_span_plies > limits.max_span_plies {
            return Err(QueryError::ResourceLimit);
        }
        Ok(())
    }
}
/// Witnesses are reported in step-index order, even for unordered matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepWitnessRef<'a> {
    pub step: u16,
    pub endpoint: OccurrenceRef<'a>,
    pub move_number: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceWitnessRef<'a> {
    pub snapshot: Snapshot,
    pub game: GameId,
    pub clause: u32,
    pub branch: &'a [u32],
    pub steps: &'a [StepWitnessRef<'a>],
}
impl SequenceWitnessRef<'_> {
    /// Validate branch-prefix compatibility, distinct moves and span.
    /// An ancestor's replaced move is not part of the descendant line.
    /// This is witness validation, not a matching algorithm.
    pub fn validate(&self, shape: SequenceShape, limits: SequenceLimits) -> Result<()> {
        shape.validate(limits)?;
        if self.branch.len() > 256
            || !self.branch.len().is_multiple_of(2)
            || self.steps.len() != usize::from(shape.steps)
            || (shape.scope == VariationScope::Mainline && !self.branch.is_empty())
        {
            return Err(QueryError::Invalid("sequence witness shape"));
        }
        let mut low = u32::MAX;
        let mut high = 0;
        for (i, step) in self.steps.iter().enumerate() {
            let e = step.endpoint;
            if usize::from(step.step) != i
                || e.game != self.game
                || e.next.is_none()
                || !e.well_formed()
                || e.ply == u32::MAX
                || e.variation.len() > 256
                || !self.branch.starts_with(e.variation)
                || !(shape.first..=shape.last).contains(&step.move_number)
            {
                return Err(QueryError::Invalid("sequence step witness"));
            }
            if e.variation.len() < self.branch.len() {
                let prefix = self.branch[..e.variation.len() + 2]
                    .chunks_exact(2)
                    .map(|p| u64::from(p[0]))
                    .sum::<u64>();
                if u64::from(e.ply) >= prefix {
                    return Err(QueryError::Invalid("sequence crosses replaced branch move"));
                }
            }
            if self.steps[..i].iter().any(|s| s.endpoint.ply == e.ply)
                || (shape.mode == SequenceMode::OrderedSubsequence
                    && i > 0
                    && self.steps[i - 1].endpoint.ply >= e.ply)
            {
                return Err(QueryError::Invalid("sequence order or repeated move"));
            }
            low = low.min(e.ply);
            high = high.max(e.ply);
        }
        if high - low >= shape.max_span_plies {
            return Err(QueryError::Invalid("sequence witness span"));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn step<'a>(step: u16, path: &'a [u32], ply: u32) -> StepWitnessRef<'a> {
        StepWitnessRef {
            step,
            endpoint: OccurrenceRef {
                game: GameId(1),
                variation: path,
                ply,
                next: Some(42),
            },
            move_number: 1,
        }
    }
    #[test]
    fn sequence_order_distinctness_and_branch_prefix() {
        let limits = SequenceLimits {
            max_steps: 8,
            max_span_plies: 20,
        };
        let mut shape = SequenceShape {
            mode: SequenceMode::OrderedSubsequence,
            steps: 2,
            first: 1,
            last: 10,
            max_span_plies: 10,
            numbering: MoveNumbering::Relative,
            scope: VariationScope::AllVariations,
        };
        let path = [2, 0];
        let check = |steps: &[StepWitnessRef<'_>], shape| {
            SequenceWitnessRef {
                snapshot: Snapshot {
                    source: [0; 16],
                    generation: 1,
                },
                game: GameId(1),
                clause: 0,
                branch: &path,
                steps,
            }
            .validate(shape, limits)
        };
        assert!(check(&[step(0, &[], 1), step(1, &path, 2)], shape).is_ok());
        assert!(check(&[step(0, &[], 2), step(1, &path, 3)], shape).is_err());
        assert!(check(&[step(0, &[2, 1], 2), step(1, &path, 3)], shape).is_err());
        assert!(check(&[step(0, &path, 3), step(1, &path, 2)], shape).is_err());
        shape.mode = SequenceMode::UnorderedDistinctWitnesses;
        assert!(check(&[step(0, &path, 3), step(1, &path, 2)], shape).is_ok());
        assert!(check(&[step(0, &path, 3), step(1, &path, 3)], shape).is_err());
    }
}
