//! Compact native record columns. Logical Game/PBX2 transport is unchanged.
use super::{bad, MAX_PAYLOAD};
use crate::legacy_header::{LegacyResult, RatingWire};
use bincode::Options;
use plybyte_core::*;

type Tail = (
    [Option<EntityId>; 4],
    PartialDate,
    RatingWire,
    RatingWire,
    LegacyResult,
    Option<String>,
    Option<String>,
    std::collections::BTreeMap<String, String>,
);
fn opts() -> impl Options {
    bincode::DefaultOptions::new()
        .with_varint_encoding()
        .with_limit(MAX_PAYLOAD as u64)
        .reject_trailing_bytes()
}
pub fn header_identity(b: &[u8]) -> Result<(GameId, u32)> {
    if b.len() < 28 || b.len() > MAX_PAYLOAD {
        return Err(bad("compact header size"));
    }
    Ok((
        GameId(u64::from_le_bytes(b[..8].try_into().unwrap())),
        u32::from_le_bytes(b[8..12].try_into().unwrap()),
    ))
}
pub fn header(h: &Header, mut intern: impl FnMut(&str) -> Result<u32>) -> Result<Vec<u8>> {
    let mut b = Vec::with_capacity(48);
    b.extend(h.id.0.to_le_bytes());
    b.extend(h.mainline_plies.to_le_bytes());
    for e in [&h.white, &h.black, &h.event, &h.site] {
        let id = match e.name.as_deref() {
            None => 0,
            Some(s) => intern(s)?,
        };
        b.extend(id.to_le_bytes());
    }
    let tail = (
        [h.white.id, h.black.id, h.event.id, h.site.id],
        &h.date,
        RatingWire(h.white_elo),
        RatingWire(h.black_elo),
        LegacyResult::of(h.result),
        &h.eco,
        &h.round,
        &h.tags,
    );
    b.extend(opts().serialize(&tail).map_err(bad)?);
    if b.len() > MAX_PAYLOAD {
        return Err(bad("compact header limit"));
    }
    Ok(b)
}
/// Query-local header projection. This is not an owned Header or a
/// substitute for full record validation. The encoded suffix remains
/// untouched; write and seal verification still validate the full record.
pub(crate) struct OpeningProjection<'a> {
    pub id: GameId,
    pub plies: u32,
    pub names: [u32; 4],
    pub date: PartialDate,
    pub ratings: [Fact<u32>; 2],
    pub result: Fact<Score>,
    pub eco: Option<&'a str>,
}
type ScalarPrefix<'a> = (PartialDate, [Fact<u32>; 2], LegacyResult, Option<&'a str>);

/// Common compact record prefix: absent native entity IDs, ordinary
/// date/rating facts and short ECO. All unusual or malformed prefixes use
/// the authoritative serde decoder, including noncanonical historical bytes.
#[inline]
fn common_scalar_prefix(mut b: &[u8]) -> Option<(ScalarPrefix<'_>, &[u8])> {
    let [0, 0, 0, 0, tail @ ..] = b else {
        return None;
    };
    b = tail;
    fn narrow(b: &mut &[u8]) -> Option<u16> {
        match *b {
            [n @ 0..=250, tail @ ..] => {
                *b = tail;
                Some(u16::from(*n))
            }
            [251, lo, hi, tail @ ..] => {
                *b = tail;
                Some(u16::from_le_bytes([*lo, *hi]))
            }
            _ => None,
        }
    }
    fn byte(b: &mut &[u8]) -> Option<Option<u8>> {
        match *b {
            [0, tail @ ..] => {
                *b = tail;
                Some(None)
            }
            [1, n, tail @ ..] => {
                *b = tail;
                Some(Some(*n))
            }
            _ => None,
        }
    }
    fn rating(b: &mut &[u8]) -> Option<Fact<u32>> {
        match *b {
            [0, tail @ ..] => {
                *b = tail;
                Some(Fact::Missing)
            }
            [1, tail @ ..] => {
                *b = tail;
                narrow(b).map(|v| Fact::Value(u32::from(v)))
            }
            _ => None,
        }
    }
    let year = match b {
        [0, tail @ ..] => {
            b = tail;
            0
        }
        [1, tail @ ..] => {
            b = tail;
            let y = narrow(&mut b)?;
            if y == 0 {
                return None;
            }
            y
        }
        _ => return None,
    };
    let month = byte(&mut b)?;
    let day = byte(&mut b)?;
    let ratings = [rating(&mut b)?, rating(&mut b)?];
    let (result, b) = match b {
        [0, tail @ ..] => (LegacyResult::WhiteWin, tail),
        [1, tail @ ..] => (LegacyResult::BlackWin, tail),
        [2, tail @ ..] => (LegacyResult::Draw, tail),
        [3, tail @ ..] => (LegacyResult::Unfinished, tail),
        [4, tail @ ..] => (LegacyResult::Unknown, tail),
        _ => return None,
    };
    let (eco, rest) = match b {
        [0, tail @ ..] => (None, tail),
        [1, len @ 0..=250, tail @ ..] => {
            let (text, rest) = tail.split_at_checked(usize::from(*len))?;
            (Some(std::str::from_utf8(text).ok()?), rest)
        }
        _ => return None,
    };
    Some((
        (PartialDate { year, month, day }, ratings, result, eco),
        rest,
    ))
}

