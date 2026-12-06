//! Optional 20-bit mainline-only pawn feature reachability experiment.
//! Not a disk format, index option or proof of simultaneous occurrence.
use super::{semantics::pawn_shape_mask, MaterialQuery, PawnFlags};
use gigachess::{Color, Move, Role};
use plybyte_core::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PawnPossibility(u32);
impl PawnPossibility {
    pub const LOGICAL_BYTES: usize = 4;
    pub fn build(start: &Start, words: &[u8], c: &Cancel) -> Result<Self> {
        if !words.len().is_multiple_of(2) {
            return Err(Error::Corrupt("pawn summary moves2 size".into()));
        }
        let mut b = start.board()?;
        let mut ever = 0u16;
        let mut always = 1023u16;
        let mut prev = None;
        for i in 0..=words.len() / 2 {
            c.check()?;
            let now = [
                b.piece_bb(Color::White, Role::Pawn),
                b.piece_bb(Color::Black, Role::Pawn),
            ];
            if prev != Some(now) {
                let mask = pawn_shape_mask(&b);
                ever |= mask;
                always &= mask;
                prev = Some(now);
            }
            if let Some(w) = words.get(i * 2..i * 2 + 2) {
                b.play_fast(Move::from_word(u16::from_le_bytes([w[0], w[1]])))
                    .map_err(|_| Error::Corrupt("pawn summary moves2".into()))?;
            }
        }
        Ok(Self(u32::from(ever) | (u32::from(always) << 10)))
    }
    /// Necessary condition only, for every window and persistence length.
    pub fn possible(self, q: &MaterialQuery) -> bool {
        let ever = self.0 & 1023;
        let always = (self.0 >> 10) & 1023;
        let side = |s: usize, f: PawnFlags| {
            [f.doubled, f.passed, f.connected, f.isolated, f.backward]
                .into_iter()
                .enumerate()
                .all(|(i, want)| {
                    let bit = 1 << (s * 5 + i);
                    match want {
                        Some(true) => ever & bit != 0,
                        Some(false) => always & bit == 0,
                        None => true,
                    }
                })
        };
        (side(0, q.white.pawn_flags) && side(1, q.black.pawn_flags))
            || (q.ignore_colours && side(1, q.white.pawn_flags) && side(0, q.black.pawn_flags))
    }
}
