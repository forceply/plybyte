//! Experimental bounded execution helpers for the shared event contract.
//! These do not expose executable tactics, strategy, or manoeuvre predicates.
use chessdb_core_poc::{
    events::{
        CapturedPiece, CastleEffect, MoveEffects, PieceRef, SequenceLimits, SequenceMode,
        SequenceShape, SequenceWitnessRef, StepWitnessRef,
    },
    query::Snapshot,
    GameId, OccurrenceRef,
};
use gigachess::{Board, Move, Role, Square};
use plybyte_core::{Cancel, Error, Result};

/// Derive effects from a move already successfully replayed by GigaChess.
/// The caller must supply the matching before/after pair.
pub fn move_effects(before: &Board, word: u16, after: &Board) -> Result<MoveEffects> {
    let m = Move::from_word(word);
    if m.is_null() {
        return Ok(MoveEffects {
            mover: None,
            captured: None,
            promotion: None,
            en_passant: false,
            castling: None,
            null: true,
        });
    }
    let piece = before
        .piece_at(m.from())
        .ok_or_else(|| Error::Corrupt("event source".into()))?;
    if piece.color != before.turn() {
        return Err(Error::Corrupt("event mover".into()));
    }
    let enemy = piece.color.other();
    let captured = before.occ_color(enemy) & !after.occ_color(enemy);
    if captured.count_ones() > 1 {
        return Err(Error::Corrupt("event capture".into()));
    }
    let captured = if captured == 0 {
        None
    } else {
        let square = captured.trailing_zeros() as u8;
        let p = before
            .piece_at(Square(square))
            .ok_or_else(|| Error::Corrupt("event captured piece".into()))?;
        Some(CapturedPiece {
            piece: PieceRef {
                color: p.color,
                role: p.role,
            },
            square,
        })
    };
    let castle = piece.role == Role::King
        && before
            .piece_at(m.to())
            .is_some_and(|p| p.color == piece.color && p.role == Role::Rook);
    let castling = if castle {
        let rank = m.from().0 / 8 * 8;
        let king_to = after.king_square(piece.color).0;
        let rook_to = rank + if m.to().0 > m.from().0 { 5 } else { 3 };
        if !after
            .piece_at(Square(rook_to))
            .is_some_and(|p| p.color == piece.color && p.role == Role::Rook)
        {
            return Err(Error::Corrupt("event castle endpoint".into()));
        }
        Some(CastleEffect {
            king_from: m.from().0,
            king_to,
            rook_from: m.to().0,
            rook_to,
        })
    } else {
        None
    };
    Ok(MoveEffects {
        mover: Some(PieceRef {
            color: piece.color,
            role: piece.role,
        }),
        captured,
        promotion: m.promotion(),
        en_passant: piece.role == Role::Pawn && captured.is_some_and(|p| p.square != m.to().0),
        castling,
        null: false,
    })
}
pub const LIMITS: SequenceLimits = SequenceLimits {
    max_steps: 16,
    max_span_plies: 256,
};

/// One chronological, branch-compatible, already bounded window. A future
/// sliding-window scheduler can invoke this with compiled per-event masks.
/// Validation uses the shared witness contract, not a second grammar.
pub fn match_window<'a>(
    snapshot: Snapshot,
    game: GameId,
    branch: &'a [u32],
    shape: SequenceShape,
    events: &[(OccurrenceRef<'a>, u32, u16)],
    c: &Cancel,
) -> Result<Option<Vec<StepWitnessRef<'a>>>> {
    use crate::unified_api::shared_query_error;
    shape.validate(LIMITS).map_err(shared_query_error)?;
    c.check()?;
    if events.len() > 256 {
        return Err(Error::Invalid("sequence window capacity".into()));
    }
    let mut masks = Vec::with_capacity(events.len());
    for (i, (endpoint, number, mask)) in events.iter().enumerate() {
        c.check()?;
        let singleton = [StepWitnessRef {
            step: 0,
            endpoint: *endpoint,
            move_number: *number,
        }];
        SequenceWitnessRef {
            snapshot,
            game,
            clause: 0,
            branch,
            steps: &singleton,
        }
        .validate(SequenceShape { steps: 1, ..shape }, LIMITS)
        .map_err(shared_query_error)?;
        if i > 0 && events[i - 1].0.ply >= endpoint.ply {
            return Err(Error::Invalid("nonchronological event window".into()));
        }
        masks.push(*mask);
    }
    if let (Some(first), Some(last)) = (events.first(), events.last()) {
        if last.0.ply - first.0.ply >= shape.max_span_plies {
            return Err(Error::Invalid("event window span".into()));
        }
    }
    let indices = match shape.mode {
        SequenceMode::OrderedSubsequence => ordered_witnesses(&masks, shape.steps as u8, false, c)?,
        SequenceMode::UnorderedDistinctWitnesses => {
            distinct_witnesses(&masks, shape.steps as u8, c)?
        }
    };
    let Some(indices) = indices else {
        return Ok(None);
    };
    let steps: Vec<_> = indices
        .into_iter()
        .enumerate()
        .map(|(i, j)| StepWitnessRef {
            step: i as u16,
            endpoint: events[j].0,
            move_number: events[j].1,
        })
        .collect();
    SequenceWitnessRef {
        snapshot,
        game,
        clause: 0,
        branch,
        steps: &steps,
    }
    .validate(shape, LIMITS)
    .map_err(shared_query_error)?;
    Ok(Some(steps))
}

