//! Experimental bounded execution helpers for the shared event contract.
//! These do not expose executable tactics, strategy, or manoeuvre predicates.
use chessdb::{
    events::{SequenceLimits, SequenceMode, SequenceShape, SequenceWitnessRef, StepWitnessRef},
    query::Snapshot,
    GameId, OccurrenceRef,
};

use plybyte_core::{Cancel, Error, Result};

pub const LIMITS: SequenceLimits = SequenceLimits::new(16, 256);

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
        let singleton = [StepWitnessRef::new(0, *endpoint, *number)];
        let mut one = shape;
        one.steps = 1;
        SequenceWitnessRef::new(snapshot, game, 0, branch, &singleton)
            .validate(one, LIMITS)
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
        _ => return Err(Error::Unsupported("sequence mode")),
    };
    let Some(indices) = indices else {
        return Ok(None);
    };
    let steps: Vec<_> = indices
        .into_iter()
        .enumerate()
        .map(|(i, j)| StepWitnessRef::new(i as u16, events[j].0, events[j].1))
        .collect();
    SequenceWitnessRef::new(snapshot, game, 0, branch, &steps)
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
    use chessdb::{query::VariationScope, MoveNumbering};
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
        let mut shape = SequenceShape::new(
            SequenceMode::OrderedSubsequence,
            3,
            1,
            20,
            10,
            MoveNumbering::Relative,
            VariationScope::AllVariations,
        );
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
