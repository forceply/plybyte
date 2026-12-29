#![forbid(unsafe_code)]

//! Independent experimental in-memory position index. Not a persistent format.
use gigachess::{Board, Color, Move, Role};
use plybyte_core::*;
use std::collections::{BTreeMap, BTreeSet};
pub mod advanced;

pub mod disk;

pub mod disk_readers;
mod generation;
mod metadata;
mod reach;
mod spill;
pub use reach::{MaterialRange, Pattern};
pub use spill::{create_scratch_dir, BuildLimits, SpillStats};
mod sparse;
mod streaming;
pub use generation::{Change, GenerationIndex};

// Legacy research aggregates consume only known, nonzero Elo values.
// This is a numeric projection, not a replacement for the canonical Fact.
fn known_rating(fact: Fact<u32>) -> Option<u32> {
    match fact {
        Fact::Value(n) if n != 0 => Some(n),
        _ => None,
    }
}
const COLORS: [Color; 2] = [Color::White, Color::Black];
const ROLES: [Role; 6] = [
    Role::Pawn,
    Role::Knight,
    Role::Bishop,
    Role::Rook,
    Role::Queen,
    Role::King,
];

/// Reversible semantic identity: 64 four-bit piece codes + eight state bytes.
/// Not a hash, and independent of Board96's transport/clock fields.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Key([u8; 40]);
impl Key {
    fn of(b: &Board) -> Self {
        let mut bytes = [0; 40];
        for (c, color) in COLORS.into_iter().enumerate() {
            for (r, role) in ROLES.into_iter().enumerate() {
                let mut bb = b.piece_bb(color, role);
                let code = (c * 6 + r + 1) as u8;
                while bb != 0 {
                    let sq = bb.trailing_zeros() as usize;
                    bytes[sq / 2] |= code << ((sq % 2) * 4);
                    bb &= bb - 1;
                }
            }
        }
        let rights = b.castling_rights();
        let mut rooks = [64; 4];
        for (i, rook) in rooks.iter_mut().enumerate() {
            if rights & (1 << i) != 0 {
                *rook = b.castling_rook_square(i as u8).index() as u8;
            }
        }
        let ep = b.legal_en_passant().map_or(64, |s| s.index() as u8);
        bytes[32..36].copy_from_slice(&[
            u8::from(b.turn() == Color::Black),
            u8::from(b.is_chess960()),
            rights,
            ep,
        ]);
        bytes[36..40].copy_from_slice(&rooks);
        Self(bytes)
    }

    fn from_shared_position(position: &chessdb::query::ExactPosition) -> Self {
        let full = position.key();
        let mut bytes = [0u8; 40];
        for i in 0..12 {
            let mut bb = u64::from_le_bytes(full[i * 8..i * 8 + 8].try_into().unwrap());
            while bb != 0 {
                let sq = bb.trailing_zeros() as usize;
                bytes[sq / 2] |= (i as u8 + 1) << ((sq % 2) * 4);
                bb &= bb - 1;
            }
        }
        bytes[32..].copy_from_slice(&full[96..]);
        Self(bytes)
    }
    fn pieces(&self) -> [u64; 12] {
        let mut out = [0; 12];
        for sq in 0..64 {
            let code = (self.0[sq / 2] >> ((sq % 2) * 4)) & 15;
            if code != 0 {
                out[(code - 1) as usize] |= 1u64 << sq;
            }
        }
        out
    }
    /// Preserve the original public experiment's 104-byte KV key.
    fn bytes(&self) -> [u8; 104] {
        let mut out = [0; 104];
        for (i, bb) in self.pieces().iter().enumerate() {
            out[i * 8..i * 8 + 8].copy_from_slice(&bb.to_le_bytes());
        }
        out[96..].copy_from_slice(&self.0[32..]);
        out
    }
    fn matches(&self, masks: &[PieceMask], turn: Option<u8>) -> bool {
        if turn.is_some_and(|t| t != self.0[32]) {
            return false;
        }
        let pieces = self.pieces();
        masks.iter().all(|m| {
            let bb = pieces[m.color as usize * 6 + m.role as usize];
            bb & m.required == m.required && bb & m.forbidden == 0
        })
    }

