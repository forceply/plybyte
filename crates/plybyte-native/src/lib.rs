//! Native transactional `.pbyte` storage and search implementation (LMDB 1.0.3, `pg_`-isolated).
/// Internal static-dispatch polling contract: native resource leases and
/// borrowed common-query cancellation are observed by the same replay.
pub(crate) trait QueryCancel: Sync {
    fn check(&self) -> plybyte_core::Result<()>;
    fn native(&self) -> Option<&plybyte_core::Cancel> {
        None
    }
}
impl QueryCancel for plybyte_core::Cancel {
    fn native(&self) -> Option<&plybyte_core::Cancel> {
        Some(self)
    }
    fn check(&self) -> plybyte_core::Result<()> {
        plybyte_core::Cancel::check(self)
    }
}
impl QueryCancel for chessdb::query::Cancellation<'_> {
    fn check(&self) -> plybyte_core::Result<()> {
        (*self)
            .check()
            .map_err(crate::unified_api::shared_query_error)
    }
}

mod codec_guard;
mod legacy_header;
mod metadata_index;
mod runtime_guard;
#[allow(dead_code)]
mod sequence_support;
mod stored_metadata;
mod supplement_wire;
mod unified_api;
use bincode::Options;
use plybyte_core::{Annotation, Game, GameId, Header, Line, Node, Start};
use std::error::Error;
pub(crate) type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[allow(dead_code)]
pub(crate) type Bytes = Vec<u8>;
// Provisional compact record v2: header is independently decodable;
// the mainline is contiguous little-endian u16, with sparse annotations.
type Sparse = (u32, Annotation, Vec<Line>);
type Body = (Start, Vec<u16>, Vec<String>, Vec<Sparse>);
const MAGIC: &[u8; 4] = b"PBX2";
#[allow(dead_code)]
pub(crate) fn encode(game: &Game) -> Result<Bytes> {
    if legacy_header::LegacyResult::of(game.header.result).fact() != game.header.result {
        return Err("score requires native record facts".into());
    }
    encode_storage(game)
}

pub(crate) fn encode_storage(game: &Game) -> Result<Bytes> {
    if game.header.mainline_plies as usize != game.line.moves.len() {
        return Err("ply count mismatch".into());
    }
    let header = bincode::serialize(&legacy_header::wire_header(&game.header))?;
    let words: Vec<_> = game.line.moves.iter().map(|n| n.word).collect();
    let sparse: Vec<_> = game
        .line
        .moves
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            if n.annotation.before.is_empty()
                && n.annotation.after.is_empty()
                && n.annotation.nags.is_empty()
                && n.alternatives.is_empty()
            {
                None
            } else {
                Some((i as u32, n.annotation.clone(), n.alternatives.clone()))
            }
        })
        .collect();
    let mut out = Vec::with_capacity(8 + header.len() + words.len() * 2);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&u32::try_from(header.len())?.to_le_bytes());
    out.extend_from_slice(&header);
    bincode::serialize_into(
        &mut out,
        &(&game.start, words, &game.line.initial_comments, sparse),
    )?;
    let (h, b) = split(&out)?;
    codec_guard::header(h)?;
    codec_guard::body(b)?;
    Ok(out)
}
fn split(bytes: &[u8]) -> Result<(&[u8], &[u8])> {
    if bytes.len() > codec_guard::MAX_RECORD_BYTES {
        return Err("PBX2 record too large".into());
    }
    if bytes.len() < 8 || &bytes[..4] != MAGIC {
        return Err("bad record magic".into());
    }
    let len = u32::from_le_bytes(bytes[4..8].try_into()?) as usize;
    if len > bytes.len() - 8 {
        return Err("truncated record".into());
    }
    Ok(bytes[8..].split_at(len))
}
/// Fixed-field projection of our own trusted, validated PBX2 header table.
/// Does not replace full header decoding or validation of imported records.
#[cfg(test)]
pub(crate) fn header_identity(bytes: &[u8]) -> Result<(GameId, u32)> {
    let (h, rest) = split(bytes)?;
    if h.len() < 12 || !rest.is_empty() {
        return Err("bad split header projection".into());
    }
    Ok((
        GameId(u64::from_le_bytes(h[..8].try_into()?)),
        u32::from_le_bytes(h[h.len() - 4..].try_into()?),
    ))
}
#[allow(dead_code)]
pub(crate) fn decode_header(bytes: &[u8]) -> Result<Header> {
    let (h, _) = split(bytes)?;
    codec_guard::header(h)?;
    Ok(bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .reject_trailing_bytes()
        .deserialize::<legacy_header::OwnedHeader>(h)?
        .logical())
}
#[allow(dead_code)]
pub(crate) fn decode(bytes: &[u8]) -> Result<Game> {
    let (h, b) = split(bytes)?;
    codec_guard::header(h)?;
    codec_guard::body(b)?;
    let opts = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .reject_trailing_bytes();
    let header = opts.deserialize::<legacy_header::OwnedHeader>(h)?.logical();
    let (start, words, initial_comments, sparse): Body = opts.deserialize(b)?;
    if header.mainline_plies as usize != words.len() {
        return Err("ply count mismatch".into());
    }
    let mut moves: Vec<_> = words
        .into_iter()
        .map(|word| Node {
            word,
            annotation: Annotation {
                before: vec![],
                after: vec![],
                nags: vec![],
            },
            alternatives: vec![],
        })
        .collect();
    let mut prev = None;
    for (i, a, v) in sparse {
        if prev.is_some_and(|p| p >= i) {
            return Err("unordered sparse annotations".into());
        }
        let n = moves
            .get_mut(i as usize)
            .ok_or("sparse annotation out of range")?;
        n.annotation = a;
        n.alternatives = v;
        prev = Some(i);
    }
    Ok(Game {
        header,
        start,
        line: Line {
            initial_comments,
            moves,
        },
    })
}

#[allow(dead_code)]
fn id(bytes: &[u8]) -> Result<GameId> {
    Ok(GameId(u64::from_be_bytes(bytes.try_into()?)))
}

/// Historical differential-qualification vocabulary; not the public query API.
#[cfg(feature = "research")]
#[doc(hidden)]
pub mod advanced {
    pub use plybyte_index::advanced::records::{
        Bounds, Criteria, DateBound, DateRange, EcoBound, EcoRange, EloMode, EloRange, Needle,
        Player,
    };
    pub use plybyte_index::advanced::{
        parse_fragment, Fragment, FragmentQuery, Man, MoveNumbering,
    };
    pub use plybyte_index::{MaterialRange, Pattern};
}
mod database;
pub use database::*;
pub use unified_api::{
    CommitReceipt, DictionaryMaintenance, Mutation, MutationKey, ProfileOptions, StorageProfile,
    DATABASE_EXTENSION, FORMAT_REVISION, INDEX_VERSION,
};
#[cfg(feature = "research")]
#[doc(hidden)]
pub mod research {
    pub use crate::unified_api::{FragmentDiagnostics, IndexOptions};
}