#[inline]
fn common_opening_prefix(b: &[u8]) -> Option<ScalarPrefix<'_>> {
    common_scalar_prefix(b).map(|(prefix, _)| prefix)
}

/// Full owned-tail decode only for the proven common representation.
/// A nonempty tag map, native entity ID, unusual fact or trailing byte
/// is always handled by the original full checked serde decoder.
#[inline]
fn common_owned_tail(b: &[u8]) -> Option<Tail> {
    let ((date, ratings, result, eco), rest) = common_scalar_prefix(b)?;
    let (round, rest) = match rest {
        [0, tail @ ..] => (None, tail),
        [1, len @ 0..=250, tail @ ..] => {
            let (text, tail) = tail.split_at_checked(usize::from(*len))?;
            (Some(std::str::from_utf8(text).ok()?), tail)
        }
        _ => return None,
    };
    // Empty bincode map and exact end of frame, not just a prefix.
    if rest != [0] {
        return None;
    }
    Some((
        [None; 4],
        date,
        RatingWire(ratings[0]),
        RatingWire(ratings[1]),
        result,
        eco.map(str::to_owned),
        round.map(str::to_owned),
        Default::default(),
    ))
}

fn serde_opening_prefix(b: &[u8]) -> Result<ScalarPrefix<'_>> {
    type Prefix<'a> = (
        [Option<EntityId>; 4],
        PartialDate,
        RatingWire,
        RatingWire,
        LegacyResult,
        Option<&'a str>,
    );
    let (_, date, white, black, result, eco): Prefix<'_> =
        opts().allow_trailing_bytes().deserialize(b).map_err(bad)?;
    Ok((date, [white.0, black.0], result, eco))
}
pub(crate) fn opening_projection(b: &[u8]) -> Result<OpeningProjection<'_>> {
    let (id, plies) = header_identity(b)?;
    let tail = &b[28..];
    let (date, ratings, result, eco) = match common_opening_prefix(tail) {
        Some(p) => p,
        None => serde_opening_prefix(tail)?,
    };
    let names =
        std::array::from_fn(|i| u32::from_le_bytes(b[12 + 4 * i..16 + 4 * i].try_into().unwrap()));
    Ok(OpeningProjection {
        id,
        plies,
        names,
        date,
        ratings,
        result: result.fact(),
        eco,
    })
}
/// Borrow the complete scalar header prefix, including round, without
/// deserializing unrelated tags or allocating any text.
pub(crate) fn borrowed_projection(b: &[u8]) -> Result<(OpeningProjection<'_>, Option<&str>)> {
    let (id, plies) = header_identity(b)?;
    type Prefix<'a> = (
        [Option<EntityId>; 4],
        PartialDate,
        RatingWire,
        RatingWire,
        LegacyResult,
        Option<&'a str>,
        Option<&'a str>,
    );
    let (_, date, white, black, result, eco, round): Prefix<'_> = opts()
        .allow_trailing_bytes()
        .deserialize(&b[28..])
        .map_err(bad)?;
    let names =
        std::array::from_fn(|i| u32::from_le_bytes(b[12 + 4 * i..16 + 4 * i].try_into().unwrap()));
    Ok((
        OpeningProjection {
            id,
            plies,
            names,
            date,
            ratings: [white.0, black.0],
            result: result.fact(),
            eco,
        },
        round,
    ))
}
pub fn decode_header(b: &[u8], mut name: impl FnMut(u32) -> Result<String>) -> Result<Header> {
    let (id, mainline_plies) = header_identity(b)?;
    let (ids, date, white_elo, black_elo, result, eco, round, tags): Tail =
        match common_owned_tail(&b[28..]) {
            Some(tail) => tail,
            None => opts().deserialize(&b[28..]).map_err(bad)?,
        };
    // Four fixed fields: no temporary heap vector before the owned Header.
    let mut entity = |i: usize| -> Result<Entity> {
        let n = u32::from_le_bytes(b[12 + 4 * i..16 + 4 * i].try_into().unwrap());
        Ok(Entity {
            id: ids[i],
            name: if n == 0 { None } else { Some(name(n)?) },
        })
    };
    let [white, black, event, site] = [entity(0)?, entity(1)?, entity(2)?, entity(3)?];
    Ok(Header {
        id,
        mainline_plies,
        white,
        black,
        event,
        site,
        date,
        white_elo: white_elo.0,
        black_elo: black_elo.0,
        result: result.fact(),
        eco,
        round,
        tags,
    })
}
// The header count provides framing. Standard starts have exactly 2 bytes/ply;
// nonstandard starts retain their precise logical representation in a prefix.
pub fn moves(g: &Game) -> Result<Vec<u8>> {
    let mut b = if g.start == Start::Standard {
        vec![]
    } else {
        opts().serialize(&g.start).map_err(bad)?
    };
    for n in &g.line.moves {
        b.extend(n.word.to_le_bytes());
    }
    Ok(b)
}
pub fn borrowed(b: &[u8], plies: u32) -> Result<(Start, &[u8])> {
    let n = (plies as usize)
        .checked_mul(2)
        .ok_or_else(|| bad("move count"))?;
    if b.len() > MAX_PAYLOAD || b.len() < n {
        return Err(bad("moves size"));
    }
    let (prefix, words) = b.split_at(b.len() - n);
    let start = if prefix.is_empty() {
        Start::Standard
    } else {
        let start: Start = opts().deserialize(prefix).map_err(bad)?;
        if start == Start::Standard {
            return Err(bad("noncanonical standard start"));
        }
        start
    };
    Ok((start, words))
}
fn blank(word: u16) -> Node {
    Node {
        word,
        annotation: Annotation {
            before: vec![],
            after: vec![],
            nags: vec![],
        },
        alternatives: vec![],
    }
}
pub fn line(words: &[u8]) -> Line {
    Line {
        initial_comments: vec![],
        moves: words
            .chunks_exact(2)
            .map(|v| blank(u16::from_le_bytes([v[0], v[1]])))
            .collect(),
    }
}
fn put(b: &mut Vec<u8>, n: usize) -> Result<()> {
    b.extend(u32::try_from(n).map_err(bad)?.to_le_bytes());
    Ok(())
}
fn branches(l: &Line, b: &mut Vec<u8>, depth: usize) -> Result<()> {
    if depth > 128 {
        return Err(bad("variation depth"));
    }
    put(
        b,
        l.moves
            .iter()
            .filter(|n| !n.alternatives.is_empty())
            .count(),
    )?;
    for (i, n) in l
        .moves
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.alternatives.is_empty())
    {
        put(b, i)?;
        put(b, n.alternatives.len())?;
        for alt in &n.alternatives {
            put(b, alt.moves.len())?;
            for m in &alt.moves {
                b.extend(m.word.to_le_bytes());
            }
            branches(alt, b, depth + 1)?;
        }
    }
    Ok(())
}
pub fn variations(l: &Line) -> Result<Option<Vec<u8>>> {
    if !l.moves.iter().any(|n| !n.alternatives.is_empty()) {
        return Ok(None);
    }
    let mut b = vec![];
    branches(l, &mut b, 0)?;
    if b.len() > MAX_PAYLOAD {
        return Err(bad("variation size"));
    }
    Ok(Some(b))
}
fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    if n > b.len() {
        return Err(bad("truncated variation"));
    }
    let (a, rest) = b.split_at(n);
    *b = rest;
    Ok(a)
}
fn count(b: &mut &[u8]) -> Result<usize> {
    Ok(u32::from_le_bytes(take(b, 4)?.try_into().unwrap()) as usize)
}
fn read_branches(l: &mut Line, b: &mut &[u8], depth: usize) -> Result<()> {
    if depth > 128 {
        return Err(bad("variation depth"));
    }
    let n = count(b)?;
    if n > l.moves.len() || n > b.len() / 8 {
        return Err(bad("variation branch count"));
    }
    let mut prev = None;
    for _ in 0..n {
        let i = count(b)?;
        if prev.is_some_and(|p| p >= i) {
            return Err(bad("variation branch order"));
        }
        prev = Some(i);
        let m = l.moves.get_mut(i).ok_or_else(|| bad("variation index"))?;
        let alts = count(b)?;
        if alts == 0 || alts > b.len() / 8 {
            return Err(bad("alternative count"));
        }
        for _ in 0..alts {
            let words = count(b)?
                .checked_mul(2)
                .ok_or_else(|| bad("variation words"))?;
            let mut alt = line(take(b, words)?);
            read_branches(&mut alt, b, depth + 1)?;
            m.alternatives.push(alt);
        }
    }
    Ok(())
}
pub fn apply_variations(l: &mut Line, mut b: &[u8]) -> Result<()> {
    if b.len() > MAX_PAYLOAD {
        return Err(bad("variation limit"));
    }
    read_branches(l, &mut b, 0)?;
    if !b.is_empty() {
        return Err(bad("trailing variation bytes"));
    }
    Ok(())
}
/// Borrowed preorder branch traversal. Paths match Hit::variation and the
/// annotation codec. No owned Line/Node construction. Bounds mirror the
/// existing owned decoder, including depth, counts and trailing bytes.
pub(crate) fn visit_variations<'a, V>(
    mut bytes: &'a [u8],
    mainline_plies: usize,
    cancel: &impl crate::QueryCancel,
    mut visit: impl FnMut(
        &[u32],
        &'a [u8],
    ) -> std::result::Result<(), chessdb::read::VisitError<Error, V>>,
) -> std::result::Result<(), chessdb::read::VisitError<Error, V>> {
    fn walk<'a, V>(
        b: &mut &'a [u8],
        plies: usize,
        path: &mut Vec<u32>,
        cancel: &impl crate::QueryCancel,
        visit: &mut impl FnMut(
            &[u32],
            &'a [u8],
        ) -> std::result::Result<(), chessdb::read::VisitError<Error, V>>,
    ) -> std::result::Result<(), chessdb::read::VisitError<Error, V>> {
        cancel.check().map_err(chessdb::read::VisitError::Driver)?;
        if path.len() > 256 {
            return Err(chessdb::read::VisitError::Driver(bad("variation depth")));
        }
        let n = count(b).map_err(chessdb::read::VisitError::Driver)?;
        if n > plies || n > b.len() / 8 {
            return Err(chessdb::read::VisitError::Driver(bad(
                "variation branch count",
            )));
        }
        let mut prev = None;
        for _ in 0..n {
            let i = count(b).map_err(chessdb::read::VisitError::Driver)?;
            if i >= plies || prev.is_some_and(|p| p >= i) {
                return Err(chessdb::read::VisitError::Driver(bad(
                    "variation branch order/index",
                )));
            }
            prev = Some(i);
            let alts = count(b).map_err(chessdb::read::VisitError::Driver)?;
            if alts == 0 || alts > b.len() / 8 {
                return Err(chessdb::read::VisitError::Driver(bad("alternative count")));
            }
            for j in 0..alts {
                cancel.check().map_err(chessdb::read::VisitError::Driver)?;
                if path.len() >= 256 {
                    return Err(chessdb::read::VisitError::Driver(bad("variation depth")));
                }
                let words = count(b)
                    .map_err(chessdb::read::VisitError::Driver)?
                    .checked_mul(2)
                    .ok_or_else(|| chessdb::read::VisitError::Driver(bad("variation words")))?;
                let line = take(b, words).map_err(chessdb::read::VisitError::Driver)?;
                path.extend([i as u32, j as u32]);
                visit(path, line)?;
                walk(b, words / 2, path, cancel, visit)?;
                path.truncate(path.len() - 2);
            }
        }
        Ok(())
    }
    if bytes.len() > MAX_PAYLOAD {
        return Err(chessdb::read::VisitError::Driver(bad("variation limit")));
    }
    walk(
        &mut bytes,
        mainline_plies,
        &mut Vec::new(),
        cancel,
        &mut visit,
    )?;
    if !bytes.is_empty() {
        return Err(chessdb::read::VisitError::Driver(bad(
            "trailing variation bytes",
        )));
    }
    Ok(())
}
type TextEntry = (Vec<u32>, Vec<String>, Vec<(u32, Annotation)>);
fn collect_text(l: &Line, path: &mut Vec<u32>, out: &mut Vec<TextEntry>) {
    let a: Vec<_> = l
        .moves
        .iter()
        .enumerate()
        .filter(|(_, n)| {
            !n.annotation.before.is_empty()
                || !n.annotation.after.is_empty()
                || !n.annotation.nags.is_empty()
        })
        .map(|(i, n)| (i as u32, n.annotation.clone()))
        .collect();
    if !a.is_empty() || !l.initial_comments.is_empty() {
        out.push((path.clone(), l.initial_comments.clone(), a));
    }
    for (i, n) in l.moves.iter().enumerate() {
        for (j, alt) in n.alternatives.iter().enumerate() {
            path.extend([i as u32, j as u32]);
            collect_text(alt, path, out);
            path.truncate(path.len() - 2);
        }
    }
}
pub fn annotations(l: &Line) -> Result<Option<Vec<u8>>> {
    let mut out = vec![];
    collect_text(l, &mut vec![], &mut out);
    if out.is_empty() {
        Ok(None)
    } else {
        Ok(Some(opts().serialize(&out).map_err(bad)?))
    }
}
/// Stream the existing bincode annotation column without allocating or
/// copying comment text. Verify attachment paths and local node indices
/// against a caller-provided native line-length lookup.
pub fn visit_annotation_items(
    mut bytes: &[u8],
    demand: chessdb::annotation::Demand,
    mut line_len: impl FnMut(&[u32]) -> chessdb::query::Result<u32>,
    mut visit: impl FnMut(chessdb::annotation::AnnotationRef<'_>) -> chessdb::query::Result<()>,
    cancel: chessdb::query::Cancellation<'_>,
) -> chessdb::query::Result<()> {
    use chessdb::{
        annotation::{AnnotationRef, Attachment, Kind, Placement, Value},
        query::QueryError as Q,
    };
    fn scalar(b: &mut &[u8]) -> chessdb::query::Result<u64> {
        opts()
            .deserialize_from(b)
            .map_err(|_| Q::Undecodable("annotation scalar"))
    }
    fn scalar32(b: &mut &[u8]) -> chessdb::query::Result<u32> {
        opts()
            .deserialize_from(b)
            .map_err(|_| Q::Undecodable("annotation u32"))
    }
    fn scalar16(b: &mut &[u8]) -> chessdb::query::Result<u16> {
        opts()
            .deserialize_from(b)
            .map_err(|_| Q::Undecodable("annotation u16"))
    }
    fn len(b: &mut &[u8]) -> chessdb::query::Result<usize> {
        let n = usize::try_from(scalar(b)?).map_err(|_| Q::ResourceLimit)?;
        if n > b.len() {
            return Err(Q::Undecodable("annotation length"));
        }
        Ok(n)
    }
    fn text<'a>(b: &mut &'a [u8]) -> chessdb::query::Result<&'a str> {
        let n = len(b)?;
        let (v, rest) = b.split_at(n);
        *b = rest;
        std::str::from_utf8(v).map_err(|_| Q::Undecodable("annotation UTF-8"))
    }
    if bytes.len() > MAX_PAYLOAD {
        return Err(Q::ResourceLimit);
    }
    let count = len(&mut bytes)?;
    let mut previous = [0u32; 256];
    let mut previous_len = None;
    let mut path = [0u32; 256];
    for _ in 0..count {
        cancel.check()?;
        let n = len(&mut bytes)?;
        if n > 256 || n % 2 != 0 {
            return Err(Q::Undecodable("annotation path"));
        }
        for p in &mut path[..n] {
            *p = scalar32(&mut bytes)?;
        }
        let path = &path[..n];
        if previous_len.is_some_and(|p| &previous[..p] >= path) {
            return Err(Q::Undecodable("annotation path order"));
        }
        previous[..n].copy_from_slice(path);
        previous_len = Some(n);
        let plies = line_len(path)?;
        let base = path
            .chunks_exact(2)
            .try_fold(0u32, |n, p| n.checked_add(p[0]).ok_or(Q::ResourceLimit))?;
        let initial = len(&mut bytes)?;
        for _ in 0..initial {
            cancel.check()?;
            visit(AnnotationRef::new(
                Attachment::Initial { path },
                {
                    let t = text(&mut bytes)?;
                    if demand.text {
                        Value::Text(t)
                    } else {
                        Value::Kind(Kind::Text)
                    }
                },
                None,
            ))?;
        }
        let nodes = len(&mut bytes)?;
        let mut prev = None;
        for _ in 0..nodes {
            cancel.check()?;
            let i = scalar32(&mut bytes)?;
            if i >= plies || prev.is_some_and(|p| p >= i) {
                return Err(Q::Undecodable("annotation node order or range"));
            }
            prev = Some(i);
            let ply = base
                .checked_add(i)
                .and_then(|p| p.checked_add(1))
                .ok_or(Q::ResourceLimit)?;
            for placement in [Placement::Before, Placement::After] {
                let texts = len(&mut bytes)?;
                for _ in 0..texts {
                    cancel.check()?;
                    visit(AnnotationRef::new(
                        Attachment::Move {
                            path,
                            ply,
                            placement,
                        },
                        {
                            let t = text(&mut bytes)?;
                            if demand.text {
                                Value::Text(t)
                            } else {
                                Value::Kind(Kind::Text)
                            }
                        },
                        None,
                    ))?;
                }
            }
            let nags = len(&mut bytes)?;
            for _ in 0..nags {
                cancel.check()?;
                let n = scalar16(&mut bytes)?;
                if n != 0 {
                    visit(AnnotationRef::new(
                        Attachment::Move {
                            path,
                            ply,
                            placement: Placement::Unspecified,
                        },
                        if demand.symbols {
                            Value::Symbol(n)
                        } else {
                            Value::Kind(Kind::Symbol)
                        },
                        None,
                    ))?;
                }
            }
        }
    }
    if !bytes.is_empty() {
        return Err(Q::Undecodable("annotation trailing bytes"));
    }
    cancel.check()
}
fn locate<'a>(l: &'a mut Line, path: &[u32]) -> Result<&'a mut Line> {
    if !path.len().is_multiple_of(2) || path.len() > 256 {
        return Err(bad("annotation path"));
    }
    let mut l = l;
    for p in path.chunks_exact(2) {
        l = l
            .moves
            .get_mut(p[0] as usize)
            .and_then(|n| n.alternatives.get_mut(p[1] as usize))
            .ok_or_else(|| bad("annotation variation"))?;
    }
    Ok(l)
}
pub fn apply_annotations(l: &mut Line, b: &[u8]) -> Result<()> {
    if b.len() > MAX_PAYLOAD {
        return Err(bad("annotation limit"));
    }
    let entries: Vec<TextEntry> = opts().deserialize(b).map_err(bad)?;
    let mut prev = None;
    for (path, comments, annotations) in entries {
        if prev.as_ref().is_some_and(|p: &Vec<u32>| p >= &path) {
            return Err(bad("annotation path order"));
        }
        let dest = locate(l, &path)?;
        prev = Some(path);
        dest.initial_comments = comments;
        let mut previous = None;
        for (i, a) in annotations {
            if previous.is_some_and(|p| p >= i) {
                return Err(bad("annotation node order"));
            }
            previous = Some(i);
            dest.moves
                .get_mut(i as usize)
                .ok_or_else(|| bad("annotation node"))?
                .annotation = a;
        }
    }
    Ok(())
}