fn distinct_witnesses(masks: &[u16], steps: u8, c: &Cancel) -> Result<Option<Vec<usize>>> {
    if steps == 0 || steps > 16 || masks.len() > 256 {
        return Err(Error::Invalid("temporal resource limit".into()));
    }
    fn augment(
        step: usize,
        masks: &[u16],
        owner: &mut [Option<usize>],
        seen: &mut [bool],
        c: &Cancel,
    ) -> Result<bool> {
        c.check()?;
        for (i, &m) in masks.iter().enumerate() {
            if seen[i] || m & (1 << step) == 0 {
                continue;
            }
            seen[i] = true;
            if owner[i].is_none() || augment(owner[i].unwrap(), masks, owner, seen, c)? {
                owner[i] = Some(step);
                return Ok(true);
            }
        }
        Ok(false)
    }
    c.check()?;
    let required = if steps == 16 {
        u16::MAX
    } else {
        (1u16 << steps) - 1
    };
    if masks.len() < usize::from(steps)
        || masks.iter().fold(0u16, |acc, &m| acc | m) & required != required
    {
        return Ok(None);
    }
    let mut owner = [None; 256];
    let mut seen = [false; 256];
    for step in 0..usize::from(steps) {
        seen.fill(false);
        if !augment(step, masks, &mut owner, &mut seen, c)? {
            return Ok(None);
        }
    }
    let mut result = vec![0; usize::from(steps)];
    for (i, s) in owner.into_iter().take(masks.len()).enumerate() {
        if let Some(s) = s {
            result[s] = i;
        }
    }
    Ok(Some(result))
}
/// Greedy earliest ordered subsequence inside an already bounded window;
/// contiguous matching is a different operation.
fn ordered_witnesses(
    masks: &[u16],
    steps: u8,
    contiguous: bool,
    c: &Cancel,
) -> Result<Option<Vec<usize>>> {
    if steps == 0 || steps > 16 || masks.len() > 256 {
        return Err(Error::Invalid("temporal resource limit".into()));
    }
    c.check()?;
    let n = usize::from(steps);
    if contiguous {
        for (i, w) in masks.windows(n).enumerate() {
            c.check()?;
            if w.iter().enumerate().all(|(j, m)| m & (1 << j) != 0) {
                return Ok(Some((i..i + n).collect()));
            }
        }
        return Ok(None);
    }
    let mut result = [0usize; 16];
    let mut matched = 0usize;
    for (i, m) in masks.iter().enumerate() {
        c.check()?;
        if m & (1 << matched) != 0 {
            result[matched] = i;
            matched += 1;
            if matched == n {
                return Ok(Some(result[..n].to_vec()));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chessdb_core_poc::{query::VariationScope, MoveNumbering};
    use gigachess::{fen::parse_fen, san::san_to_move};
    #[test]
    fn shared_effects_special_moves() {
        let effects = |fen: &str, san: &str| {
            let b = parse_fen(fen).unwrap();
            let m = san_to_move(&b, san).unwrap();
            let mut after = b;
            after.play_checkered(m).unwrap();
            move_effects(&b, m.word(), &after).unwrap()
        };
        let ep = effects("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 10", "exd6");
        assert!(ep.en_passant);
        assert_eq!(ep.captured.unwrap().square, 35);
        let promotion = effects("1r2k3/P7/8/8/8/8/8/4K3 w - - 0 1", "axb8=N");
        assert_eq!(promotion.promotion, Some(Role::Knight));
        assert_eq!(promotion.captured.unwrap().piece.role, Role::Rook);
        let castle = effects("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "O-O")
            .castling
            .unwrap();
        assert_eq!(
            (
                castle.king_from,
                castle.king_to,
                castle.rook_from,
                castle.rook_to
            ),
            (4, 6, 7, 5)
        );
        let castle = effects("4k3/8/8/8/8/8/8/6KR w H - 0 1", "O-O")
            .castling
            .unwrap();
        assert_eq!(
            (
                castle.king_from,
                castle.king_to,
                castle.rook_from,
                castle.rook_to
            ),
            (6, 6, 7, 5)
        );
        let b = Board::startpos();
        let mut after = b;
        let m = Move::NULL;
        assert!(m.is_null());
        after.play_checkered(m).unwrap();
        let null = move_effects(&b, m.word(), &after).unwrap();
        assert!(null.null);
        assert!(null.mover.is_none());
    }
    #[test]
    fn shared_window_witnesses_and_branch_exclusion() {
        let c = Cancel::default();
        let snapshot = Snapshot {
            source: [2; 16],
            generation: 3,
        };
        let game = GameId(7);
        let branch = [2, 0];
        let event = |path: &'static [u32], ply, mask| {
            (
                OccurrenceRef {
                    game,
                    variation: path,
                    ply,
                    next: Some(42),
                },
                1 + ply / 2,
                mask,
            )
        };
        let mut shape = SequenceShape {
            mode: SequenceMode::OrderedSubsequence,
            steps: 3,
            first: 1,
            last: 20,
            max_span_plies: 10,
            numbering: MoveNumbering::Relative,
            scope: VariationScope::AllVariations,
        };
        let events = [
            event(&[], 0, 1),
            event(&[], 1, 0),
            event(&[2, 0], 2, 2),
            event(&[2, 0], 3, 4),
        ];
        let got = match_window(snapshot, game, &branch, shape, &events, &c)
            .unwrap()
            .unwrap();
        assert_eq!(
            got.iter().map(|s| s.endpoint.ply).collect::<Vec<_>>(),
            vec![0, 2, 3]
        );
        shape.mode = SequenceMode::UnorderedDistinctWitnesses;
        let events = [event(&[], 0, 7), event(&[2, 0], 2, 1), event(&[2, 0], 3, 2)];
        assert!(match_window(snapshot, game, &branch, shape, &events, &c)
            .unwrap()
            .is_some());
        assert!(match_window(snapshot, game, &branch, shape, &[event(&[], 2, 1)], &c).is_err());
        assert!(match_window(snapshot, game, &branch, shape, &[event(&[2, 1], 2, 1)], &c).is_err());
        assert!(
            match_window(snapshot, game, &branch, shape, &[event(&[2, 0], 2, 7)], &c)
                .unwrap()
                .is_none()
        );
        c.cancel();
        assert!(matches!(
            match_window(snapshot, game, &branch, shape, &events, &c),
            Err(Error::Cancelled)
        ));
    }
    #[test]
    fn distinct_against_exhaustive_subset_oracle() {
        let c = Cancel::default();
        for mut code in 0..8usize.pow(5) {
            let masks: [u16; 5] = std::array::from_fn(|_| {
                let a = (code % 8) as u16;
                code /= 8;
                a
            });
            let mut reachable = [false; 8];
            reachable[0] = true;
            for mask in masks {
                for set in (0..8).rev() {
                    if reachable[set] {
                        for step in 0..3 {
                            let b = 1 << step;
                            if set & b == 0 && usize::from(mask) & b != 0 {
                                reachable[set | b] = true;
                            }
                        }
                    }
                }
            }
            let got = distinct_witnesses(&masks, 3, &c).unwrap();
            assert_eq!(got.is_some(), reachable[7]);
            if let Some(w) = got {
                assert_eq!(w.iter().collect::<std::collections::BTreeSet<_>>().len(), 3);
                for (i, j) in w.into_iter().enumerate() {
                    assert_ne!(masks[j] & (1 << i), 0);
                }
            }
        }
    }
}
