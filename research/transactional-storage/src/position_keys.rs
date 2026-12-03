//! Lab-only native transactional mainline posting layout.
//! One full reversible P3 key + game + ply + next word, no hash collisions.
//! The existing engine owns the commit; no external posting database.
use super::*;
use plybyte_core::{Cancel, Hit, Scope, Start};
use plybyte_index_lab::Index;
use std::collections::BTreeSet;

const PREFIX: u8 = 11;
pub(crate) fn keys(id: GameId, b: Option<&[u8]>) -> Result<BTreeSet<Vec<u8>>> {
    let Some(b) = b.filter(|b| b.starts_with(MAGIC)) else {
        return Ok(BTreeSet::new());
    };
    let g = decode(b)?;
    if g.header.id != id {
        return Err("position key game identity".into());
    }
    game_keys(&g)
}
fn game_keys(g: &Game) -> Result<BTreeSet<Vec<u8>>> {
    let mut keys = BTreeSet::new();
    Index::visit_game_positions(g, Scope::Mainline, &Cancel::default(), |pos, h| {
        let mut k = Vec::with_capacity(57);
        k.push(PREFIX);
        k.extend(pos);
        k.extend(h.game.0.to_be_bytes());
        k.extend(h.ply.to_be_bytes());
        k.extend(h.next.map_or(0, |m| u32::from(m) + 1).to_be_bytes());
        keys.insert(k);
        Ok(())
    })?;
    Ok(keys)
}
pub(crate) fn diff(
    id: GameId,
    old: Option<&[u8]>,
    new: Option<&[u8]>,
) -> Result<(Vec<Vec<u8>>, Vec<Vec<u8>>)> {
    // Edits to headers, comments or variations cannot change MAINLINE hits.
    // Verify decoded identities; skip replay when the move sequence is unchanged.
    if let (Some(a), Some(b)) = (
        old.filter(|b| b.starts_with(MAGIC)),
        new.filter(|b| b.starts_with(MAGIC)),
    ) {
        let (a, b) = (decode(a)?, decode(b)?);
        if a.header.id != id || b.header.id != id {
            return Err("position diff identity".into());
        }
        if a.start == b.start
            && a.line
                .moves
                .iter()
                .map(|n| n.word)
                .eq(b.line.moves.iter().map(|n| n.word))
        {
            return Ok((vec![], vec![]));
        }
        let (a, b) = (game_keys(&a)?, game_keys(&b)?);
        return Ok((
            a.difference(&b).cloned().collect(),
            b.difference(&a).cloned().collect(),
        ));
    }
    let (a, b) = (keys(id, old)?, keys(id, new)?);
    Ok((
        a.difference(&b).cloned().collect(),
        b.difference(&a).cloned().collect(),
    ))
}
pub fn visit(
    db: &dyn Store,
    start: &Start,
    visitor: &mut dyn FnMut(Hit) -> Result<()>,
) -> Result<()> {
    let mut lo = vec![PREFIX];
    lo.extend(Index::compact_key(start)?);
    let mut hi = lo.clone();
    while let Some(last) = hi.pop() {
        if last != 255 {
            hi.push(last + 1);
            break;
        }
    }
    db.visit_index_keys(&lo, &hi, &mut |k| {
        if k.len() != 57 || !k.starts_with(&lo) {
            return Err("bad position key".into());
        }
        let game = GameId(u64::from_be_bytes(k[41..49].try_into()?));
        let ply = u32::from_be_bytes(k[49..53].try_into()?);
        let next = u32::from_be_bytes(k[53..57].try_into()?);
        let next = if next == 0 {
            None
        } else {
            Some(u16::try_from(next - 1)?)
        };
        visitor(Hit {
            game,
            ply,
            next,
            variation: vec![],
        })
    })
}