    fn fingerprint128(&self) -> (u64, u64) {
        use sha2::{Digest, Sha256};
        let bytes = Sha256::digest(self.0);
        (
            u64::from_be_bytes(bytes[..8].try_into().unwrap()),
            u64::from_be_bytes(bytes[8..16].try_into().unwrap()),
        )
    }
    fn fingerprint(&self, bits: u8) -> u64 {
        if bits == 128 {
            return self.fingerprint128().0;
        }
        // Explicit deterministic FNV-1a, candidate routing only.
        let mut h = 0xcbf29ce484222325u64;
        for &b in &self.0 {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
        match bits {
            0 => 0,
            64 => h,
            _ => h & ((1u64 << bits) - 1),
        }
    }
}

/// Prepared exact mainline predicate for streaming next-move aggregation.
/// Occupancy and piece masks reject most boards before the existing canonical
/// exact identity is computed. Legal en-passant, variant and rook squares
/// remain part of exact equality; clocks are not.
pub struct MainlineExact {
    target: Key,
    occupied: [u64; 2],
    pieces: [u64; 12],
}
impl MainlineExact {
    pub fn new(start: &Start) -> Result<Self> {
        let b = start.board()?;
        let target = Key::of(&b);
        Ok(Self {
            pieces: target.pieces(),
            target,
            occupied: COLORS.map(|c| b.occ_color(c)),
        })
    }
    pub fn is_standard_start(&self) -> bool {
        self.matches(&Board::startpos())
    }
    fn matches(&self, b: &Board) -> bool {
        self.target.0[32] == u8::from(b.turn() == Color::Black)
            && self.target.0[33] == u8::from(b.is_chess960())
            && self.target.0[34] == b.castling_rights()
            && COLORS
                .iter()
                .enumerate()
                .all(|(i, &c)| b.occ_color(c) == self.occupied[i])
            && self
                .pieces
                .iter()
                .enumerate()
                .all(|(i, &bb)| b.piece_bb(COLORS[i / 6], ROLES[i % 6]) == bb)
            && Key::of(b) == self.target
    }
    pub fn visit_next(
        &self,
        start: &Start,
        words: &[u8],
        occurrences: Occurrences,
        c: &Cancel,
        mut visit: impl FnMut(Option<MoveWord>) -> Result<()>,
    ) -> Result<()> {
        c.check()?;
        if !words.len().is_multiple_of(2) || words.len() / 2 > u32::MAX as usize {
            return Err(Error::Invalid("exact mainline frame".into()));
        }
        let mut b = start.board()?;
        for word in words.chunks_exact(2) {
            c.check()?;
            let word = u16::from_le_bytes([word[0], word[1]]);
            if self.matches(&b) {
                visit(Some(word))?;
                if occurrences == Occurrences::FirstPerGame {
                    return c.check();
                }
            }
            // Exact EP identity may call legal_moves, so keep checker state.
            b.play_checkered(Move::from_word(word))
                .map_err(|_| Error::Corrupt("illegal exact mainline move".into()))?;
        }
        if self.matches(&b) {
            visit(None)?;
        }
        c.check()
    }
    pub fn accumulate_next(
        &self,
        start: &Start,
        words: &[u8],
        occurrences: Occurrences,
        header: &Header,
        stats: &mut BTreeMap<Option<MoveWord>, OpeningStats>,
        c: &Cancel,
    ) -> Result<()> {
        self.visit_next(start, words, occurrences, c, |next| {
            accumulate(stats, next, header);
            Ok(())
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    GameIds,
    Ply,
    NextMove,
    Adaptive,
    AdaptiveCached,
    AdaptiveMeta,
    Sparse,
    SparseSorted,
    Hybrid,
    Roaring,
}
#[derive(Clone, Debug)]
struct Ref {
    game: GameId,
    path: Vec<u32>,
    ply: u32,
}
#[derive(Debug)]
enum Posting {
    Games(Vec<GameId>),
    Bitmap(roaring::RoaringTreemap),
    Plies(Vec<Ref>),
    Direct(Vec<Hit>),
    Single(Hit),
    Packed(streaming::Packed),
}
fn put(mut n: u64, bytes: &mut Vec<u8>) {
    while n >= 128 {
        bytes.push((n as u8 & 127) | 128);
        n >>= 7;
    }
    bytes.push(n as u8);
}
fn get(bytes: &[u8], at: &mut usize) -> Result<u64> {
    let mut n = 0;
    for shift in (0..64).step_by(7) {
        let b = *bytes
            .get(*at)
            .ok_or_else(|| Error::Corrupt("short posting".into()))?;
        *at += 1;
        if shift == 63 && b > 1 {
            return Err(Error::Corrupt("posting overflow".into()));
        }
        n |= u64::from(b & 127) << shift;
        if b < 128 {
            return Ok(n);
        }
    }
    Err(Error::Corrupt("posting overflow".into()))
}
fn pack(hits: &[Hit]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut prev = 0;
    for h in hits {
        put(h.game.0 - prev, &mut bytes);
        prev = h.game.0;
        put(h.ply.into(), &mut bytes);
        put(h.variation.len() as u64, &mut bytes);
        for &p in &h.variation {
            put(p.into(), &mut bytes);
        }
        put(h.next.map_or(0, |n| u64::from(n) + 1), &mut bytes);
    }
    bytes
}
/// Decode one hit into reusable path storage. Shared by complete and
/// selective readers so corruption checks cannot diverge.
fn unpack_hit(bytes: &[u8], at: &mut usize, id: &mut u64, h: &mut Hit) -> Result<()> {
    *id = id
        .checked_add(get(bytes, at)?)
        .ok_or_else(|| Error::Corrupt("id overflow".into()))?;
    h.game = GameId(*id);
    h.ply = u32::try_from(get(bytes, at)?).map_err(|_| Error::Corrupt("ply overflow".into()))?;
    let len = get(bytes, at)?;
    if len > 256 || len % 2 != 0 {
        return Err(Error::Corrupt("path length".into()));
    }
    h.variation.clear();
    for _ in 0..len {
        h.variation.push(
            u32::try_from(get(bytes, at)?).map_err(|_| Error::Corrupt("path overflow".into()))?,
        );
    }
    let m = get(bytes, at)?;
    h.next = if m == 0 {
        None
    } else {
        Some(u16::try_from(m - 1).map_err(|_| Error::Corrupt("move overflow".into()))?)
    };
    Ok(())
}
fn empty_hit() -> Hit {
    Hit {
        game: GameId(0),
        variation: Vec::new(),
        ply: 0,
        next: None,
    }
}
fn unpack(bytes: &[u8], cancel: &Cancel) -> Result<Vec<Hit>> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut id = 0u64;
    while at < bytes.len() {
        cancel.check()?;
        let mut h = empty_hit();
        unpack_hit(bytes, &mut at, &mut id, &mut h)?;
        out.push(h);
    }
    Ok(out)
}

fn play(b: &mut Board, word: u16) -> Result<()> {
    let m = Move::from_word(word);
    if m.is_null() {
        b.make_null_move_hashed()
            .map_err(|_| Error::Corrupt("illegal null".into()))?;
    } else {
        if !b.legal_moves().contains(&m) {
            return Err(Error::Corrupt("illegal move".into()));
        }
        b.play(m)
            .map_err(|_| Error::Corrupt("illegal move".into()))?;
    }
    Ok(())
}
struct Walker<'a, F> {
    id: GameId,
    cancel: &'a Cancel,
    scope: Scope,
    visit: F,
}
impl<F: FnMut(Key, Hit) -> Result<bool>> Walker<'_, F> {
    fn line(&mut self, mut b: Board, line: &Line, base: u32, path: &[u32]) -> Result<bool> {
        if path.len() > 256 {
            return Err(Error::Invalid("variation depth".into()));
        }
        let mut branches = Vec::new();
        for (i, node) in line.moves.iter().enumerate() {
            self.cancel.check()?;
            let i = u32::try_from(i).map_err(|_| Error::Invalid("ply overflow".into()))?;
            let ply = base
                .checked_add(i)
                .ok_or_else(|| Error::Invalid("ply overflow".into()))?;
            if !(self.visit)(
                Key::of(&b),
                Hit {
                    game: self.id,
                    variation: path.to_vec(),
                    ply,
                    next: Some(node.word),
                },
            )? {
                return Ok(false);
            }
            if self.scope == Scope::AllVariations && !node.alternatives.is_empty() {
                branches.push((b, i, ply, &node.alternatives));
            }
            play(&mut b, node.word)?;
        }
        let end = u32::try_from(line.moves.len())
            .ok()
            .and_then(|n| base.checked_add(n))
            .ok_or_else(|| Error::Invalid("ply overflow".into()))?;
        self.cancel.check()?;
        if !(self.visit)(
            Key::of(&b),
            Hit {
                game: self.id,
                variation: path.to_vec(),
                ply: end,
                next: None,
            },
        )? {
            return Ok(false);
        }
        for (board, i, ply, alternatives) in branches {
            for (j, alt) in alternatives.iter().enumerate() {
                let mut p = path.to_vec();
                p.extend([
                    i,
                    u32::try_from(j).map_err(|_| Error::Invalid("alternative overflow".into()))?,
                ]);
                if !self.line(board, alt, ply, &p)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}
fn walk_until(
    g: &Game,
    scope: Scope,
    cancel: &Cancel,
    visit: impl FnMut(Key, Hit) -> Result<bool>,
) -> Result<bool> {
    if g.line.moves.len() != g.header.mainline_plies as usize {
        return Err(Error::Corrupt("ply count".into()));
    }
    Walker {
        id: g.header.id,
        cancel,
        scope,
        visit,
    }
    .line(g.start.board()?, &g.line, 0, &[])
}
fn walk(
    g: &Game,
    scope: Scope,
    cancel: &Cancel,
    mut visit: impl FnMut(Key, Hit) -> Result<()>,
) -> Result<()> {
    walk_until(g, scope, cancel, |k, h| {
        visit(k, h)?;
        Ok(true)
    })
    .map(|_| ())
}
fn next_at(g: &Game, r: &Ref) -> Result<Option<u16>> {
    let mut line = &g.line;
    let mut base = 0u32;
    for pair in r.path.chunks_exact(2) {
        base = base
            .checked_add(pair[0])
            .ok_or_else(|| Error::Corrupt("path overflow".into()))?;
        line = line
            .moves
            .get(pair[0] as usize)
            .and_then(|n| n.alternatives.get(pair[1] as usize))
            .ok_or_else(|| Error::Corrupt("bad path".into()))?;
    }
    let i = r
        .ply
        .checked_sub(base)
        .ok_or_else(|| Error::Corrupt("bad ply".into()))? as usize;
    if i > line.moves.len() {
        return Err(Error::Corrupt("bad ply".into()));
    }
    Ok(line.moves.get(i).map(|n| n.word))
}
fn key_at(g: &Game, h: &Hit, cancel: &Cancel) -> Result<Key> {
    if !h.variation.len().is_multiple_of(2) || h.variation.len() > 256 {
        return Err(Error::Corrupt("bad path".into()));
    }
    let mut board = g.start.board()?;
    let mut line = &g.line;
    let mut base = 0u32;
    for pair in h.variation.chunks_exact(2) {
        let i = pair[0] as usize;
        let prefix = line
            .moves
            .get(..i)
            .ok_or_else(|| Error::Corrupt("bad variation path".into()))?;
        for node in prefix {
            cancel.check()?;
            play(&mut board, node.word)?;
        }
        line = line
            .moves
            .get(i)
            .and_then(|n| n.alternatives.get(pair[1] as usize))
            .ok_or_else(|| Error::Corrupt("bad variation path".into()))?;
        base = base
            .checked_add(pair[0])
            .ok_or_else(|| Error::Corrupt("ply overflow".into()))?;
    }
    let n = h
        .ply
        .checked_sub(base)
        .ok_or_else(|| Error::Corrupt("invalid ply".into()))? as usize;
    let prefix = line
        .moves
        .get(..n)
        .ok_or_else(|| Error::Corrupt("invalid ply".into()))?;
    for node in prefix {
        cancel.check()?;
        play(&mut board, node.word)?;
    }
    if line.moves.get(n).map(|n| n.word) != h.next {
        return Err(Error::Corrupt("stored next move mismatch".into()));
    }
    Ok(Key::of(&board))
}
/// Source must return immutable records for its snapshot ID. No assumption about storage engine.
pub trait Source {
    fn id(&self) -> Snapshot;
    fn game(&self, id: GameId, cancel: &Cancel) -> Result<Game>;
    fn header(&self, id: GameId) -> Result<Header>;
}
/// Adapter for P1/P2's existing storage-independent snapshot contract.
pub struct SnapshotSource<'a>(pub &'a dyn StorageSnapshot);
impl Source for SnapshotSource<'_> {
    fn id(&self) -> Snapshot {
        self.0.id()
    }
    fn game(&self, id: GameId, cancel: &Cancel) -> Result<Game> {
        self.0.game(id, cancel)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.0.header(id)
    }
}

type Stats = BTreeMap<Option<MoveWord>, OpeningStats>;

enum Found<'a> {
    Borrowed(&'a Posting),
    Owned(Posting),
}
impl std::ops::Deref for Found<'_> {
    type Target = Posting;
    fn deref(&self) -> &Posting {
        match self {
            Self::Borrowed(p) => p,
            Self::Owned(p) => p,
        }
    }
}
pub struct Index {
    snapshot: Snapshot,
    entries: BTreeMap<Key, Posting>,
    ids: Vec<GameId>,
    mode: Mode,
    cached: BTreeMap<Key, [Stats; 4]>,
    sparse: BTreeMap<u64, Vec<Hit>>,
    sparse_flat: sparse::FlatSparse,
    fingerprint_bits: u8,
    metadata: Option<metadata::Metadata>,
    hot: BTreeMap<Key, [roaring::RoaringTreemap; 2]>,
    reach: BTreeMap<GameId, reach::Reach>,
}
impl Index {
    pub fn build(
        snapshot: Snapshot,
        games: impl IntoIterator<Item = Game>,
        mode: Mode,
        cancel: &Cancel,
    ) -> Result<Self> {
        Self::build_with_fingerprint_bits(snapshot, games, mode, 64, cancel)
    }
    /// Reduced fingerprints are for adversarial collision conformance, not production configuration.
    pub fn build_with_fingerprint_bits(
        snapshot: Snapshot,
        games: impl IntoIterator<Item = Game>,
        mode: Mode,
        bits: u8,
        cancel: &Cancel,
    ) -> Result<Self> {
        Self::build_internal(snapshot, games, mode, bits, None, cancel).map(|(index, _)| index)
    }
    /// Build with scratch limits and one partition's temporary groups resident at a time.
    pub fn build_partitioned(
        snapshot: Snapshot,
        games: impl IntoIterator<Item = Game>,
        mode: Mode,
        scratch: &std::path::Path,
        limits: BuildLimits,
        cancel: &Cancel,
    ) -> Result<(Self, SpillStats)> {
        Self::build_internal(
            snapshot,
            games,
            mode,
            64,
            Some(spill::Spill::new(scratch, limits)?),
            cancel,
        )
    }
    fn build_internal(
        snapshot: Snapshot,
        games: impl IntoIterator<Item = Game>,
        mode: Mode,
        bits: u8,
        mut spill: Option<spill::Spill>,
        cancel: &Cancel,
    ) -> Result<(Self, SpillStats)> {
        if bits > 64 {
            return Err(Error::Invalid("fingerprint width".into()));
        }
        let mut raw = BTreeMap::<Key, Vec<Hit>>::new();
        let mut metadata =
            matches!(mode, Mode::AdaptiveMeta | Mode::Hybrid).then(metadata::Metadata::default);
        let mut reach = BTreeMap::new();
        let mut ids = BTreeSet::new();
        let mut headers = BTreeMap::new();
        for g in games {
            cancel.check()?;
            if !ids.insert(g.header.id) {
                return Err(Error::Invalid("duplicate game id".into()));
            }
            if let Some(m) = &mut metadata {
                m.insert(&g.header);
            }
            if mode == Mode::AdaptiveCached {
                headers.insert(g.header.id, g.header.clone());
            }
            let mut summary = reach::Reach::default();
            walk(&g, Scope::AllVariations, cancel, |k, h| {
                if mode == Mode::Hybrid {
                    summary.observe(&k);
                }
                if let Some(spill) = &mut spill {
                    spill.push(k, h)?;
                } else {
                    raw.entry(k).or_default().push(h);
                }
                Ok(())
            })?;
            if mode == Mode::Hybrid {
                reach.insert(g.header.id, summary);
            }
        }
        let mut entries = BTreeMap::new();
        let mut cached = BTreeMap::new();
        let mut sparse = BTreeMap::<u64, Vec<Hit>>::new();
        let mut sparse_flat = sparse::FlatSparse::default();
        let mut hot = BTreeMap::new();
        if let Some(spill) = &mut spill {
            spill.finish()?;
        }
        let stats = spill
            .as_ref()
            .map_or_else(SpillStats::default, spill::Spill::stats);
        let mut groups = Some(raw);
        let partitions = spill.as_ref().map_or(1, spill::Spill::partitions);
        for i in 0..partitions {
            let groups = if let Some(spill) = &spill {
                spill.read(i, cancel)?
            } else {
                groups.take().unwrap()
            };
            for (key, mut hits) in groups {
                cancel.check()?;
                // Stable order preserves the independent oracle's traversal order for each game.
                hits.sort_by_key(|h| h.game);
                if (mode == Mode::AdaptiveCached && hits.len() >= 8)
                    || (mode == Mode::Hybrid && hits.len() >= 128)
                {
                    let mut stats: [Stats; 4] = std::array::from_fn(|_| BTreeMap::new());
                    let mut previous_all = None;
                    let mut previous_main = None;
                    for h in &hits {
                        cancel.check()?;
                        let (result, ratings) = if let Some(meta) = &metadata {
                            let m = meta.get(h.game)?;
                            (m.result, m.ratings)
                        } else {
                            let h = &headers[&h.game];
                            (
                                h.result,
                                [known_rating(h.white_elo), known_rating(h.black_elo)],
                            )
                        };
                        accumulate_numeric(&mut stats[3], h.next, result, ratings);
                        if previous_all != Some(h.game) {
                            accumulate_numeric(&mut stats[2], h.next, result, ratings);
                            previous_all = Some(h.game);
                        }
                        if h.variation.is_empty() {
                            accumulate_numeric(&mut stats[1], h.next, result, ratings);
                            if previous_main != Some(h.game) {
                                accumulate_numeric(&mut stats[0], h.next, result, ratings);
                                previous_main = Some(h.game);
                            }
                        }
                    }
                    cached.insert(key.clone(), stats);
                }
                if matches!(mode, Mode::Sparse | Mode::SparseSorted | Mode::Hybrid)
                    && hits.len() == 1
                {
                    let fp = key.fingerprint(bits);
                    let h = hits.pop().unwrap();
                    if mode == Mode::Sparse {
                        sparse.entry(fp).or_default().push(h);
                    } else {
                        sparse_flat.push(fp, h)?;
                    }
                    continue;
                }
                if matches!(mode, Mode::AdaptiveMeta | Mode::Hybrid) && hits.len() >= 128 {
                    let all = hits.iter().map(|h| h.game.0).collect();
                    let main = hits
                        .iter()
                        .filter(|h| h.variation.is_empty())
                        .map(|h| h.game.0)
                        .collect();
                    hot.insert(key.clone(), [main, all]);
                }
                let p = match mode {
                    Mode::Roaring => Posting::Bitmap(hits.iter().map(|h| h.game.0).collect()),
                    Mode::GameIds => Posting::Games(
                        hits.iter()
                            .map(|h| h.game)
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect(),
                    ),
                    Mode::Ply => Posting::Plies(
                        hits.into_iter()
                            .map(|h| Ref {
                                game: h.game,
                                path: h.variation,
                                ply: h.ply,
                            })
                            .collect(),
                    ),
                    Mode::NextMove => Posting::Direct(hits),
                    Mode::Adaptive
                    | Mode::AdaptiveCached
                    | Mode::AdaptiveMeta
                    | Mode::Sparse
                    | Mode::SparseSorted
                    | Mode::Hybrid
                        if hits.len() == 1 =>
                    {
                        Posting::Single(hits.pop().unwrap())
                    }
                    Mode::Adaptive
                    | Mode::AdaptiveCached
                    | Mode::AdaptiveMeta
                    | Mode::Sparse
                    | Mode::SparseSorted
                    | Mode::Hybrid
                        if hits.len() >= 8 =>
                    {
                        Posting::Packed(streaming::Packed::new(&hits))
                    }
                    Mode::Adaptive
                    | Mode::AdaptiveCached
                    | Mode::AdaptiveMeta
                    | Mode::Sparse
                    | Mode::SparseSorted
                    | Mode::Hybrid => Posting::Direct(hits),
                };
                entries.insert(key, p);
            }
        }
        sparse_flat.finish();
        cancel.check()?;
        Ok((
            Self {
                snapshot,
                entries,
                ids: ids.into_iter().collect(),
                mode,
                cached,
                sparse,
                sparse_flat,
                fingerprint_bits: bits,
                metadata,
                hot,
                reach,
            },
            stats,
        ))
    }
    /// Stream exact semantic observations using the shared P3 traversal.
    pub fn visit_game_positions(
        game: &Game,
        scope: Scope,
        cancel: &Cancel,
        mut visitor: impl FnMut([u8; 40], Hit) -> Result<()>,
    ) -> Result<()> {
        walk(game, scope, cancel, |key, hit| visitor(key.0, hit))
    }
    /// Compact reversible exact key used by the in-memory dictionary.
    pub fn compact_key(start: &Start) -> Result<[u8; 40]> {
        Ok(Key::of(&start.board()?).0)
    }
    fn lookup(
        &self,
        source: &impl Source,
        key: &Key,
        cancel: &Cancel,
    ) -> Result<Option<Found<'_>>> {
        cancel.check()?;
        if let Some(p) = self.entries.get(key) {
            return Ok(Some(Found::Borrowed(p)));
        }
        let fp = key.fingerprint(self.fingerprint_bits);
        let candidates = self
            .sparse
            .get(&fp)
            .into_iter()
            .flatten()
            .cloned()
            .map(Ok)
            .chain(self.sparse_flat.candidates(fp));
        // Every candidate gets exact board reconstruction; never trust a hash match.
        let mut found = None;
        for h in candidates {
            cancel.check()?;
            let h = h?;
            let game = source.game(h.game, cancel)?;
            if game.header.id != h.game {
                return Err(Error::Corrupt("source id mismatch".into()));
            }
            if key_at(&game, &h, cancel)? == *key {
                if found.is_some() {
                    return Err(Error::Corrupt("duplicate singleton key".into()));
                }
                found = Some(Found::Owned(Posting::Single(h)));
            }
        }
        Ok(found)
    }
    pub fn key_payload_bytes(&self) -> usize {
        self.entries.len() * 40
            + self.sparse.values().map(|v| v.len() * 8).sum::<usize>()
            + self.sparse_flat.len() * 8
    }
    pub fn flat_sparse_allocated_bytes(&self) -> usize {
        self.sparse_flat.allocated_bytes()
    }
    pub fn metadata_payload_bytes(&self) -> usize {
        self.metadata.as_ref().map_or(0, metadata::Metadata::bytes)
            + self
                .hot
                .values()
                .flat_map(|v| v.iter())
                .map(roaring::RoaringTreemap::serialized_size)
                .sum::<usize>()
    }
    fn select_metadata(
        &self,
        f: &Filter,
        cancel: &Cancel,
    ) -> Result<Option<roaring::RoaringTreemap>> {
        if f == &Filter::All {
            return Ok(None);
        }
        match &self.metadata {
            Some(m) => m.select(f, cancel),
            None => Ok(None),
        }
    }
    /// Experimental full semantic key, not a frozen persistence format.
    pub fn exact_key(start: &Start) -> Result<[u8; 104]> {
        Ok(Key::of(&start.board()?).bytes())
    }
    /// Export exact, ordered occurrence lists as binary values for independent storage experiments.
    /// Only direct/adaptive modes carry enough data without consulting a source.
    pub fn visit_packed(
        &self,
        cancel: &Cancel,
        mut visitor: impl FnMut([u8; 104], &[u8]) -> Result<()>,
    ) -> Result<()> {
        if !self.sparse.is_empty() || self.sparse_flat.len() != 0 {
            return Err(Error::Unsupported(
                "sparse export requires exact key reconstruction",
            ));
        }
        for (key, p) in &self.entries {
            cancel.check()?;
            match p {
                Posting::Direct(v) => visitor(key.bytes(), &pack(v))?,
                Posting::Single(h) => visitor(key.bytes(), &pack(std::slice::from_ref(h)))?,
                Posting::Packed(v) => visitor(key.bytes(), &v.bytes)?,
                _ => {
                    return Err(Error::Unsupported(
                        "posting export requires direct occurrences",
                    ))
                }
            }
        }
        Ok(())
    }
    pub fn decode_posting(bytes: &[u8], cancel: &Cancel) -> Result<Vec<Hit>> {
        unpack(bytes, cancel)
    }
    pub fn position_count(&self) -> usize {
        self.entries.len()
            + self.sparse.values().map(Vec::len).sum::<usize>()
            + self.sparse_flat.len()
    }
    /// Payload estimate only; excludes map allocator overhead, capacities, source records and keys.
    pub fn posting_payload_bytes(&self) -> usize {
        self.sparse_flat.posting_bytes()
            + self
                .sparse
                .values()
                .flatten()
                .map(|h| 15 + h.variation.len() * 4)
                .sum::<usize>()
            + self
                .entries
                .values()
                .map(|p| match p {
                    Posting::Games(v) => v.len() * 8,
                    Posting::Bitmap(v) => v.serialized_size(),
                    Posting::Plies(v) => v.iter().map(|h| 12 + h.path.len() * 4).sum(),
                    Posting::Direct(v) => v.iter().map(|h| 15 + h.variation.len() * 4).sum(),
                    Posting::Single(h) => 15 + h.variation.len() * 4,
                    Posting::Packed(v) => v.bytes.len() + v.checkpoint_bytes(),
                })
                .sum::<usize>()
    }
    /// Payload estimate: each bucket has a move tag and eight u64 counters.
    pub fn aggregate_payload_bytes(&self) -> usize {
        self.cached
            .values()
            .flat_map(|v| v.iter())
            .map(|m| m.len() * 67)
            .sum()
    }
    fn check(&self, source: &impl Source, cancel: &Cancel) -> Result<()> {
        cancel.check()?;
        if source.id() != self.snapshot {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    pub fn hits(
        &self,
        source: &impl Source,
        q: &PositionQuery,
        cancel: &Cancel,
    ) -> Result<BTreeMap<GameId, Vec<Hit>>> {
        self.hits_allowed(source, q, cancel, None)
    }
    fn hits_allowed(
        &self,
        source: &impl Source,
        q: &PositionQuery,
        cancel: &Cancel,
        allowed: Option<&roaring::RoaringTreemap>,
    ) -> Result<BTreeMap<GameId, Vec<Hit>>> {
        self.check(source, cancel)?;
        if matches!(self.mode, Mode::Sparse | Mode::SparseSorted | Mode::Hybrid) {
            let mut out = BTreeMap::<GameId, Vec<Hit>>::new();
            match &q.position {
                Position::Exact(start) => {
                    if let Some(post) = self.lookup(source, &Key::of(&start.board()?), cancel)? {
                        post.groups(None, q, cancel, |id, hits| {
                            out.insert(id, hits);
                            Ok(true)
                        })?;
                    }
                }
                Position::Partial { masks, turn } => {
                    if turn.is_some_and(|t| t > 1)
                        || masks
                            .iter()
                            .any(|m| m.color > 1 || m.role > 5 || m.required & m.forbidden != 0)
                    {
                        return Err(Error::Invalid("invalid mask".into()));
                    }
                    if self.mode == Mode::Hybrid {
                        return self.pattern_hits(
                            source,
                            &Pattern {
                                masks: masks.clone(),
                                turn: *turn,
                                ..Pattern::default()
                            },
                            q.scope,
                            q.occurrences,
                            cancel,
                        );
                    }
                    // Sparse singletons have no materialized key: replay is the exact fallback.
                    for &id in &self.ids {
                        cancel.check()?;
                        walk(&source.game(id, cancel)?, q.scope, cancel, |k, h| {
                            if k.matches(masks, *turn) {
                                let hits = out.entry(id).or_default();
                                if q.occurrences == Occurrences::All || hits.is_empty() {
                                    hits.push(h);
                                }
                            }
                            Ok(())
                        })?;
                    }
                }
            }
            return Ok(out);
        }
        let mut keys = Vec::new();
        match &q.position {
            Position::Exact(start) => {
                let k = Key::of(&start.board()?);
                if let Some(pair) = self.entries.get_key_value(&k) {
                    keys.push(pair);
                }
            }
            Position::Partial { masks, turn } => {
                if turn.is_some_and(|t| t > 1)
                    || masks
                        .iter()
                        .any(|m| m.color > 1 || m.role > 5 || m.required & m.forbidden != 0)
                {
                    return Err(Error::Invalid("invalid mask".into()));
                }
                for (k, p) in &self.entries {
                    cancel.check()?;
                    if k.matches(masks, *turn) {
                        keys.push((k, p));
                    }
                }
            }
        }
        let mut out = BTreeMap::<GameId, Vec<Hit>>::new();
        let mut candidates = BTreeSet::new();
        let mut add = |h: Hit| {
            if q.scope == Scope::AllVariations || h.variation.is_empty() {
                out.entry(h.game).or_default().push(h);
            }
        };
        for (_, p) in &keys {
            cancel.check()?;
            match p {
                Posting::Bitmap(v) => {
                    // Bitmap intersection before candidate replay.
                    if let Some(allowed) = allowed {
                        let selected = v & allowed;
                        for id in selected {
                            cancel.check()?;
                            candidates.insert(GameId(id));
                        }
                    } else {
                        for id in v.iter() {
                            cancel.check()?;
                            candidates.insert(GameId(id));
                        }
                    }
                }
                Posting::Games(v) => {
                    for &id in v {
                        cancel.check()?;
                        candidates.insert(id);
                    }
                }
                Posting::Plies(v) => {
                    for r in v {
                        cancel.check()?;
                        if q.scope == Scope::Mainline && !r.path.is_empty() {
                            continue;
                        }
                        let next = next_at(&source.game(r.game, cancel)?, r)?;
                        add(Hit {
                            game: r.game,
                            variation: r.path.clone(),
                            ply: r.ply,
                            next,
                        });
                    }
                }
                Posting::Direct(v) => {
                    for h in v {
                        cancel.check()?;
                        add(h.clone());
                    }
                }
                Posting::Single(h) => add(h.clone()),
                Posting::Packed(v) => {
                    for h in unpack(&v.bytes, cancel)? {
                        add(h);
                    }
                }
            }
        }
        let matched: BTreeSet<&Key> = keys.iter().map(|(k, _)| *k).collect();
        for id in candidates {
            walk(&source.game(id, cancel)?, q.scope, cancel, |k, h| {
                if matched.contains(&k) {
                    add(h);
                }
                Ok(())
            })?;
        }
        for hits in out.values_mut() {
            cancel.check()?;
            // Oracle order: mainline before alternatives, alternatives in lexicographic path order.
            hits.sort_by(|a, b| a.variation.cmp(&b.variation).then(a.ply.cmp(&b.ply)));
            if q.occurrences == Occurrences::FirstPerGame {
                hits.truncate(1);
            }
        }
        Ok(out)
    }
    pub fn query(&self, source: &impl Source, q: &Query, cancel: &Cancel) -> Result<Vec<Row>> {
        self.check(source, cancel)?;
        if let Some(rows) = self.streaming_query(source, q, cancel)? {
            return Ok(rows);
        }
        let allowed =
            if self.mode == Mode::Roaring && q.filter != Filter::All && q.position.is_some() {
                let mut ids = roaring::RoaringTreemap::new();
                for &id in &self.ids {
                    cancel.check()?;
                    if filter(&source.header(id)?, &q.filter) {
                        ids.insert(id.0);
                    }
                }
                Some(ids)
            } else {
                None
            };
        let hits = match &q.position {
            Some(p) => self.hits_allowed(source, p, cancel, allowed.as_ref())?,
            None => self.ids.iter().map(|&id| (id, vec![])).collect(),
        };
        let mut rows = Vec::new();
        for (id, hits) in hits {
            cancel.check()?;
            let header = source.header(id)?;
            if filter(&header, &q.filter) {
                rows.push(Row { header, hits });
            }
        }
        sort_rows(&mut rows, q.sort);
        cancel.check()?;
        Ok(rows)
    }
    pub fn page(
        &self,
        source: &impl Source,
        q: &Query,
        p: &PageRequest,
        cancel: &Cancel,
    ) -> Result<Page> {
        if p.limit == 0 {
            return Err(Error::Invalid("zero limit".into()));
        }
        if let Some(page) = self.streaming_page(source, q, p, cancel)? {
            return Ok(page);
        }
        let rows = self.query(source, q, cancel)?;
        let binding = serde_json::to_vec(q).map_err(|e| Error::Invalid(e.to_string()))?;
        let start = if let Some(c) = &p.after {
            if c.snapshot != self.snapshot
                || c.opaque.len() != binding.len() + 8
                || c.opaque[8..] != binding
            {
                return Err(Error::StaleCursor);
            }
            let offset = u64::from_le_bytes(c.opaque[..8].try_into().unwrap());
            let offset = usize::try_from(offset).map_err(|_| Error::StaleCursor)?;
            if offset == 0 || offset >= rows.len() {
                return Err(Error::StaleCursor);
            }
            offset
        } else {
            0
        };
        let end = start.saturating_add(p.limit as usize).min(rows.len());
        let next = (end < rows.len()).then(|| {
            let mut opaque = (end as u64).to_le_bytes().to_vec();
            opaque.extend(binding);
            Cursor {
                snapshot: self.snapshot,
                opaque,
            }
        });
        Ok(Page {
            exact_total: p.exact_total.then_some(rows.len() as u64),
            rows: rows.into_iter().skip(start).take(end - start).collect(),
            next,
        })
    }
    pub fn aggregate(
        &self,
        source: &impl Source,
        q: &Query,
        cancel: &Cancel,
    ) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        self.check(source, cancel)?;
        if q.filter == Filter::All {
            if let Some(PositionQuery {
                position: Position::Exact(start),
                scope,
                occurrences,
            }) = &q.position
            {
                if let Some(stats) = self.cached.get(&Key::of(&start.board()?)) {
                    let i = usize::from(*scope == Scope::AllVariations) * 2
                        + usize::from(*occurrences == Occurrences::All);
                    cancel.check()?;
                    return Ok(stats[i].clone());
                }
            }
        }
        if let Some(stats) = self.streaming_aggregate(source, q, cancel)? {
            return Ok(stats);
        }
        let mut stats = Stats::new();
        for row in self.query(source, q, cancel)? {
            for hit in row.hits {
                cancel.check()?;
                accumulate(&mut stats, hit.next, &row.header);
            }
        }
        Ok(stats)
    }
}
fn accumulate(stats: &mut Stats, next: Option<MoveWord>, header: &Header) {
    accumulate_numeric(
        stats,
        next,
        header.result,
        [
            known_rating(header.white_elo),
            known_rating(header.black_elo),
        ],
    );
}
pub fn accumulate_numeric(
    stats: &mut Stats,
    next: Option<MoveWord>,
    result: Fact<Score>,
    ratings: [Option<u32>; 2],
) {
    let s = stats.entry(next).or_default();
    s.count += 1;
    match result {
        Fact::Value(Score::WhiteWin) => s.white_wins += 1,
        Fact::Value(Score::BlackWin) => s.black_wins += 1,
        Fact::Value(Score::Draw) => s.draws += 1,
        Fact::Value(Score::Unfinished) => s.unfinished += 1,
        _ => s.unknown += 1,
    }
    for rating in ratings.into_iter().flatten() {
        s.rating_sum += u64::from(rating);
        s.rating_count += 1;
    }
}
pub fn order_rows(rows: &mut [Row], sort: Sort) {
    sort_rows(rows, sort)
}
pub fn header_matches(h: &Header, f: &Filter) -> bool {
    filter(h, f)
}
fn sort_rows(rows: &mut [Row], sort: Sort) {
    rows.sort_by(|a, b| {
        let a = &a.header;
        let b = &b.header;
        (match sort {
            Sort::Id => std::cmp::Ordering::Equal,
            Sort::YearAscending => (a.date.year_opt().is_none(), a.date.year_opt())
                .cmp(&(b.date.year_opt().is_none(), b.date.year_opt())),
            Sort::YearDescending => desc(a.date.year_opt()).cmp(&desc(b.date.year_opt())),
            Sort::WhiteEloDescending => {
                desc(known_rating(a.white_elo)).cmp(&desc(known_rating(b.white_elo)))
            }
        })
        .then(a.id.cmp(&b.id))
    });
}
fn desc<T: Ord>(v: Option<T>) -> (bool, Option<std::cmp::Reverse<T>>) {
    (v.is_none(), v.map(std::cmp::Reverse))
}
fn filter(h: &Header, f: &Filter) -> bool {
    match f {
        Filter::All => true,
        Filter::Text { field, mode, value } => {
            let needle = value.to_lowercase();
            let test = |s: Option<&str>| {
                s.is_some_and(|s| {
                    let s = s.to_lowercase();
                    match mode {
                        TextMatch::Exact => s == needle,
                        TextMatch::Prefix => s.starts_with(&needle),
                        TextMatch::Contains => s.contains(&needle),
                    }
                })
            };
            match field {
                Field::White => test(h.white.name.as_deref()),
                Field::Black => test(h.black.name.as_deref()),
                Field::EitherPlayer => {
                    test(h.white.name.as_deref()) || test(h.black.name.as_deref())
                }
                Field::Event => test(h.event.name.as_deref()),
                Field::Site => test(h.site.name.as_deref()),
                Field::Eco => test(h.eco.as_deref()),
            }
        }
        Filter::Year { min, max } => h.date.year_opt().is_some_and(|y| y >= *min && y <= *max),
        Filter::EloBoth { min, max } => [h.white_elo, h.black_elo]
            .into_iter()
            .all(|v| known_rating(v).is_some_and(|n| n >= u32::from(*min) && n <= u32::from(*max))),
        Filter::Result(r) => h.result == *r,
        Filter::And(fs) => fs.iter().all(|f| filter(h, f)),
        Filter::Or(fs) => fs.iter().any(|f| filter(h, f)),
        Filter::Not(f) => !filter(h, f),
    }
}

/// Experimental candidate-index bridge: full semantic keys, using the shared GigaChess traversal.
pub fn visit_position_keys(
    g: &Game,
    scope: Scope,
    cancel: &Cancel,
    mut visit: impl FnMut([u8; 40]) -> Result<()>,
) -> Result<()> {
    walk(g, scope, cancel, |k, _| visit(k.0))
}
/// Verify candidate games with exact replay. Candidate generation must be complete.
/// This helper provides canonical scope, occurrence, filter and ordering semantics,
/// independent of physical candidate-index technology.
pub fn replay_exact_candidates(
    source: &impl Source,
    q: &Query,
    ids: impl IntoIterator<Item = GameId>,
    cancel: &Cancel,
) -> Result<Vec<Row>> {
    let Some(PositionQuery {
        position: Position::Exact(start),
        scope,
        occurrences,
    }) = &q.position
    else {
        return Err(Error::Unsupported("exact candidates only"));
    };
    let key = Key::of(&start.board()?);
    let mut rows = Vec::new();
    let mut unique = BTreeSet::new();
    for id in ids {
        cancel.check()?;
        unique.insert(id);
    }
    for id in unique {
        cancel.check()?;
        let header = source.header(id)?;
        if header.id != id {
            return Err(Error::Corrupt("candidate header identity".into()));
        }
        if !filter(&header, &q.filter) {
            continue;
        }
        let g = source.game(id, cancel)?;
        if g.header.id != id {
            return Err(Error::Corrupt("candidate game identity".into()));
        }
        let mut hits = Vec::new();
        walk_until(&g, *scope, cancel, |k, h| {
            if k == key {
                hits.push(h);
                return Ok(*occurrences == Occurrences::All);
            }
            Ok(true)
        })?;
        if !hits.is_empty() {
            rows.push(Row { header, hits });
        }
    }
    sort_rows(&mut rows, q.sort);
    cancel.check()?;
    Ok(rows)
}

#[cfg(test)]
mod shared_exact_identity_tests {
    use super::*;
    #[test]
    fn shared_exact_key_matches_existing_native_key() {
        let starts = [
            Start::Standard,
            Start::Fen {
                fen: "4k3/8/8/3pP3/8/8/8/4K3 w - d6 4 19".into(),
                chess960: false,
            },
            Start::Fen {
                fen: "4k3/8/8/3p4/8/8/8/4K3 w - d6 0 12".into(),
                chess960: false,
            },
            Start::Fen {
                fen: "4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1".into(),
                chess960: false,
            },
            Start::Fen {
                fen: "4k3/8/8/8/8/8/8/R1K4R w AH - 0 1".into(),
                chess960: true,
            },
        ];
        for start in starts {
            let b = start.board().unwrap();
            assert_eq!(
                chessdb::query::ExactPosition::from_board(&b).key(),
                Key::of(&b).bytes()
            );
        }
    }
}
