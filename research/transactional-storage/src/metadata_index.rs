//! Shared experimental secondary key format. All writes occur in the same
//! native transaction as the associated game. Every indexed query is rechecked
//! against the semantic predicate, including truncated text keys.
use crate::{decode_header, id, split, Result, Store};
use plybyte_core::{Field, Filter, GameId, GameResult, Header, TextMatch};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
const WHITE: u8 = 1;
const BLACK: u8 = 2;
const EVENT: u8 = 3;
const SITE: u8 = 4;
const ECO: u8 = 5;
const YEAR: u8 = 6;
const WELO: u8 = 7;
const BELO: u8 = 8;
const RESULT: u8 = 9;
const DUP: u8 = 10;
const MAX_TEXT: usize = 128;
fn bounded(s: &str) -> &str {
    let mut n = s.len().min(MAX_TEXT);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    &s[..n]
}
fn text_key(field: u8, s: &str, exact: bool) -> Vec<u8> {
    let s = s.to_lowercase();
    let s = bounded(&s);
    let mut key = vec![field];
    for &b in s.as_bytes() {
        if b == 0 {
            key.extend_from_slice(&[0, 255])
        } else {
            key.push(b)
        }
    }
    if exact {
        key.extend_from_slice(&[0, 0]);
    }
    key
}
fn number(field: u8, value: u16) -> Vec<u8> {
    let mut k = vec![field];
    k.extend_from_slice(&value.to_be_bytes());
    k
}
pub(crate) fn result(r: GameResult) -> u16 {
    match r {
        GameResult::WhiteWin => 0,
        GameResult::BlackWin => 1,
        GameResult::Draw => 2,
        GameResult::Unfinished => 3,
        GameResult::Unknown => 4,
    }
}
fn with_id(mut k: Vec<u8>, id: GameId) -> Vec<u8> {
    k.extend_from_slice(&id.0.to_be_bytes());
    k
}
pub(crate) fn key_id(k: &[u8]) -> Result<GameId> {
    if k.len() < 9 {
        return Err("invalid secondary key".into());
    }
    id(&k[k.len() - 8..])
}
fn successor(mut p: Vec<u8>) -> Vec<u8> {
    while let Some(last) = p.pop() {
        if last < 255 {
            p.push(last + 1);
            return p;
        }
    }
    unreachable!("field namespace always has a successor")
}
pub(crate) fn duplicate_prefix(record: &[u8]) -> Result<Vec<u8>> {
    let mut h = decode_header(record)?;
    h.id = GameId(0);
    let (_, body) = split(record)?;
    let mut d = Sha256::new();
    d.update(bincode::serialize(&h)?);
    d.update(body);
    let mut p = vec![DUP];
    p.extend_from_slice(&d.finalize());
    Ok(p)
}
pub(crate) fn metadata_keys(id: GameId, bytes: Option<&[u8]>) -> Result<BTreeSet<Vec<u8>>> {
    let Some(b) = bytes else {
        return Ok(BTreeSet::new());
    };
    // Non-game records (generation metadata, fault test values) are not indexed.
    if !b.starts_with(super::MAGIC) {
        return Ok(BTreeSet::new());
    }
    let h = decode_header(b)?;
    if h.id != id {
        return Err("header ID differs from physical key".into());
    }
    let mut k = BTreeSet::new();
    for (field, value) in [
        (WHITE, h.white.name.as_deref()),
        (BLACK, h.black.name.as_deref()),
        (EVENT, h.event.name.as_deref()),
        (SITE, h.site.name.as_deref()),
        (ECO, h.eco.as_deref()),
    ] {
        if let Some(s) = value {
            k.insert(with_id(text_key(field, s, true), h.id));
        }
    }
    for (field, value) in [
        (YEAR, h.date.year_opt()),
        (WELO, h.white_elo),
        (BELO, h.black_elo),
        (RESULT, Some(result(h.result))),
    ] {
        if let Some(n) = value {
            k.insert(with_id(number(field, n), h.id));
        }
    }
    k.insert(with_id(duplicate_prefix(b)?, h.id));
    Ok(k)
}
pub(crate) fn keys(id: GameId, bytes: Option<&[u8]>) -> Result<BTreeSet<Vec<u8>>> {
    #[allow(unused_mut)]
    let mut keys = metadata_keys(id, bytes)?;
    #[cfg(feature = "consolidation")]
    keys.extend(crate::position_keys::keys(id, bytes)?);
    Ok(keys)
}
pub(crate) fn diff(
    id: GameId,
    old: Option<&[u8]>,
    new: Option<&[u8]>,
) -> Result<(Vec<Vec<u8>>, Vec<Vec<u8>>)> {
    let a = metadata_keys(id, old)?;
    let b = metadata_keys(id, new)?;
    #[allow(unused_mut)]
    let mut removed: Vec<_> = a.difference(&b).cloned().collect();
    #[allow(unused_mut)]
    let mut added: Vec<_> = b.difference(&a).cloned().collect();
    #[cfg(feature = "consolidation")]
    {
        let (r, a) = crate::position_keys::diff(id, old, new)?;
        removed.extend(r);
        added.extend(a);
    }
    Ok((removed, added))
}
fn range(
    scan: &mut impl FnMut(&[u8], &[u8]) -> Result<Vec<GameId>>,
    low: Vec<u8>,
    high: Vec<u8>,
) -> Result<BTreeSet<GameId>> {
    Ok(scan(&low, &high)?.into_iter().collect())
}
fn prefix(
    scan: &mut impl FnMut(&[u8], &[u8]) -> Result<Vec<GameId>>,
    k: Vec<u8>,
) -> Result<BTreeSet<GameId>> {
    let high = successor(k.clone());
    range(scan, k, high)
}
fn numbers(
    scan: &mut impl FnMut(&[u8], &[u8]) -> Result<Vec<GameId>>,
    field: u8,
    min: u16,
    max: u16,
) -> Result<BTreeSet<GameId>> {
    if min > max {
        return Ok(BTreeSet::new());
    }
    range(scan, number(field, min), successor(number(field, max)))
}
/// None means no safe narrowing; an exact predicate must still be evaluated.
pub fn candidates(db: &dyn Store, f: &Filter) -> Result<Option<BTreeSet<GameId>>> {
    if !db.indexed() {
        return Ok(None);
    }
    if let Some(ids) = db.native_query(f)? {
        return Ok(Some(ids.into_iter().collect()));
    }
    candidates_from(&mut |lo, hi| db.index_range(lo, hi), f)
}
pub(crate) fn candidates_from(
    scan: &mut impl FnMut(&[u8], &[u8]) -> Result<Vec<GameId>>,
    f: &Filter,
) -> Result<Option<BTreeSet<GameId>>> {
    Ok(match f {
        Filter::All | Filter::Not(_) => None,
        Filter::Text { field, mode, value } => {
            if *mode == TextMatch::Contains {
                return Ok(None);
            }
            let fields: &[u8] = match field {
                Field::White => &[WHITE],
                Field::Black => &[BLACK],
                Field::EitherPlayer => &[WHITE, BLACK],
                Field::Event => &[EVENT],
                Field::Site => &[SITE],
                Field::Eco => &[ECO],
            };
            let mut out = BTreeSet::new();
            for &field in fields {
                out.extend(prefix(
                    scan,
                    text_key(field, value, *mode == TextMatch::Exact),
                )?);
            }
            Some(out)
        }
        Filter::Year { min, max } => Some(numbers(scan, YEAR, *min, *max)?),
        Filter::EloBoth { min, max } => {
            let a = numbers(scan, WELO, *min, *max)?;
            let b = numbers(scan, BELO, *min, *max)?;
            Some(a.intersection(&b).copied().collect())
        }
        Filter::Result(r) => Some(prefix(scan, number(RESULT, result(*r)))?),
        Filter::And(fs) => {
            let mut out: Option<BTreeSet<GameId>> = None;
            for f in fs {
                if let Some(a) = candidates_from(scan, f)? {
                    out = Some(match out {
                        None => a,
                        Some(b) => a.intersection(&b).copied().collect(),
                    });
                    if out.as_ref().is_some_and(|a| a.is_empty()) {
                        break;
                    }
                }
            }
            out
        }
        Filter::Or(fs) => {
            let mut out = BTreeSet::new();
            for f in fs {
                let Some(a) = candidates_from(scan, f)? else {
                    return Ok(None);
                };
                out.extend(a);
            }
            Some(out)
        }
    })
}
fn normalized_header(b: &[u8]) -> Result<Header> {
    let mut h = decode_header(b)?;
    h.id = GameId(0);
    Ok(h)
}
pub fn duplicates(db: &dyn Store, record: &[u8]) -> Result<Vec<GameId>> {
    let header = normalized_header(record)?;
    let body = split(record)?.1;
    let mut ids = Vec::new();
    let mut check = |id: GameId, b: &[u8]| -> Result<()> {
        if b.starts_with(super::MAGIC) && normalized_header(b)? == header && split(b)?.1 == body {
            ids.push(id);
        }
        Ok(())
    };
    if let Some(candidates) = db.native_duplicates(record)? {
        for i in candidates {
            let b = db.get(i)?.ok_or("stale native duplicate index")?;
            check(i, &b)?;
        }
    } else if db.indexed() {
        for i in prefix(
            &mut |lo, hi| db.index_range(lo, hi),
            duplicate_prefix(record)?,
        )? {
            let b = db.get(i)?.ok_or("stale duplicate index")?;
            check(i, &b)?;
        }
    } else {
        db.scan(&mut check)?;
    }
    Ok(ids)
}

#[cfg(feature = "consolidation")]
include!("../../../crates/plybyte-native/src/shared_number_ranges.rs");
