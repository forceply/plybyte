//! Shared normalized mainline corpus projection. No native-format metadata
//! or source slot numbers enter canonical game identity.
use crate::*;
use gigachess::{Board, Move};

/// Normalized one-based record identity; adapters must preserve its mapping.
/// Tags intentionally exclude format-private metadata; annotations are empty.
pub fn mainline_game(header: Header, start: Start, words: &[MoveWord]) -> Result<Game> {
    if words.len() != header.mainline_plies as usize {
        return Err(Error::Invalid("mainline ply count".into()));
    }
    Ok(Game {
        header,
        start,
        line: Line {
            initial_comments: vec![],
            moves: words
                .iter()
                .map(|&word| Node {
                    word,
                    annotation: Annotation {
                        before: vec![],
                        after: vec![],
                        nags: vec![],
                    },
                    alternatives: vec![],
                })
                .collect(),
        },
    })
}

/// Validate without allocating hit vectors. For import/verification, not a
/// replacement for the independent slow search oracle.
pub fn validate_game(game: &Game, cancel: &Cancel) -> Result<()> {
    fn line(mut board: Board, l: &Line, c: &Cancel, depth: usize) -> Result<()> {
        if depth > 128 {
            return Err(Error::Invalid("variation nesting exceeds 128".into()));
        }
        for n in &l.moves {
            c.check()?;
            for alt in &n.alternatives {
                if alt.moves.is_empty() {
                    return Err(Error::Invalid("empty alternative".into()));
                }
                line(board, alt, c, depth + 1)?;
            }
            let m = Move::from_word(n.word);
            if m != Move::NULL && !board.legal_moves().contains(&m) {
                return Err(Error::Corrupt(format!(
                    "noncanonical or illegal moves2 word {:04x}",
                    n.word
                )));
            }
            board
                .play(m)
                .map_err(|_| Error::Corrupt("illegal move".into()))?;
        }
        Ok(())
    }
    cancel.check()?;
    let h = &game.header;
    if h.mainline_plies as usize != game.line.moves.len() {
        return Err(Error::Corrupt("header ply count mismatch".into()));
    }
    let d = &h.date;
    if d.year == Some(0)
        || d.month.is_some_and(|m| !(1..=12).contains(&m))
        || d.day.is_some_and(|d| !(1..=31).contains(&d))
    {
        return Err(Error::Invalid("invalid partial date".into()));
    }
    if h.white_elo == Some(0) || h.black_elo == Some(0) {
        return Err(Error::Invalid(
            "zero rating represents unknown, use None".into(),
        ));
    }
    line(game.start.board()?, &game.line, cancel, 0)?;
    cancel.check()
}