#[cfg(test)]
mod prefix_tests {
    use super::*;
    #[test]
    fn owned_tail_matches_full_serde_and_never_accepts_trailing_or_truncated_frame() {
        for eco in [None, Some(""), Some("B20"), Some("é")] {
            for round in [None, Some(""), Some("3.2"), Some("十二")] {
                let mut payload = opts()
                    .serialize(&(
                        [None::<EntityId>; 4],
                        PartialDate {
                            year: 2024,
                            month: Some(2),
                            day: None,
                        },
                        RatingWire(Fact::Value(2400)),
                        RatingWire(Fact::Missing),
                        LegacyResult::Draw,
                        eco,
                        round,
                        std::collections::BTreeMap::<String, String>::new(),
                    ))
                    .unwrap();
                assert_eq!(
                    common_owned_tail(&payload).unwrap(),
                    opts().deserialize::<Tail>(&payload).unwrap()
                );
                for end in 0..payload.len() {
                    assert!(common_owned_tail(&payload[..end]).is_none());
                }
                payload.push(0);
                assert!(common_owned_tail(&payload).is_none());
                payload.pop();
                for i in 0..payload.len() {
                    let old = payload[i];
                    for byte in 0..=255 {
                        payload[i] = byte;
                        if let Some(fast) = common_owned_tail(&payload) {
                            assert_eq!(fast, opts().deserialize::<Tail>(&payload).unwrap());
                        }
                    }
                    payload[i] = old;
                }
            }
        }
    }

