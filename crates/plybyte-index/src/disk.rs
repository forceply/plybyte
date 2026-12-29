//! Experimental disk posting codec. The caller owns a single atomic KV transaction.
//! No transaction manager, mmap, or storage-specific unsafe code here.
use super::*;
use std::path::Path;
mod discovery;
mod external;
mod hot_stream;
mod integrity;
pub mod mutable;
mod pattern;
mod rank;
mod sidecar;
mod singleton;
pub use discovery::{discover_hot_positions, DiscoveredPosition, DiscoveryOptions, HotPlan};
pub use integrity::SealReport;

const MANIFEST: &[u8] = b"\x00plybyte-p3-v1";
const BLOCK_GAMES: usize = 128;
const MAX_BLOCK: usize = 16 * 1024 * 1024;
const VERSION: &[u8; 8] = b"P3IDX004";
/// One pinned read transaction. Ranges are bytewise ascending, [from,to).
pub type RecordVisitor<'a> = dyn FnMut(&[u8], &[u8]) -> Result<bool> + 'a;
pub trait DiskRead {
    fn get(&self, key: &[u8], max_bytes: usize) -> Result<Option<Vec<u8>>>;
    fn scan(&self, from: &[u8], to: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()>;
    fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()>;
}
#[derive(Clone, Copy, Debug, Default)]
pub struct DiskBuildStats {
    pub positions: u64,
    pub singletons: u64,
    pub singleton_pages: u64,
    pub blocks: u64,
    pub kv_bytes: u64,
    pub sidecar_bytes: u64,
    pub reach_bytes: u64,
    pub streamed_hot_positions: u64,
    pub streamed_hot_hits: u64,
    pub peak_hot_buffer_hits: usize,
    pub scratch: SpillStats,
    /// Exact key counts by material phase and occurrence-frequency band.
    pub frequency_positions: [[u64; 6]; 3],
    pub frequency_occurrences: [[u64; 6]; 3],
    pub record_key_bytes: [u64; 7],
    pub record_value_bytes: [u64; 7],
}
impl DiskBuildStats {
    fn observe_frequency(&mut self, key: &Key, occurrences: u64) {
        // Conventional material phase weights: N/B=1, R=2, Q=4.
        // This is a reproducible material proxy, not an opening classifier.
        let weights = [0, 1, 1, 2, 4, 0];
        let mut material = 0;
        for byte in key.0[..32].iter() {
            for code in [byte & 15, byte >> 4] {
                if code > 0 {
                    material += weights[(code as usize - 1) % 6];
                }
            }
        }
        let phase = if material >= 18 {
            0
        } else if material >= 7 {
            1
        } else {
            2
        };
        let band = match occurrences {
            1 => 0,
            2..=4 => 1,
            5..=16 => 2,
            17..=127 => 3,
            128..=1023 => 4,
            _ => 5,
        };
        self.frequency_positions[phase][band] += 1;
        self.frequency_occurrences[phase][band] += occurrences;
    }
}
fn prefix(tag: u8, key: &[u8]) -> Vec<u8> {
    let mut v = vec![tag];
    v.extend(key);
    v
}
fn end(prefix: &[u8]) -> Vec<u8> {
    let mut p = prefix.to_vec();
    while let Some(x) = p.pop() {
        if x != 255 {
            p.push(x + 1);
            return p;
        }
    }
    unreachable!("all prefixes start with a non-255 tag")
}
fn block_key(p: &[u8], last: GameId) -> Vec<u8> {
    let mut v = p.to_vec();
    v.extend(last.0.to_be_bytes());
    v
}
fn u64_at(v: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(
        v.get(at..at + 8)
            .ok_or_else(|| Error::Corrupt("short disk record".into()))?
            .try_into()
            .unwrap(),
    ))
}
fn err(s: &str) -> Error {
    Error::Corrupt(s.into())
}
fn counts(hits: &[Hit]) -> [u64; 2] {
    let mut n = [0, 0];
    let mut all = None;
    let mut main = None;
    for h in hits {
        if all != Some(h.game) {
            all = Some(h.game);
            n[1] += 1;
        }
        if h.variation.is_empty() && main != Some(h.game) {
            main = Some(h.game);
            n[0] += 1;
        }
    }
    n
}
fn block(hits: &[Hit]) -> Result<Vec<u8>> {
    let b = pack(hits);
    if b.len() > MAX_BLOCK {
        return Err(Error::Invalid("disk posting block too large".into()));
    }
    Ok(b)
}
/// Bounded occurrence payload codec, shared with native exact and extended occurrence postings.
pub fn encode_occurrences(hits: &[Hit]) -> Result<Vec<u8>> {
    if hits.is_empty() || !hits.windows(2).all(|w| w[0] <= w[1]) {
        return Err(err("occurrence order"));
    }
    block(hits)
}
pub fn decode_occurrences(bytes: &[u8], c: &Cancel) -> Result<Vec<Hit>> {
    if bytes.is_empty() || bytes.len() > MAX_BLOCK {
        return Err(err("occurrence block"));
    }
    let hits = unpack(bytes, c)?;
    if !hits.windows(2).all(|w| w[0] <= w[1]) {
        return Err(err("occurrence order"));
    }
    Ok(hits)
}
/// Validate every hit and retain only one record's hits. In particular,
/// malformed or out-of-order unrelated rows still cause an error, including
/// rows after the requested record. Reuse only two bounded path buffers.
#[doc(hidden)]
pub fn decode_record_occurrences(bytes: &[u8], target: GameId, c: &Cancel) -> Result<Vec<Hit>> {
    if bytes.is_empty() || bytes.len() > MAX_BLOCK {
        return Err(err("occurrence block"));
    }
    let mut out = Vec::new();
    let mut at = 0;
    let mut id = 0;
    let mut prior = empty_hit();
    let mut hit = empty_hit();
    let mut have_prior = false;
    let mut ordered = true;
    while at < bytes.len() {
        c.check()?;
        unpack_hit(bytes, &mut at, &mut id, &mut hit)?;
        // Match full decoder's precedence: finish validating bytes before
        // reporting an order error.
        ordered &= !have_prior || prior <= hit;
        if hit.game == target {
            out.push(hit.clone());
        }
        std::mem::swap(&mut prior, &mut hit);
        have_prior = true;
    }
    if !ordered {
        return Err(err("occurrence order"));
    }
    Ok(out)
}
pub fn exact_position_key(p: &chessdb::query::ExactPosition) -> [u8; 40] {
    Key::from_shared_position(p).0
}
/// Research-only aliases retained for historical reproducers.
#[cfg(feature = "research")]
#[doc(hidden)]
pub fn research_encode_occurrences(hits: &[Hit]) -> Result<Vec<u8>> {
    encode_occurrences(hits)
}
#[cfg(feature = "research")]
#[doc(hidden)]
pub fn research_decode_occurrences(bytes: &[u8], c: &Cancel) -> Result<Vec<Hit>> {
    decode_occurrences(bytes, c)
}
#[cfg(feature = "research")]
#[doc(hidden)]
pub fn research_exact_key(p: &chessdb::query::ExactPosition) -> [u8; 40] {
    exact_position_key(p)
}
/// Experimental construction configuration. Fingerprints route candidates only;
/// all singleton matches still require full board verification.
#[derive(Clone, Copy, Debug)]
pub struct DiskBuildOptions {
    pub partitions: usize,
    pub fingerprint_bits: u8,
    pub singleton_page_entries: usize,
}
impl Default for DiskBuildOptions {
    fn default() -> Self {
        Self {
            partitions: 64,
            fingerprint_bits: 64,
            singleton_page_entries: 128,
        }
    }
}
/// Scratch-partition streaming build. Emit records to a fresh table in one atomic write transaction.
/// Commit ONLY on Ok; on cancellation/error abort the entire transaction. Manifest emitted last.
/// A failed build must not replace a prior published snapshot.
pub fn build_disk(
    id: Snapshot,
    games: impl IntoIterator<Item = Game>,
    scratch: &Path,
    limits: BuildLimits,
    bits: u8,
    cancel: &Cancel,
    put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    build_internal(
        id,
        games.into_iter().map(Ok),
        scratch,
        limits,
        (
            DiskBuildOptions {
                fingerprint_bits: bits,
                ..Default::default()
            },
            false,
            Vec::new(),
            None,
            false,
        ),
        cancel,
        put_record,
    )
}
/// Persist numeric projection, hot membership bitmaps and opening caches in the same transaction.
pub fn build_disk_hybrid(
    id: Snapshot,
    games: impl IntoIterator<Item = Game>,
    scratch: &Path,
    limits: BuildLimits,
    cancel: &Cancel,
    put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    build_disk_hybrid_with_options(
        id,
        games,
        scratch,
        limits,
        DiskBuildOptions::default(),
        cancel,
        put_record,
    )
}
pub fn build_disk_hybrid_with_options(
    id: Snapshot,
    games: impl IntoIterator<Item = Game>,
    scratch: &Path,
    limits: BuildLimits,
    options: DiskBuildOptions,
    cancel: &Cancel,
    put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    build_internal(
        id,
        games.into_iter().map(Ok),
        scratch,
        limits,
        (options, true, Vec::new(), None, false),
        cancel,
        put_record,
    )
}
/// Optional ordered-input construction: route selected full position keys directly
/// into bounded posting blocks, bypassing scratch. Other positions retain normal partitioning.
#[derive(Clone, Debug)]
pub struct HotBuildOptions {
    pub disk: DiskBuildOptions,
    pub starts: Vec<Start>,
}
/// Standard root and all legal single-move successors; no frequency assumptions for other keys.
pub fn standard_opening_hot_starts() -> Result<Vec<Start>> {
    let board = Start::Standard.board()?;
    let mut out = vec![Start::Standard];
    for m in board.legal_moves() {
        let mut b = board;
        play(&mut b, m.word())?;
        out.push(Start::Board96(
            b.to_board96()
                .map_err(|e| Error::Invalid(e.to_string()))?
                .to_vec(),
        ));
    }
    Ok(out)
}
pub fn build_disk_hybrid_ordered(
    id: Snapshot,
    games: impl IntoIterator<Item = Game>,
    scratch: &Path,
    limits: BuildLimits,
    options: HotBuildOptions,
    cancel: &Cancel,
    put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    let keys = options
        .starts
        .iter()
        .map(|s| s.board().map(|b| Key::of(&b)))
        .collect::<Result<Vec<_>>>()?;
    build_internal(
        id,
        games.into_iter().map(Ok),
        scratch,
        limits,
        (options.disk, true, keys, None, false),
        cancel,
        put_record,
    )
}
/// Apply a discovery plan to the same immutable generation; no format change.
/// Caller must supply the same ordered source, and abort the transaction on error.
pub fn build_disk_hybrid_discovered(
    id: Snapshot,
    games: impl IntoIterator<Item = Game>,
    scratch: &Path,
    limits: BuildLimits,
    options: (DiskBuildOptions, &HotPlan),
    cancel: &Cancel,
    put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    let (options, plan) = options;
    if plan.snapshot() != id {
        return Err(Error::Conflict);
    }
    build_internal(
        id,
        games.into_iter().map(Ok),
        scratch,
        limits,
        (
            options,
            true,
            plan.keys(),
            Some((plan.game_count(), plan.observations())),
            false,
        ),
        cancel,
        put_record,
    )
}
/// Bounded external sorting fallback for oversized partitions. Input may be unordered.
/// Scratch cap covers original partition files and temporary merge runs simultaneously.
pub fn build_disk_hybrid_external(
    id: Snapshot,
    games: impl IntoIterator<Item = Game>,
    scratch: &Path,
    limits: BuildLimits,
    options: DiskBuildOptions,
    cancel: &Cancel,
    put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    build_internal(
        id,
        games.into_iter().map(Ok),
        scratch,
        limits,
        (options, true, Vec::new(), None, true),
        cancel,
        put_record,
    )
}
/// Fallible, ordered streaming input with optional selected hot positions and
/// external merge fallback. Source errors propagate before manifest emission.
pub fn build_disk_hybrid_streamed(
    id: Snapshot,
    games: impl IntoIterator<Item = Result<Game>>,
    scratch: &Path,
    limits: BuildLimits,
    options: HotBuildOptions,
    cancel: &Cancel,
    put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    let keys = options
        .starts
        .iter()
        .map(|s| s.board().map(|b| Key::of(&b)))
        .collect::<Result<Vec<_>>>()?;
    build_internal(
        id,
        games,
        scratch,
        limits,
        (options.disk, true, keys, None, true),
        cancel,
        put_record,
    )
}
type BuildConfig = (DiskBuildOptions, bool, Vec<Key>, Option<(u64, u64)>, bool);
fn build_internal(
    id: Snapshot,
    games: impl IntoIterator<Item = Result<Game>>,
    scratch: &Path,
    limits: BuildLimits,
    config: BuildConfig,
    cancel: &Cancel,
    mut put_record: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    let (options, hybrid, hot_starts, expected, external_merge) = config;
    let bits = options.fingerprint_bits;
    if bits > 64 && bits != 128 {
        return Err(Error::Invalid("fingerprint width".into()));
    }
    if !(32..=1024).contains(&options.singleton_page_entries) {
        return Err(Error::Invalid("singleton page capacity".into()));
    }
    let mut spill = spill::Spill::with_config(scratch, limits, bits, options.partitions)?;
    if external_merge {
        spill.enable_merge();
    }
    let mut ids = BTreeSet::new();
    let mut meta = hybrid.then(metadata::Metadata::default);
    let mut projection = Vec::new();
    let mut seal = integrity::Seal::default();
    let mut reach_bytes = 0u64;
    let mut hot = hot_stream::HotStreams::new(hot_starts)?;
    let mut previous = None;
    let mut observations = 0u64;
    let mut bytes = 0u64;
    let mut stats = DiskBuildStats::default();
    let mut key_bytes = [0u64; 7];
    let mut value_bytes = [0u64; 7];
    {
        let mut write = |k: &[u8], v: &[u8]| -> Result<()> {
            cancel.check()?;
            put_record(k, v)?;
            key_bytes[k[0] as usize] += k.len() as u64;
            value_bytes[k[0] as usize] += v.len() as u64;
            seal.add(k, v)?;
            bytes = bytes
                .checked_add((k.len() + v.len()) as u64)
                .ok_or_else(|| Error::Invalid("disk payload overflow".into()))?;
            Ok(())
        };
        for g in games {
            cancel.check()?;
            let g = g?;
            if (!hot.is_empty() || expected.is_some()) && previous.is_some_and(|p| p >= g.header.id)
            {
                return Err(Error::Invalid(
                    "hot streaming requires strictly ascending game IDs".into(),
                ));
            }
            previous = Some(g.header.id);
            if !ids.insert(g.header.id) {
                return Err(Error::Invalid("duplicate game id".into()));
            }
            if let Some(m) = &mut meta {
                m.insert(&g.header);
                sidecar::append_projection(&mut projection, &g.header)?;
            }
            let mut reach = reach::Reach::default();
            walk(&g, Scope::AllVariations, cancel, |k, h| {
                if expected.is_some() {
                    observations = observations
                        .checked_add(1)
                        .ok_or_else(|| Error::Invalid("observation count overflow".into()))?;
                }
                if hybrid {
                    reach.observe(&k);
                }
                if hot.contains(&k) {
                    hot.push(
                        &k,
                        h,
                        metadata::Numeric {
                            result: g.header.result,
                            ratings: [
                                known_rating(g.header.white_elo),
                                known_rating(g.header.black_elo),
                            ],
                        },
                        cancel,
                        &mut write,
                        &mut stats,
                    )
                } else {
                    spill.push(k, h)
                }
            })?;
            if hybrid {
                let k = prefix(6, &g.header.id.0.to_be_bytes());
                let v = reach.encode();
                write(&k, &v)?;
                reach_bytes += (k.len() + v.len()) as u64;
            }
        }
        if expected.is_some_and(|(n, o)| n != ids.len() as u64 || o != observations) {
            return Err(Error::Conflict);
        }
        hot.finish(cancel, &mut write, &mut stats)?;
    }
    spill.finish()?;
    stats.scratch = spill.stats();
    stats.reach_bytes = reach_bytes;
    let mut write = |k: &[u8], v: &[u8]| -> Result<()> {
        cancel.check()?;
        put_record(k, v)?;
        key_bytes[k[0] as usize] += k.len() as u64;
        value_bytes[k[0] as usize] += v.len() as u64;
        seal.add(k, v)?;
        bytes = bytes
            .checked_add((k.len() + v.len()) as u64)
            .ok_or_else(|| Error::Invalid("disk payload overflow".into()))?;
        Ok(())
    };
    if hybrid {
        write(sidecar::META, &projection)?;
        stats.sidecar_bytes += (sidecar::META.len() + projection.len()) as u64;
        drop(projection);
    }
    for part in 0..spill.partitions() {
        if spill.oversized(part) {
            let mut output = external::Output::new(
                options.singleton_page_entries,
                bits,
                meta.as_ref()
                    .ok_or_else(|| err("external metadata missing"))?,
                cancel,
                &mut write,
                &mut stats,
            );
            spill.merge(part, cancel, |key, hit| output.push(key, hit))?;
            output.finish()?;
            continue;
        }
        let mut singletons = Vec::new();
        for (key, mut hits) in spill.read(part, cancel)? {
            cancel.check()?;
            hits.sort_by_key(|h| h.game);
            stats.positions += 1;
            stats.observe_frequency(&key, hits.len() as u64);
            if hits.len() == 1 {
                let (fp, suffix) = if bits == 128 {
                    key.fingerprint128()
                } else {
                    (key.fingerprint(bits), 0)
                };
                singletons.push((fp, suffix, hits.pop().unwrap()));
                stats.singletons += 1;
                continue;
            }
            if let Some(meta) = &meta {
                if hits.len() >= 128 {
                    let (bitmap, stats_bytes) = sidecar::hot(&hits, meta, cancel)?;
                    for (tag, data) in [(4, bitmap), (5, stats_bytes)] {
                        let k = prefix(tag, &key.0);
                        write(&k, &data)?;
                        stats.sidecar_bytes += (k.len() + data.len()) as u64;
                    }
                }
            }
            let n = counts(&hits);
            let mut header = Vec::new();
            for c in n {
                header.extend(c.to_le_bytes());
            }
            let k = prefix(1, &key.0);
            if n[1] <= BLOCK_GAMES as u64 {
                header.push(0);
                header.extend(block(&hits)?);
                write(&k, &header)?;
                stats.blocks += 1;
            } else {
                header.push(1);
                write(&k, &header)?;
                let p = prefix(2, &key.0);
                let mut start = 0;
                while start < hits.len() {
                    cancel.check()?;
                    let mut end = start;
                    let mut games = 0;
                    let mut prev = None;
                    while end < hits.len() {
                        let id = hits[end].game;
                        if prev != Some(id) {
                            if games == BLOCK_GAMES {
                                break;
                            }
                            games += 1;
                            prev = Some(id);
                        }
                        end += 1;
                    }
                    write(
                        &block_key(&p, hits[end - 1].game),
                        &block(&hits[start..end])?,
                    )?;
                    stats.blocks += 1;
                    start = end;
                }
            }
        }
        stats.singleton_pages += singleton::write_pages(
            singletons,
            bits,
            options.singleton_page_entries,
            cancel,
            &mut write,
        )?;
    }
    stats.scratch = spill.stats();
    let mut manifest = VERSION.to_vec();
    manifest.extend(id.source);
    manifest.extend(id.generation.to_le_bytes());
    manifest.push(bits);
    manifest.extend(stats.positions.to_le_bytes());
    manifest.extend(stats.singletons.to_le_bytes());
    manifest.push(u8::from(hybrid));
    // The manifest binds the expected record count and digest; itself separately checksummed.
    seal.append_manifest(&mut manifest);
    put_record(MANIFEST, &manifest)?;
    key_bytes[0] += MANIFEST.len() as u64;
    value_bytes[0] += manifest.len() as u64;
    stats.record_key_bytes = key_bytes;
    stats.record_value_bytes = value_bytes;
    stats.kv_bytes = bytes + (MANIFEST.len() + manifest.len()) as u64;
    debug_assert_eq!(
        stats.frequency_positions.iter().flatten().sum::<u64>(),
        stats.positions
    );
    debug_assert_eq!(
        stats.record_key_bytes.iter().sum::<u64>() + stats.record_value_bytes.iter().sum::<u64>(),
        stats.kv_bytes
    );
    cancel.check()?;
    Ok(stats)
}
pub struct DiskIndex<'a, R> {
    read: &'a R,
    id: Snapshot,
    bits: u8,
    positions: u64,
    metadata: Option<metadata::Metadata>,
    seal: integrity::Seal,
}
enum Entry {
    Missing,
    Single(Hit),
    Inline([u64; 2], Vec<u8>),
    Blocks([u64; 2]),
}
impl<R: DiskRead> DiskIndex<'_, R> {
    pub fn positions(&self) -> u64 {
        self.positions
    }
}
impl<'a, R: DiskRead> DiskIndex<'a, R> {
    pub fn open(read: &'a R, expected: Snapshot, cancel: &Cancel) -> Result<Self> {
        cancel.check()?;
        let v = read
            .get(MANIFEST, 122)?
            .ok_or_else(|| err("missing committed manifest"))?;
        if v.len() != 122 || &v[..8] != VERSION || (v[32] > 64 && v[32] != 128) || v[49] > 1 {
            return Err(err("disk manifest version/length"));
        }
        let seal = integrity::Seal::from_manifest(&v)?;
        let id = Snapshot {
            source: v[8..24].try_into().unwrap(),
            generation: u64_at(&v, 24)?,
        };
        if id != expected {
            return Err(Error::Conflict);
        }
        let positions = u64_at(&v, 33)?;
        if u64_at(&v, 41)? > positions {
            return Err(err("invalid singleton count"));
        }
        let metadata = if v[49] == 1 {
            Some(sidecar::read_projection(
                &read
                    .get(sidecar::META, 128 * 1024 * 1024)?
                    .ok_or_else(|| err("missing numeric projection"))?,
                cancel,
            )?)
        } else {
            None
        };
        Ok(Self {
            read,
            id,
            bits: v[32],
            positions,
            metadata,
            seal,
        })
    }
    /// Verify full committed contents before returning a reader. Keep the same
    /// pinned read transaction alive for every subsequent query.
    pub fn open_verified(read: &'a R, expected: Snapshot, cancel: &Cancel) -> Result<Self> {
        let idx = Self::open(read, expected, cancel)?;
        idx.verify_seal(cancel)?;
        Ok(idx)
    }
    fn key(
        &self,
        source: &impl Source,
        q: &Query,
        cancel: &Cancel,
    ) -> Result<(Key, PositionQuery)> {
        cancel.check()?;
        if source.id() != self.id {
            return Err(Error::Conflict);
        }
        let Some(pos) = &q.position else {
            return Err(Error::Unsupported("disk index needs exact position"));
        };
        let Position::Exact(start) = &pos.position else {
            return Err(Error::Unsupported("disk partial position"));
        };
        Ok((Key::of(&start.board()?), pos.clone()))
    }
    fn entry(&self, source: &impl Source, key: &Key, cancel: &Cancel) -> Result<Entry> {
        if let Some(v) = self.read.get(&prefix(1, &key.0), MAX_BLOCK + 17)? {
            if v.len() < 17 || v.len() > MAX_BLOCK + 17 {
                return Err(err("bad posting header"));
            }
            let n = [u64_at(&v, 0)?, u64_at(&v, 8)?];
            if n[0] > n[1] || n[1] == 0 {
                return Err(err("bad posting counts"));
            }
            return match v[16] {
                0 if n[1] <= BLOCK_GAMES as u64 && v.len() > 17 => {
                    Ok(Entry::Inline(n, v[17..].to_vec()))
                }
                1 if n[1] > BLOCK_GAMES as u64 && v.len() == 17 => Ok(Entry::Blocks(n)),
                _ => Err(err("bad posting kind")),
            };
        }
        Ok(
            singleton::lookup(self.read, source, key, self.bits, cancel)?
                .map_or(Entry::Missing, Entry::Single),
        )
    }
    fn visit(
        &self,
        key: &Key,
        e: &Entry,
        pos: &PositionQuery,
        from: Option<GameId>,
        cancel: &Cancel,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<bool>,
    ) -> Result<()> {
        let mut last = None;
        let mut seen = [0u64; 2];
        let mut stopped = false;
        let mut groups = |hits: Vec<Hit>| -> Result<bool> {
            if hits.is_empty() {
                return Err(err("empty posting block"));
            }
            let n = counts(&hits);
            if n[1] > BLOCK_GAMES as u64 {
                return Err(err("oversized posting block"));
            }
            seen[0] += n[0];
            seen[1] += n[1];
            if last.is_some_and(|id| id >= hits[0].game) {
                return Err(err("overlapping posting blocks"));
            }
            last = hits.last().map(|h| h.game);
            let mut i = 0;
            while i < hits.len() {
                cancel.check()?;
                let id = hits[i].game;
                let mut j = i + 1;
                while j < hits.len() && hits[j].game == id {
                    j += 1;
                }
                if from.is_none_or(|f| id >= f) {
                    let mut filtered: Vec<_> = hits[i..j]
                        .iter()
                        .filter(|h| pos.scope == Scope::AllVariations || h.variation.is_empty())
                        .cloned()
                        .collect();
                    if pos.occurrences == Occurrences::FirstPerGame {
                        filtered.truncate(1);
                    }
                    if !filtered.is_empty() && !visit(id, filtered)? {
                        stopped = true;
                        return Ok(false);
                    }
                }
                i = j;
            }
            Ok(true)
        };
        let expected = match e {
            Entry::Missing => [0, 0],
            Entry::Single(h) => {
                groups(vec![h.clone()])?;
                counts(std::slice::from_ref(h))
            }
            Entry::Inline(n, b) => {
                groups(unpack(b, cancel)?)?;
                *n
            }
            Entry::Blocks(n) => {
                let p = prefix(2, &key.0);
                let lower = from.map_or_else(|| p.clone(), |id| block_key(&p, id));
                self.read.scan(&lower, &end(&p), &mut |k, v| {
                    cancel.check()?;
                    if k.len() != 49 || !k.starts_with(&p) || v.len() > MAX_BLOCK {
                        return Err(err("bad block record"));
                    }
                    let hits = unpack(v, cancel)?;
                    let last_key = GameId(u64::from_be_bytes(k[41..49].try_into().unwrap()));
                    if hits.last().map(|h| h.game) != Some(last_key) {
                        return Err(err("block boundary mismatch"));
                    }
                    groups(hits)
                })?;
                *n
            }
        };
        if !stopped && from.is_none() && seen != expected {
            return Err(err("posting count mismatch"));
        }
        cancel.check()
    }
    fn selected(&self, f: &Filter, cancel: &Cancel) -> Result<Option<roaring::RoaringTreemap>> {
        if f == &Filter::All {
            return Ok(None);
        }
        match &self.metadata {
            Some(m) => m.select(f, cancel),
            None => Ok(None),
        }
    }
    /// Stream every matching exact-position occurrence group in stable GameId order.
    /// Unlike query(), this does not materialize headers or all matching rows. Numeric
    /// predicates use the sealed projection; other predicates fetch the source header.
    /// Callback errors or cancellation terminate the traversal.
    pub fn visit_exact_hits(
        &self,
        source: &impl Source,
        q: &Query,
        cancel: &Cancel,
        mut visitor: impl FnMut(GameId, &[Hit]) -> Result<()>,
    ) -> Result<u64> {
        if q.sort != Sort::Id {
            return Err(Error::Unsupported("streaming hits require ID order"));
        }
        let (key, pos) = self.key(source, q, cancel)?;
        let e = self.entry(source, &key, cancel)?;
        let selected = self.selected(&q.filter, cancel)?;
        let mut count = 0u64;
        self.visit(&key, &e, &pos, None, cancel, |id, hits| {
            if let Some(s) = &selected {
                if !s.contains(id.0) {
                    return Ok(true);
                }
            } else if q.filter != Filter::All {
                let header = source.header(id)?;
                if header.id != id {
                    return Err(err("source header ID mismatch"));
                }
                if !filter(&header, &q.filter) {
                    return Ok(true);
                }
            }
            visitor(id, &hits)?;
            count = count
                .checked_add(1)
                .ok_or_else(|| err("streamed count overflow"))?;
            Ok(true)
        })?;
        Ok(count)
    }
    pub fn query(&self, source: &impl Source, q: &Query, cancel: &Cancel) -> Result<Vec<Row>> {
        if let Some(p) = pattern::from_query(q) {
            return self.partial_query(source, q, &p, cancel);
        }
        let (key, pos) = self.key(source, q, cancel)?;
        let e = self.entry(source, &key, cancel)?;
        let selected = self.selected(&q.filter, cancel)?;
        let mut rows = vec![];
        self.visit(&key, &e, &pos, None, cancel, |id, hits| {
            if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                return Ok(true);
            }

            let header = source.header(id)?;
            if selected.is_some() || filter(&header, &q.filter) {
                rows.push(Row { header, hits });
            }
            Ok(true)
        })?;
        sort_rows(&mut rows, q.sort);
        cancel.check()?;
        Ok(rows)
    }
    /// Numeric filters can aggregate directly from the encoded posting stream.
    /// A conservative numeric superset is also useful for mixed filters; all
    /// remaining text predicates still undergo exact header verification.
    pub fn aggregate(&self, source: &impl Source, q: &Query, cancel: &Cancel) -> Result<Stats> {
        if q.filter == Filter::All || pattern::from_query(q).is_some() || self.metadata.is_none() {
            return self.aggregate_baseline(source, q, cancel);
        }
        let meta = self.metadata.as_ref().unwrap();
        let complete = meta.select(&q.filter, cancel)?;
        let exact = complete.is_some();
        let Some(selected) = (if exact {
            complete
        } else {
            meta.candidate(&q.filter, cancel)?
        }) else {
            return self.aggregate_baseline(source, q, cancel);
        };
        let (key, pos) = self.key(source, q, cancel)?;
        let e = self.entry(source, &key, cancel)?;
        let mut stats = Stats::new();
        if selected.is_empty() {
            return Ok(stats);
        }
        if !exact {
            // Never treat a candidate superset as a completed predicate.
            self.visit(&key, &e, &pos, None, cancel, |id, hits| {
                if selected.contains(id.0) {
                    let h = source.header(id)?;
                    if h.id != id {
                        return Err(err("source header ID mismatch"));
                    }
                    if filter(&h, &q.filter) {
                        for hit in hits {
                            accumulate(&mut stats, hit.next, &h);
                        }
                    }
                }
                Ok(true)
            })?;
            return Ok(stats);
        }
        let mut decode = |bytes: &[u8]| -> Result<u64> {
            let mut at = 0;
            let mut id = 0u64;
            let mut accepted = None;
            let mut last_emitted = None;
            let mut matches = false;
            while at < bytes.len() {
                cancel.check()?;
                id = id
                    .checked_add(get(bytes, &mut at)?)
                    .ok_or_else(|| err("id overflow"))?;
                let _ply = u32::try_from(get(bytes, &mut at)?).map_err(|_| err("ply overflow"))?;
                let len = get(bytes, &mut at)?;
                if len > 256 || len % 2 != 0 {
                    return Err(err("path length"));
                }
                for _ in 0..len {
                    u32::try_from(get(bytes, &mut at)?).map_err(|_| err("path overflow"))?;
                }
                let move_word = get(bytes, &mut at)?;
                let next = if move_word == 0 {
                    None
                } else {
                    Some(u16::try_from(move_word - 1).map_err(|_| err("move overflow"))?)
                };
                if accepted != Some(id) {
                    accepted = Some(id);
                    matches = selected.contains(id);
                }
                if !matches || (pos.scope == Scope::Mainline && len != 0) {
                    continue;
                }
                if pos.occurrences == Occurrences::FirstPerGame && last_emitted == Some(id) {
                    continue;
                }
                let m = meta.get(GameId(id))?;
                accumulate_numeric(&mut stats, next, m.result, m.ratings);
                last_emitted = Some(id);
            }
            if accepted.is_none() {
                return Err(err("empty posting block"));
            }
            Ok(id)
        };
        match &e {
            Entry::Missing => {}
            Entry::Single(h) => {
                if selected.contains(h.game.0)
                    && (pos.scope == Scope::AllVariations || h.variation.is_empty())
                {
                    let m = meta.get(h.game)?;
                    accumulate_numeric(&mut stats, h.next, m.result, m.ratings);
                }
            }
            Entry::Inline(_, b) => {
                decode(b)?;
            }
            Entry::Blocks(n) => {
                // Sparse filters skip entire posting blocks by their upper ID.
                // Dense filters stream once without building per-game Hit vectors.
                let sparse = selected.len() < n[1] / 8;
                let mut candidates = selected.iter().peekable();
                let p = prefix(2, &key.0);
                let mut previous = None;
                self.read.scan(&p, &end(&p), &mut |k, v| {
                    cancel.check()?;
                    if k.len() != 49 || !k.starts_with(&p) || v.len() > MAX_BLOCK {
                        return Err(err("bad block record"));
                    }
                    let upper = u64::from_be_bytes(k[41..].try_into().unwrap());
                    if previous.is_some_and(|x| x >= upper) {
                        return Err(err("block ordering"));
                    }
                    if sparse {
                        while candidates
                            .peek()
                            .is_some_and(|x| previous.is_some_and(|p| *x <= p))
                        {
                            candidates.next();
                        }
                        if candidates.peek().is_none() {
                            return Ok(false);
                        }
                        if candidates.peek().is_some_and(|x| *x > upper) {
                            previous = Some(upper);
                            return Ok(true);
                        }
                    }
                    if decode(v)? != upper {
                        return Err(err("block boundary mismatch"));
                    }
                    previous = Some(upper);
                    Ok(true)
                })?;
            }
        }
        cancel.check()?;
        Ok(stats)
    }
    /// Original filtered aggregate path retained for paired research control.
    pub fn aggregate_baseline(
        &self,
        source: &impl Source,
        q: &Query,
        cancel: &Cancel,
    ) -> Result<Stats> {
        if let Some(p) = pattern::from_query(q) {
            return self.partial_aggregate(source, q, &p, cancel);
        }
        let (key, pos) = self.key(source, q, cancel)?;
        let e = self.entry(source, &key, cancel)?;
        if self.metadata.is_some() && q.filter == Filter::All {
            if let Some(bytes) = self.read.get(&prefix(5, &key.0), MAX_BLOCK)? {
                let i = usize::from(pos.scope == Scope::AllVariations) * 2
                    + usize::from(pos.occurrences == Occurrences::All);
                return sidecar::read_stats(&bytes, i, cancel);
            }
        }
        let selected = self.selected(&q.filter, cancel)?;
        let mut stats = Stats::new();
        self.visit(&key, &e, &pos, None, cancel, |id, hits| {
            if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                return Ok(true);
            }
            if let Some(meta) = &self.metadata {
                if q.filter == Filter::All || selected.is_some() {
                    let m = meta.get(id)?;
                    for hit in hits {
                        cancel.check()?;
                        accumulate_numeric(&mut stats, hit.next, m.result, m.ratings);
                    }
                    return Ok(true);
                }
            }

            let h = source.header(id)?;
            if filter(&h, &q.filter) {
                for hit in hits {
                    cancel.check()?;
                    accumulate(&mut stats, hit.next, &h);
                }
            }
            Ok(true)
        })?;
        Ok(stats)
    }
    /// Bounded ID-order page with game-boundary blocks and cursor seek.
    pub fn page(
        &self,
        source: &impl Source,
        q: &Query,
        p: &PageRequest,
        cancel: &Cancel,
    ) -> Result<Page> {
        if let Some(pattern) = pattern::from_query(q) {
            return self.partial_page(source, q, &pattern, p, cancel);
        }
        let (key, pos) = self.key(source, q, cancel)?;
        if p.limit == 0 {
            return Err(Error::Invalid("zero limit".into()));
        }
        if q.sort != Sort::Id {
            let e = self.entry(source, &key, cancel)?;
            return self.ranked_page(source, q, p, cancel, |visit| {
                self.visit(&key, &e, &pos, None, cancel, visit)
            });
        }
        let bind = serde_json::to_vec(q).map_err(|e| Error::Invalid(e.to_string()))?;
        let after = if let Some(c) = &p.after {
            if c.snapshot != self.id
                || c.opaque.len() != bind.len() + 9
                || c.opaque[0] != 3
                || c.opaque[9..] != bind
            {
                return Err(Error::StaleCursor);
            }
            Some(GameId(u64_at(&c.opaque, 1)?))
        } else {
            None
        };
        let e = self.entry(source, &key, cancel)?;
        let selected = self.selected(&q.filter, cancel)?;
        let hint = if q.filter == Filter::All {
            Some(match &e {
                Entry::Missing => 0,
                Entry::Single(h) => {
                    u64::from(pos.scope == Scope::AllVariations || h.variation.is_empty())
                }
                Entry::Inline(n, _) | Entry::Blocks(n) => {
                    n[usize::from(pos.scope == Scope::AllVariations)]
                }
            })
        } else if p.exact_total {
            if let Some(selected) = &selected {
                if let Some(bytes) = self.read.get(&prefix(4, &key.0), MAX_BLOCK)? {
                    Some(sidecar::read_bitmap(&bytes, pos.scope)?.intersection_len(selected))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let scan_count = p.exact_total && hint.is_none();
        let mut total = 0;
        let mut valid = after.is_none();
        let mut more = false;
        let mut rows = vec![];
        self.visit(
            &key,
            &e,
            &pos,
            if scan_count { None } else { after },
            cancel,
            |id, hits| {
                let need = after.is_none_or(|a| id > a) && rows.len() < p.limit as usize;
                if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                    return Ok(true);
                }
                let fallback = selected.is_none() && q.filter != Filter::All;
                let header = if need || fallback {
                    Some(source.header(id)?)
                } else {
                    None
                };
                if fallback && !filter(header.as_ref().unwrap(), &q.filter) {
                    return Ok(true);
                }
                total += 1;
                if after == Some(id) {
                    valid = true;
                    return Ok(true);
                }
                if after.is_some_and(|a| id < a) {
                    return Ok(true);
                }
                if need {
                    rows.push(Row {
                        header: header.unwrap(),
                        hits,
                    });
                } else {
                    more = true;
                    if !scan_count {
                        return Ok(false);
                    }
                }
                Ok(true)
            },
        )?;
        if !valid || (after.is_some() && rows.is_empty()) {
            return Err(Error::StaleCursor);
        }
        let next = if more {
            let mut opaque = vec![3];
            opaque.extend(rows.last().unwrap().header.id.0.to_le_bytes());
            opaque.extend(bind);
            Some(Cursor {
                snapshot: self.id,
                opaque,
            })
        } else {
            None
        };
        Ok(Page {
            rows,
            next,
            exact_total: p.exact_total.then_some(hint.unwrap_or(total)),
        })
    }
}

#[cfg(test)]
mod selective_occurrence_tests {
    use super::*;
    #[test]
    fn record_decode_preserves_complete_validation() {
        let mut hits = vec![];
        for game in 1..=256 {
            for variation in [vec![], vec![1, 0], vec![1, 2, 3, 4]] {
                for ply in 1..4 {
                    hits.push(Hit {
                        game: GameId(game),
                        variation: variation.clone(),
                        ply,
                        next: Some((game + u64::from(ply)) as u16),
                    });
                }
            }
        }
        hits.sort_unstable();
        let c = Cancel::default();
        let bytes = encode_occurrences(&hits).unwrap();
        let compare = |raw: &[u8], target: GameId| {
            let all = decode_occurrences(raw, &c).map(|hits| {
                hits.into_iter()
                    .filter(|h| h.game == target)
                    .collect::<Vec<_>>()
            });
            let one = decode_record_occurrences(raw, target, &c);
            assert_eq!(format!("{all:?}"), format!("{one:?}"));
        };
        for game in 0..=257 {
            compare(&bytes, GameId(game));
        }
        // Later corrupted payload, malformed varints/path/next, order,
        // missing rows, and empty block all retain complete validation.
        for end in (0..bytes.len()).step_by(67) {
            compare(&bytes[..end], GameId(1));
        }
        for pos in (0..bytes.len()).step_by(37) {
            let mut corrupt = bytes.clone();
            corrupt[pos] = 255;
            compare(&corrupt, GameId(1));
        }
        let c = Cancel::default();
        c.cancel();
        assert!(decode_record_occurrences(&bytes, GameId(1), &c).is_err());
    }
}