    #[test]
    fn common_prefix_matches_authoritative_serde_for_values_and_malformed_bytes() {
        let ratings = [
            Fact::Missing,
            Fact::Value(0),
            Fact::Value(250),
            Fact::Value(251),
            Fact::Value(2400),
            Fact::Value(65535),
            Fact::Value(65536),
            Fact::Value(u32::MAX),
            Fact::Undecodable,
            Fact::Unsupported,
        ];
        for year in [0, 1, 250, 251, 2026, 65535] {
            for (month, day) in [(None, None), (Some(1), Some(31)), (Some(255), None)] {
                for white in ratings {
                    for black in ratings {
                        for eco in [None, Some(""), Some("B20"), Some("é")] {
                            let payload = opts()
                                .serialize(&(
                                    [None::<EntityId>; 4],
                                    PartialDate { year, month, day },
                                    RatingWire(white),
                                    RatingWire(black),
                                    LegacyResult::Draw,
                                    eco,
                                ))
                                .unwrap();
                            let expected = serde_opening_prefix(&payload).unwrap();
                            if let Some(fast) = common_opening_prefix(&payload) {
                                assert_eq!(fast, expected);
                            }
                            for end in 0..payload.len() {
                                if let Some(fast) = common_opening_prefix(&payload[..end]) {
                                    assert_eq!(
                                        fast,
                                        serde_opening_prefix(&payload[..end]).unwrap()
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        // Mutate every byte of one common frame, not merely the length.
        let mut payload = opts()
            .serialize(&(
                [None::<EntityId>; 4],
                PartialDate {
                    year: 2024,
                    month: None,
                    day: None,
                },
                RatingWire(Fact::Value(2400)),
                RatingWire(Fact::Value(2300)),
                LegacyResult::Draw,
                Some("B20"),
            ))
            .unwrap();
        for at in 0..payload.len() {
            let old = payload[at];
            for b in 0..=255 {
                payload[at] = b;
                if let Some(fast) = common_opening_prefix(&payload) {
                    assert_eq!(
                        fast,
                        serde_opening_prefix(&payload).unwrap(),
                        "byte {at} value {b}"
                    );
                }
            }
            payload[at] = old;
        }
    }
}
