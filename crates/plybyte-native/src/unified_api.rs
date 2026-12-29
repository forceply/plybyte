//! Single-native-environment qualification API, using incremental P3 posting deltas.
//! Internal native `.pbyte` storage engine implementation (`PBYTE030`, LMDB 1.0.3).
//! No mapped bytes, cursor or transaction can leave the scoped reader.
#[cfg(test)]
use crate::stored_metadata::LegacyAttributes;
use crate::stored_metadata::{hash_record, StoredAttributes};
use crate::{
    encode_storage,
    runtime_guard::{AdmissionError, Gate, Limits},
    QueryCancel,
};
use heed::{
    types::Bytes, CompactionOption, Database as Kv, Env, EnvFlags, EnvOpenOptions, RoTxn, RwTxn,
};
use plybyte_core::records::{Eligibility, PlayableRecord, RecordAttributes, RecordKind};
use plybyte_core::*;
use plybyte_index::advanced::records::RecordFacts;
use plybyte_index::{
    advanced::{
        records::CompiledMetadata, CompiledFragment, EarlySummary, FragmentSummary, MainlinePrefix,
        PrefixFirst, Work,
    },
    disk::{mutable, DiskRead, RecordVisitor},
    disk_readers::Lmdb,
    MainlineExact, Pattern, Source,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::{Duration, Instant},
};
#[path = "native_query.rs"]
mod native_query;
#[path = "occurrence_index.rs"]
mod occurrence_index;
#[path = "opening_cache.rs"]
mod opening_cache;
#[path = "research_hybrid.rs"]
mod research_hybrid;
#[path = "research_metadata.rs"]
mod research_metadata;
#[path = "research_summary.rs"]
mod research_summary;
use native_query::NativeDomain;

/// Internal namespace selector isolating production `pb-*` accelerators from
/// feature-gated `research-*` qualification seals. Research seals are never
/// admitted as production coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AccelLane {
    Prod,
    #[allow(dead_code)]
    Research,
}
impl AccelLane {
    pub(super) const fn hybrid_seal(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-balanced-v1-state",
            Self::Research => b"research-hybrid-v7-state",
        }
    }
    pub(super) const fn hybrid_cold(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-balanced-v1/c/",
            Self::Research => b"research-hybrid-v7/c/",
        }
    }
    pub(super) const fn hybrid_hot(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-balanced-v1/h/",
            Self::Research => b"research-hybrid-v7/h/",
        }
    }
    pub(super) const fn hybrid_rows(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-balanced-v1/r/",
            Self::Research => b"research-hybrid-v7/r/",
        }
    }
    pub(super) const fn route_prefix(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-balanced-v1/f/",
            Self::Research => b"research-hybrid-v7/f/",
        }
    }
    pub(super) const fn route_delta(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-balanced-v1/d/",
            Self::Research => b"research-hybrid-v7/d/",
        }
    }
    pub(super) const fn meta_seal(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-meta-v1-state",
            Self::Research => b"research-metadata-v1-state",
        }
    }
    pub(super) const fn meta_prefix(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-meta-v1/",
            Self::Research => b"research-metadata-v1/",
        }
    }
    pub(super) const fn summary_seal(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-matbounds-v1-state",
            Self::Research => b"research-summary-v1-state",
        }
    }
    pub(super) const fn summary_prefix(self) -> &'static [u8] {
        match self {
            Self::Prod => b"pbyte-matbounds-v1/",
            Self::Research => b"research-summary-v1/",
        }
    }
}

fn clear_meta_prefix(tables: Tables, t: &mut RwTxn, prefix: &[u8], c: &Cancel) -> Result<()> {
    loop {
        c.check()?;
        let mut batch = Vec::with_capacity(512);
        for row in tables.meta.prefix_iter(t, prefix).map_err(io)?.take(512) {
            let (k, _) = row.map_err(io)?;
            batch.push(k.to_vec());
        }
        if batch.is_empty() {
            break;
        }
        for k in batch {
            tables.meta.delete(t, &k).map_err(io)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct QueryPageAccess {
    use_summary: bool,
    optimize: bool,
    ordered: bool,
    hybrid: bool,
    compact_next: bool,
    lane: Option<AccelLane>,
    #[cfg(feature = "research")]
    full_gate: bool,
    adaptive_order: bool,
}
fn projected_record_kind(bytes: &[u8]) -> Result<RecordKind> {
    use bincode::Options;
    if bytes.len() < 4 || bytes.len() > MAX_PAYLOAD {
        return Err(bad("record facts projection size"));
    }
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(4)
        .reject_trailing_bytes()
        .deserialize(&bytes[..4])
        .map_err(bad)
}
/// Compile text needles once, preserving the canonical Unicode lowercase
/// and boolean semantics. Only referenced dictionary fields are fetched.
#[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
enum OpeningFilter {
    All,
    Text(Field, TextMatch, String),
    Year(u16, u16),
    Elo(u16, u16),
    Result(Fact<Score>),
    And(Vec<Self>),
    Or(Vec<Self>),
    Not(Box<Self>),
}
#[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
impl OpeningFilter {
    fn compile(f: &Filter) -> Self {
        match f {
            Filter::All => Self::All,
            Filter::Text { field, mode, value } => Self::Text(*field, *mode, value.to_lowercase()),
            Filter::Year { min, max } => Self::Year(*min, *max),
            Filter::EloBoth { min, max } => Self::Elo(*min, *max),
            Filter::Result(r) => Self::Result(*r),
            Filter::And(fs) => Self::And(fs.iter().map(Self::compile).collect()),
            Filter::Or(fs) => Self::Or(fs.iter().map(Self::compile).collect()),
            Filter::Not(f) => Self::Not(Box::new(Self::compile(f))),
        }
    }
    fn matches<'a>(
        &self,
        p: &compact_record::OpeningProjection<'_>,
        name: &mut impl FnMut(u32) -> Result<&'a str>,
    ) -> Result<bool> {
        Ok(match self {
            Self::All => true,
            Self::Text(field, mode, needle) => {
                let test = |s: &str| {
                    let s = s.to_lowercase();
                    match mode {
                        TextMatch::Exact => s == *needle,
                        TextMatch::Prefix => s.starts_with(needle),
                        TextMatch::Contains => s.contains(needle),
                    }
                };
                let mut entity = |i: usize| -> Result<bool> {
                    let n = p.names[i];
                    if n == 0 {
                        Ok(false)
                    } else {
                        Ok(test(name(n)?))
                    }
                };
                match field {
                    Field::White => entity(0)?,
                    Field::Black => entity(1)?,
                    Field::EitherPlayer => entity(0)? || entity(1)?,
                    Field::Event => entity(2)?,
                    Field::Site => entity(3)?,
                    Field::Eco => p.eco.is_some_and(test),
                }
            }
            Self::Year(lo, hi) => p.date.year_opt().is_some_and(|y| y >= *lo && y <= *hi),
            Self::Elo(lo, hi) => p.ratings.into_iter().all(|r| {
                crate::legacy_header::known_rating(r)
                    .is_some_and(|v| v >= u32::from(*lo) && v <= u32::from(*hi))
            }),
            Self::Result(r) => p.result == *r,
            Self::And(fs) => {
                for f in fs {
                    if !f.matches(p, name)? {
                        return Ok(false);
                    }
                }
                true
            }
            Self::Or(fs) => {
                for f in fs {
                    if f.matches(p, name)? {
                        return Ok(true);
                    }
                }
                false
            }
            Self::Not(f) => !f.matches(p, name)?,
        })
    }
}
type Table = Kv<Bytes, Bytes>;
const MAP_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const MAX_BATCH: usize = 2048;
const RECEIPT_PREFIX: &[u8] = b"mutation-receipt-v1:";

pub use chessdb::write::{CommitReceipt, Mutation, MutationKey};

fn receipt_key(key: MutationKey) -> Vec<u8> {
    let mut bytes = RECEIPT_PREFIX.to_vec();
    bytes.extend(key.0);
    bytes
}

fn request_digest(expected: Snapshot, changes: &[Mutation], cancel: &Cancel) -> Result<[u8; 32]> {
    // Stream the canonical request into the hash rather than serializing a
    // whole potentially large batch into a temporary allocation.
    struct HashWriter(Sha256);
    impl std::io::Write for HashWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = HashWriter(Sha256::new());
    writer.0.update(b"plybyte-mutation-request-v1");
    writer.0.update(expected.source);
    writer.0.update(expected.generation.to_le_bytes());
    writer.0.update((changes.len() as u64).to_le_bytes());
    for change in changes {
        cancel.check()?;
        match change {
            Mutation::Insert(g) => {
                if crate::legacy_header::LegacyResult::of(g.header.result).fact() != g.header.result
                {
                    return Err(Error::Unsupported("score requires typed record facts"));
                }
                writer.0.update([0]);
                bincode::serialize_into(&mut writer, &crate::legacy_header::wire_game(g))
                    .map_err(io)?;
            }
            Mutation::Replace(g) => {
                if crate::legacy_header::LegacyResult::of(g.header.result).fact() != g.header.result
                {
                    return Err(Error::Unsupported("score requires typed record facts"));
                }
                writer.0.update([1]);
                bincode::serialize_into(&mut writer, &crate::legacy_header::wire_game(g))
                    .map_err(io)?;
            }
            Mutation::InsertRecord(r) => hash_record(&mut writer, 2, r)?,
            Mutation::ReplaceRecord(r) => hash_record(&mut writer, 3, r)?,
            Mutation::Delete(id) => {
                writer.0.update([4]);
                bincode::serialize_into(&mut writer, id).map_err(io)?;
            }
            _ => return Err(Error::Unsupported("mutation kind")),
        }
    }
    cancel.check()?;
    Ok(writer.0.finalize().into())
}

fn receipt_bytes(digest: [u8; 32], snapshot: Snapshot, inserted: &[GameId]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(56 + inserted.len() * 8);
    bytes.extend(digest);
    bytes.extend(snapshot.source);
    bytes.extend(snapshot.generation.to_le_bytes());
    for id in inserted {
        bytes.extend(id.0.to_le_bytes());
    }
    bytes
}

fn parse_receipt(bytes: &[u8], current: Snapshot, next: u64) -> Result<([u8; 32], CommitReceipt)> {
    if bytes.len() < 56 || bytes.len() > 56 + MAX_BATCH * 8 || !(bytes.len() - 56).is_multiple_of(8)
    {
        return Err(bad("mutation receipt size"));
    }
    let snapshot = Snapshot {
        source: bytes[32..48].try_into().unwrap(),
        generation: u64::from_le_bytes(bytes[48..56].try_into().unwrap()),
    };
    if snapshot.source != current.source
        || snapshot.generation == 0
        || snapshot.generation > current.generation
    {
        return Err(bad("mutation receipt snapshot"));
    }
    let inserted: Vec<_> = bytes[56..]
        .chunks_exact(8)
        .map(|b| GameId(u64::from_le_bytes(b.try_into().unwrap())))
        .collect();
    if inserted.iter().any(|id| id.0 == 0 || id.0 >= next)
        || inserted
            .windows(2)
            .any(|pair| pair[0].0.checked_add(1) != Some(pair[1].0))
    {
        return Err(bad("mutation receipt IDs"));
    }
    Ok((
        bytes[..32].try_into().unwrap(),
        CommitReceipt { snapshot, inserted },
    ))
}
const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
fn check_official_runtime(version: (i32, i32, i32)) -> Result<()> {
    if version != (1, 0, 3) {
        return Err(Error::Unsupported("official LMDB 1.0.3 required"));
    }
    Ok(())
}
fn require_official_runtime() -> Result<()> {
    let v = heed::lmdb_version();
    check_official_runtime((v.major, v.minor, v.patch))
}
pub(crate) fn create_native_file(path: &Path, map_bytes: usize) -> Result<()> {
    let v = heed::lmdb_version();
    create_native_file_checked(path, map_bytes, (v.major, v.minor, v.patch))
}
fn create_native_file_checked(
    path: &Path,
    map_bytes: usize,
    runtime: (i32, i32, i32),
) -> Result<()> {
    // The native C page-size API is necessary on hosts with 16 KiB OS
    // pages. Never let a host default produce an incompatible database.
    check_official_runtime(runtime)?;
    let p = std::ffi::CString::new(
        path.to_str()
            .ok_or_else(|| Error::Invalid("UTF-8 database path required".into()))?,
    )
    .map_err(|_| Error::Invalid("NUL in database path".into()))?;
    if map_bytes < 1024 * 1024 || !map_bytes.is_multiple_of(4096) {
        return Err(Error::Invalid(
            "map size must be a 4 KiB multiple, at least 1 MiB".into(),
        ));
    }
    // Reserve the name before native initialization; never overwrite an
    // existing database. On failure leave an explicit incomplete file
    // rather than deleting a pathname another process could have replaced.
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(io)?;
    use raw_lmdb_official as raw;
    fn status(rc: i32) -> plybyte_core::Result<()> {
        if rc == 0 {
            Ok(())
        } else {
            Err(Error::Io(format!("LMDB bootstrap error {rc}")))
        }
    }
    // SAFETY: env is owned exclusively here and is closed before heed
    // opens the path. All raw argument types come from the pinned header.
    unsafe {
        let mut env = std::ptr::null_mut();
        status(raw::pg_mdb_env_create(&mut env))?;
        let result = (|| {
            status(raw::pg_mdb_env_set_pagesize(env, 4096))?;
            status(raw::pg_mdb_env_set_mapsize(env, map_bytes))?;
            status(raw::pg_mdb_env_set_maxdbs(env, 10))?;
            status(raw::pg_mdb_env_set_maxreaders(env, 32))?;
            status(raw::pg_mdb_env_open(
                env,
                p.as_ptr(),
                raw::MDB_NOSUBDIR,
                0o600 as raw::mdb_mode_t,
            ))?;
            status(raw::pg_mdb_env_sync(env, 1))
        })();
        raw::pg_mdb_env_close(env);
        result?;
    }
    Ok(())
}
/// Canonical file extension for PlyByte 0.3.0 databases.
pub const DATABASE_EXTENSION: &str = "pbyte";
/// Clean-slate PlyByte 0.3.0 native format revision.
pub const FORMAT_REVISION: u32 = 1;
/// Clean-slate PlyByte 0.3.0 native index layout version.
pub const INDEX_VERSION: u16 = 1;

const SCHEMA: &[u8] = b"PBYTE030\x00checksum-off-4k-v1";
const PROFILE_DESCRIPTOR_KEY: &[u8] = b"pbyte-profile-v1";
const PROFILE_DESCRIPTOR_VERSION: u8 = 1;

/// Validate that a database file path uses the canonical `.pbyte` extension.
pub(crate) fn validate_pbyte_path(path: &Path) -> Result<()> {
    let ok = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(DATABASE_EXTENSION));
    if !ok {
        return Err(Error::Invalid(
            "database path must use the .pbyte extension".into(),
        ));
    }
    Ok(())
}

/// Public native storage acceleration profile over the single authoritative
/// `.pbyte` LMDB 1.0.3 environment and logical record format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StorageProfile {
    /// Minimal authoritative logical storage with exact native replay queries.
    Compact,
    /// Default profile: V7 routed cold-position fingerprints, exact hot rows,
    /// packed metadata indexes and prepared opening acceleration.
    #[default]
    Balanced,
    /// Balanced plus transactionally maintained compact-span complete-occurrence
    /// acceleration (`density32`, `span 16,384`) for selected recurring positions,
    /// with exact fallback for uncovered positions.
    Extended,
}

/// Configuration for a native PlyByte storage profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileOptions {
    pub profile: StorageProfile,
    /// Optional compact all-branch material-bound summaries (32 B/record) for
    /// selective material-predicate pruning. Off by default.
    pub material_bounds: bool,
}

impl Default for ProfileOptions {
    fn default() -> Self {
        Self::BALANCED
    }
}

impl ProfileOptions {
    pub const COMPACT: Self = Self {
        profile: StorageProfile::Compact,
        material_bounds: false,
    };
    pub const BALANCED: Self = Self {
        profile: StorageProfile::Balanced,
        material_bounds: false,
    };
    pub const EXTENDED: Self = Self {
        profile: StorageProfile::Extended,
        material_bounds: false,
    };
    pub const fn with_material_bounds(mut self, enabled: bool) -> Self {
        self.material_bounds = enabled;
        self
    }
}

fn encode_profile_descriptor(options: ProfileOptions, generation: u64) -> [u8; 17] {
    let code = match options.profile {
        StorageProfile::Compact => 0u8,
        StorageProfile::Balanced => 1u8,
        StorageProfile::Extended => 2u8,
    };
    let flags = u8::from(options.material_bounds);
    let mut out = [0u8; 17];
    out[0] = PROFILE_DESCRIPTOR_VERSION;
    out[1..5].copy_from_slice(&FORMAT_REVISION.to_le_bytes());
    out[5] = code;
    out[6] = flags;
    out[7..9].copy_from_slice(&INDEX_VERSION.to_le_bytes());
    out[9..17].copy_from_slice(&generation.to_le_bytes());
    out
}

fn decode_profile_descriptor(bytes: &[u8]) -> Result<(ProfileOptions, u64)> {
    if bytes.len() != 17 {
        return Err(Error::Unsupported("unsupported storage profile descriptor"));
    }
    if bytes[0] != PROFILE_DESCRIPTOR_VERSION {
        return Err(Error::Unsupported(
            "unsupported storage profile descriptor version",
        ));
    }
    let format_rev = u32::from_le_bytes(bytes[1..5].try_into().unwrap());
    if format_rev != FORMAT_REVISION {
        return Err(Error::Unsupported("unsupported database format revision"));
    }
    let profile = match bytes[5] {
        0 => StorageProfile::Compact,
        1 => StorageProfile::Balanced,
        2 => StorageProfile::Extended,
        _ => return Err(Error::Unsupported("unsupported storage profile")),
    };
    if bytes[6] & !1 != 0 {
        return Err(Error::Unsupported("unsupported storage profile flags"));
    }
    let index_ver = u16::from_le_bytes(bytes[7..9].try_into().unwrap());
    if index_ver != INDEX_VERSION {
        return Err(Error::Unsupported("unsupported database index version"));
    }
    let material_bounds = bytes[6] & 1 != 0;
    let generation = u64::from_le_bytes(bytes[9..17].try_into().unwrap());
    Ok((
        ProfileOptions {
            profile,
            material_bounds,
        },
        generation,
    ))
}

fn default_balanced_seeds() -> Vec<Start> {
    vec![
        Start::Standard,
        Start::Fen {
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
            chess960: false,
        },
    ]
}
#[path = "compact_record.rs"]
mod compact_record;
/// Optional acceleration coverage. Exact postings and their associated
/// opening aggregate cache are maintained as one unit in this generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexOptions {
    pub metadata: bool,
    pub exact_positions: bool,
    pub advanced_search: bool,
}
impl IndexOptions {
    pub const COMPACT: Self = Self {
        metadata: false,
        exact_positions: false,
        advanced_search: false,
    };
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub const PERSONAL: Self = Self {
        metadata: true,
        exact_positions: false,
        advanced_search: true,
    };
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub const REFERENCE: Self = Self {
        metadata: true,
        exact_positions: true,
        advanced_search: true,
    };
    fn flags(self) -> u8 {
        u8::from(self.metadata) | (u8::from(self.exact_positions) << 1)
    }
}
/// Explicit experimental summary codecs in one authoritative database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum SummaryMode {
    Off = 0,
    Full = 1,
    Compact = 2,
    Sparse = 3,
    Ever = 4,
    Early = 5,
    SparseEarly16 = 6,
    SparseEarly32 = 7,
    SparseEarly64 = 8,
    SparseEarlyFull = 9,
    SparseEarlyTerminal = 10,
}
impl SummaryMode {
    #[allow(dead_code)]
    fn profile(s: &str) -> Result<Self> {
        match s {
            "direct" => Ok(Self::Off),
            "summary" => Ok(Self::Full),
            "compact" => Ok(Self::Compact),
            "sparse" => Ok(Self::Sparse),
            "ever" => Ok(Self::Ever),
            "early" => Ok(Self::Early),
            "sparse-early16" => Ok(Self::SparseEarly16),
            "sparse-early32" => Ok(Self::SparseEarly32),
            "sparse-early64" => Ok(Self::SparseEarly64),
            "sparse-early-full" => Ok(Self::SparseEarlyFull),
            "sparse-early32-terminal" => Ok(Self::SparseEarlyTerminal),
            _ => Err(Error::Unsupported("summary profile")),
        }
    }
    fn early_cap(self) -> Option<usize> {
        match self {
            Self::SparseEarly16 => Some(16),
            Self::SparseEarly32 | Self::SparseEarlyTerminal => Some(32),
            Self::SparseEarly64 => Some(64),
            Self::SparseEarlyFull => Some(98),
            _ => None,
        }
    }
    fn payload(self, b: &[u8]) -> Result<&[u8]> {
        if self == Self::SparseEarlyTerminal {
            let (&last, base) = b
                .split_last()
                .ok_or_else(|| bad("terminal summary missing"))?;
            if last > 3 {
                return Err(bad("terminal summary code"));
            }
            Ok(base)
        } else {
            Ok(b)
        }
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn terminal(self, b: &[u8]) -> Result<Option<plybyte_index::advanced::records::Ending>> {
        use plybyte_index::advanced::records::Ending;
        if self != Self::SparseEarlyTerminal {
            return Ok(None);
        }
        Ok(Some(match b.last() {
            Some(0) => Ending::Other,
            Some(1) => Ending::Check,
            Some(2) => Ending::Mate,
            Some(3) => Ending::Stalemate,
            _ => return Err(bad("terminal summary code")),
        }))
    }
    fn enabled(self) -> bool {
        self != Self::Off
    }
    fn encode_game(self, g: &Game, c: &Cancel) -> Result<Vec<u8>> {
        if let Some(cap) = self.early_cap() {
            let (f, e) = EarlySummary::build(g, c)?;
            let mut b = e.encode_sparse_early(&f, cap)?;
            if self == Self::SparseEarlyTerminal {
                use plybyte_index::advanced::records::{classify_ending, Ending};
                b.push(match classify_ending(g, c)? {
                    Ending::Other => 0,
                    Ending::Check => 1,
                    Ending::Mate => 2,
                    Ending::Stalemate => 3,
                });
            }
            return Ok(b);
        }
        if self == Self::Early {
            let (f, e) = EarlySummary::build(g, c)?;
            let mut b = f.encode_compact();
            b.extend_from_slice(&e.encode());
            return Ok(b);
        }
        let f = FragmentSummary::build(g, c)?;
        Ok(match self {
            Self::Full => f.encode().to_vec(),
            Self::Compact => f.encode_compact(),
            Self::Sparse => f.encode_sparse(),
            Self::Ever => f.encode()[..96].to_vec(),
            _ => return Err(bad("summary mode disabled")),
        })
    }
    fn shared_material_exclusions(
        self,
        b: &[u8],
        plan: &chessdb_exec::query::ReplayPlan,
    ) -> Result<u64> {
        use chessdb_exec::material::MaterialBounds;
        let b = self.payload(b)?;
        if let Some(cap) = self.early_cap() {
            let (full, early) = EarlySummary::shared_material_bounds(b, cap)?;
            return Ok(
                plan.material_exclusions(&full, early.as_ref().map(|(label, b)| (*label, b, 10)))
            );
        }
        let full = match self {
            Self::Full => FragmentSummary::decode(b)?,
            Self::Compact => FragmentSummary::decode_compact(b)?,
            Self::Sparse => FragmentSummary::decode_sparse(b)?,
            Self::Early => {
                let n = b
                    .len()
                    .checked_sub(EarlySummary::BYTES)
                    .ok_or_else(|| bad("early summary length"))?;
                FragmentSummary::decode_compact(&b[..n])?
            }
            Self::Ever | Self::Off => return Ok(0),
            _ => return Err(bad("shared material summary mode")),
        }
        .encode();
        let bounds = MaterialBounds {
            min: std::array::from_fn(|i| i16::from(full[192 + i])),
            max: std::array::from_fn(|i| i16::from(full[204 + i])),
            ever: std::array::from_fn(|i| {
                u64::from_le_bytes(full[i * 8..i * 8 + 8].try_into().unwrap())
            }),
            always: std::array::from_fn(|i| {
                u64::from_le_bytes(full[96 + i * 8..104 + i * 8].try_into().unwrap())
            }),
        };
        Ok(plan.material_exclusions(&bounds, None))
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn may_match_pattern(self, b: &[u8], q: &Pattern) -> Result<bool> {
        let b = self.payload(b)?;
        if let Some(cap) = self.early_cap() {
            return EarlySummary::sparse_early_base(b, cap)?.may_match_pattern(q);
        }
        match self {
            Self::Full => FragmentSummary::decode(b)?.may_match_pattern(q),
            Self::Compact => FragmentSummary::decode_compact(b)?.may_match_pattern(q),
            Self::Sparse => FragmentSummary::decode_sparse(b)?.may_match_pattern(q),
            Self::Early => {
                let n = b
                    .len()
                    .checked_sub(EarlySummary::BYTES)
                    .ok_or_else(|| bad("early summary length"))?;
                FragmentSummary::decode_compact(&b[..n])?.may_match_pattern(q)
            }
            Self::Ever if b.len() == 96 => Ok(true),
            _ => Err(bad("pattern summary mode")),
        }
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn may_match(self, b: &[u8], q: &CompiledFragment) -> Result<bool> {
        let b = self.payload(b)?;
        if let Some(cap) = self.early_cap() {
            return EarlySummary::sparse_early_may_match(b, cap, q);
        }
        Ok(match self {
            Self::Full => FragmentSummary::decode(b)?.may_match(q),
            Self::Compact => FragmentSummary::decode_compact(b)?.may_match(q),
            Self::Sparse => FragmentSummary::decode_sparse(b)?.may_match(q),
            Self::Ever => FragmentSummary::may_match_ever(b, q)?,
            Self::Early => {
                let n = b
                    .len()
                    .checked_sub(EarlySummary::BYTES)
                    .ok_or_else(|| bad("early summary length"))?;
                let f = FragmentSummary::decode_compact(&b[..n])?;
                let e = EarlySummary::decode(&b[n..])?;
                f.may_match(q) && e.may_match(q).unwrap_or(true)
            }
            _ => return Err(bad("summary mode disabled")),
        })
    }
}
fn admission(e: AdmissionError) -> Error {
    match e {
        AdmissionError::Busy
        | AdmissionError::ReaderLimit
        | AdmissionError::WriterQueueFull
        | AdmissionError::GrowthPressure => Error::Busy,
        AdmissionError::Cancelled => Error::Cancelled,
        AdmissionError::InvalidLimits => Error::Invalid("native resource limits".into()),
    }
}
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
fn bad(e: impl std::fmt::Display) -> Error {
    Error::Corrupt(e.to_string())
}
fn key(id: GameId) -> [u8; 8] {
    id.0.to_be_bytes()
}
fn meta_bytes(sid: Snapshot, next: u64, digest: [u8; 32], index_digest: [u8; 32]) -> Vec<u8> {
    let mut b = SCHEMA.to_vec();
    b.extend(sid.source);
    b.extend(sid.generation.to_le_bytes());
    b.extend(next.to_le_bytes());
    b.extend(digest);
    b.extend(index_digest);
    b
}
fn parse_meta(b: &[u8]) -> Result<(Snapshot, u64, [u8; 32], [u8; 32])> {
    if b.len() != SCHEMA.len() + 96 || !b.starts_with(SCHEMA) {
        return Err(Error::Unsupported(
            "unsupported database schema; expected PBYTE030",
        ));
    }
    let b = &b[SCHEMA.len()..];
    let next = u64::from_le_bytes(b[24..32].try_into().unwrap());
    if next == 0 {
        return Err(bad("ID high water"));
    }
    Ok((
        Snapshot {
            source: b[..16].try_into().unwrap(),
            generation: u64::from_le_bytes(b[16..24].try_into().unwrap()),
        },
        next,
        b[32..64].try_into().unwrap(),
        b[64..96].try_into().unwrap(),
    ))
}
/// The same split PBX2 record codec used by the physical layout qualification.
#[cfg(test)]
pub(crate) fn split_game(g: &Game) -> Result<[Vec<u8>; 3]> {
    let full = crate::encode_storage(g).map_err(io)?;
    let hlen = u32::from_le_bytes(full[4..8].try_into().unwrap()) as usize;
    let h = full[..8 + hlen].to_vec();
    let words = g.line.moves.iter().map(|n| n.word).collect::<Vec<_>>();
    let moves = bincode::serialize(&(&g.start, words)).map_err(io)?;
    let off = h.len() + moves.len();
    if full.get(h.len()..off) != Some(moves.as_slice()) {
        return Err(bad("split codec mismatch"));
    }
    let ann = full[off..].to_vec();
    Ok([h, moves, ann])
}
#[derive(Clone, Copy)]
struct Tables {
    meta: Table,
    header: Table,
    moves: Table,
    ann: Table,
    variations: Table,
    dictionary: Table,
    index: Table,
    secondary: Table,
    summary: Table,
    facts: Table,
}
impl Tables {
    fn create(env: &Env, t: &mut RwTxn) -> Result<Self> {
        let mut table = |n| env.create_database::<Bytes, Bytes>(t, Some(n)).map_err(io);
        Ok(Self {
            meta: table("meta")?,
            header: table("headers")?,
            moves: table("moves")?,
            ann: table("annotations")?,
            variations: table("variation-moves")?,
            dictionary: table("entity-names")?,
            index: table("position-index")?,
            secondary: table("secondary")?,
            summary: table("fragment-summary")?,
            facts: table("record-facts")?,
        })
    }
    fn open(env: &Env, t: &RoTxn) -> Result<Self> {
        let table = |n| {
            env.open_database::<Bytes, Bytes>(t, Some(n))
                .map_err(io)?
                .ok_or_else(|| bad("missing table"))
        };
        Ok(Self {
            meta: table("meta")?,
            header: table("headers")?,
            moves: table("moves")?,
            ann: table("annotations")?,
            variations: table("variation-moves")?,
            dictionary: table("entity-names")?,
            index: table("position-index")?,
            secondary: table("secondary")?,
            summary: table("fragment-summary")?,
            facts: table("record-facts")?,
        })
    }
    // Absent on older files: never infer a narrow rating domain from
    // incomplete postings. A full metadata rebuild can certify it.
    fn narrow_rating_domain(self, t: &RoTxn) -> Result<bool> {
        match self.meta.get(t, b"narrow-rating-domain").map_err(io)? {
            None | Some([0]) => Ok(false),
            Some([1]) => Ok(true),
            _ => Err(bad("rating domain marker")),
        }
    }
    fn uncertain_text(self, t: &RoTxn) -> Result<bool> {
        match self.meta.get(t, b"uncertain-text").map_err(io)? {
            None => Ok(false),
            Some([1]) => Ok(true),
            _ => Err(bad("uncertain text marker")),
        }
    }
    fn extended(self, t: &RoTxn) -> Result<bool> {
        let state = self
            .meta
            .get(t, b"state")
            .map_err(io)?
            .ok_or_else(|| bad("missing state"))?;
        Ok(state.starts_with(SCHEMA))
    }
    fn profile_descriptor(self, t: &RoTxn, sid: Snapshot) -> Result<Option<ProfileOptions>> {
        let Some(raw) = self.meta.get(t, PROFILE_DESCRIPTOR_KEY).map_err(io)? else {
            return Ok(None);
        };
        let (opts, generation) = decode_profile_descriptor(raw)?;
        if generation != sid.generation {
            return Ok(None);
        }
        Ok(Some(opts))
    }
    fn write_state(
        self,
        t: &mut RwTxn,
        sid: Snapshot,
        next: u64,
        digest: [u8; 32],
        index_digest: [u8; 32],
        extended: bool,
    ) -> Result<()> {
        self.write_state_versioned(t, sid, next, digest, index_digest, extended, false)
    }
    #[allow(clippy::too_many_arguments)]
    fn write_state_versioned(
        self,
        t: &mut RwTxn,
        sid: Snapshot,
        next: u64,
        digest: [u8; 32],
        index_digest: [u8; 32],
        _extended: bool,
        _portfolio: bool,
    ) -> Result<()> {
        let bytes = meta_bytes(sid, next, digest, index_digest);
        self.meta.put(t, b"state", &bytes).map_err(io)
    }
    fn state(self, t: &RoTxn) -> Result<(Snapshot, u64, [u8; 32], [u8; 32])> {
        parse_meta(
            self.meta
                .get(t, b"state")
                .map_err(io)?
                .ok_or_else(|| bad("missing state"))?,
        )
    }
    fn coverage(self, t: &RoTxn) -> Result<(IndexOptions, SummaryMode)> {
        let flags = match self.meta.get(t, b"index-coverage").map_err(io)? {
            Some([v]) if *v <= 3 => *v,
            _ => return Err(bad("index coverage")),
        };
        let mode = match self.meta.get(t, b"summary-mode").map_err(io)? {
            Some([0]) => SummaryMode::Off,
            Some([1]) => SummaryMode::Full,
            Some([2]) => SummaryMode::Compact,
            Some([3]) => SummaryMode::Sparse,
            Some([4]) => SummaryMode::Ever,
            Some([5]) => SummaryMode::Early,
            Some([6]) => SummaryMode::SparseEarly16,
            Some([7]) => SummaryMode::SparseEarly32,
            Some([8]) => SummaryMode::SparseEarly64,
            Some([9]) => SummaryMode::SparseEarlyFull,
            Some([10]) => SummaryMode::SparseEarlyTerminal,
            _ => return Err(bad("summary mode")),
        };
        Ok((
            IndexOptions {
                metadata: flags & 1 != 0,
                exact_positions: flags & 2 != 0,
                advanced_search: mode.enabled(),
            },
            mode,
        ))
    }
    /// RecordAttributes begins with a fixed-int serialized RecordKind.
    /// Read only that discriminant for scope-only queries. Full attributes
    /// are validated on write and during semantic verification.
    fn record_kind(self, t: &RoTxn, id: GameId) -> Result<RecordKind> {
        let Some(bytes) = self.facts.get(t, &key(id)).map_err(io)? else {
            return Ok(RecordKind::Game);
        };
        projected_record_kind(bytes)
    }
    fn decode_attributes(bytes: Option<&[u8]>) -> Result<Option<StoredAttributes>> {
        bytes.map(StoredAttributes::decode).transpose()
    }
    fn indexed_attributes(self, t: &RoTxn, id: GameId) -> Result<Option<StoredAttributes>> {
        self.facts
            .get(t, &key(id))
            .map_err(io)?
            .map(StoredAttributes::decode_indexed)
            .transpose()
    }
    fn attributes(self, t: &RoTxn, id: GameId) -> Result<Option<StoredAttributes>> {
        Self::decode_attributes(self.facts.get(t, &key(id)).map_err(io)?)
    }
    fn intern(self, t: &mut RwTxn, name: &str, digest: &mut [u8; 32]) -> Result<u32> {
        // Bidirectional dictionary; exact UTF-8 bytes are retained. Hash keys
        // bound native key length. A collision is rejected rather than aliased.
        let mut lookup = vec![b'n'];
        lookup.extend(Sha256::digest(name.as_bytes()));
        if let Some(v) = self.dictionary.get(t, &lookup).map_err(io)? {
            let id = u32::from_le_bytes(v.try_into().map_err(bad)?);
            if self.name(t, id)? != name {
                return Err(bad("entity dictionary hash collision"));
            }
            return Ok(id);
        }
        let count = self.dictionary.stat(t).map_err(io)?.entries;
        if count % 2 != 0 {
            return Err(bad("dictionary pair count"));
        }
        let id = u32::try_from(count / 2 + 1).map_err(bad)?;
        let mut key = vec![b'i'];
        key.extend(id.to_be_bytes());
        if self.dictionary.get(t, &key).map_err(io)?.is_some() {
            return Err(bad("dictionary ID reused"));
        }
        self.dictionary
            .put(t, &lookup, &id.to_le_bytes())
            .map_err(io)?;
        self.dictionary.put(t, &key, name.as_bytes()).map_err(io)?;
        xor_record(digest, 5, &lookup, &id.to_le_bytes());
        xor_record(digest, 5, &key, name.as_bytes());
        Ok(id)
    }
    fn borrowed_name<'a>(self, t: &'a RoTxn, id: u32) -> Result<&'a str> {
        if id == 0 {
            return Err(bad("zero dictionary ID"));
        }
        let mut key = [0u8; 5];
        key[0] = b'i';
        key[1..].copy_from_slice(&id.to_be_bytes());
        let v = self
            .dictionary
            .get(t, &key)
            .map_err(io)?
            .ok_or_else(|| bad("missing entity name"))?;
        if v.len() > MAX_PAYLOAD {
            return Err(bad("entity name limit"));
        }
        std::str::from_utf8(v).map_err(bad)
    }
    fn name(self, t: &RoTxn, id: u32) -> Result<String> {
        self.borrowed_name(t, id).map(str::to_owned)
    }
    fn decode_header(self, t: &RoTxn, bytes: &[u8]) -> Result<Header> {
        compact_record::decode_header(bytes, |id| self.name(t, id))
    }
    fn game(self, t: &RoTxn, id: GameId) -> Result<Game> {
        let mut g = self.game_moves(t, self.header(t, id)?)?;
        if let Some(a) = self.ann.get(t, &key(id)).map_err(io)? {
            compact_record::apply_annotations(&mut g.line, a)?;
        }
        Ok(g)
    }
    fn game_moves(self, t: &RoTxn, h: Header) -> Result<Game> {
        let id = h.id;
        let mut g = self.mainline(t, h)?;
        if let Some(v) = self.variations.get(t, &key(id)).map_err(io)? {
            compact_record::apply_variations(&mut g.line, v)?;
        }
        Ok(g)
    }
    // Pinned borrowed canonical moves2. Standard starts are entirely unframed.
    fn borrowed_moves<'a>(self, t: &'a RoTxn, id: GameId, plies: u32) -> Result<(Start, &'a [u8])> {
        let b = self
            .moves
            .get(t, &key(id))
            .map_err(io)?
            .ok_or_else(|| bad("missing moves"))?;
        compact_record::borrowed(b, plies)
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn fragment_prefix(self, t: &RoTxn, h: &Header, plies: usize) -> Result<MainlinePrefix> {
        if plies > plybyte_index::advanced::MAX_PREFIX_PLIES {
            return Err(Error::Invalid("prefix depth".into()));
        }
        let (start, words) = self.borrowed_moves(t, h.id, h.mainline_plies)?;
        let prefix = words
            .chunks_exact(2)
            .take(plies)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect();
        MainlinePrefix::new(&start, prefix, words.len() / 2 <= plies)
    }
    fn mainline(self, t: &RoTxn, h: Header) -> Result<Game> {
        let (start, words) = self.borrowed_moves(t, h.id, h.mainline_plies)?;
        Ok(Game {
            header: h,
            start,
            line: compact_record::line(words),
        })
    }
    fn header(self, t: &RoTxn, id: GameId) -> Result<Header> {
        let v = self
            .header
            .get(t, &key(id))
            .map_err(io)?
            .ok_or(Error::NotFound)?;
        let mut h = self.decode_header(t, v)?;
        if h.result == Fact::Missing {
            if let Some(a) = self.indexed_attributes(t, id)? {
                h.result = a.result();
            }
        }
        if h.id != id {
            return Err(bad("header ID"));
        }
        Ok(h)
    }
    fn ids(self, t: &RoTxn) -> Result<Vec<GameId>> {
        let mut ids = Vec::new();
        for row in self.header.iter(t).map_err(io)? {
            let (k, _) = row.map_err(io)?;

            ids.push(GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)));
        }
        Ok(ids)
    }
}
/// Hash independent logical records, domain-separated by table. XOR permits
/// incremental replacement without rescanning the database. Integrity check,
/// not authentication against a writer who can change the state record.
fn xor_record(d: &mut [u8; 32], domain: u8, k: &[u8], v: &[u8]) {
    let mut h = Sha256::new();
    h.update([domain]);
    h.update((k.len() as u64).to_le_bytes());
    h.update(k);
    h.update((v.len() as u64).to_le_bytes());
    h.update(v);
    for (a, b) in d.iter_mut().zip(h.finalize()) {
        *a ^= b;
    }
}
struct Writer<'a, 'env> {
    tables: Tables,
    t: &'a mut RwTxn<'env>,
    digest: &'a mut [u8; 32],
}
impl DiskRead for Writer<'_, '_> {
    fn get(&self, k: &[u8], max: usize) -> Result<Option<Vec<u8>>> {
        Lmdb {
            table: self.tables.index,
            tx: self.t,
        }
        .get(k, max)
    }
    fn scan(&self, a: &[u8], b: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
        Lmdb {
            table: self.tables.index,
            tx: self.t,
        }
        .scan(a, b, visit)
    }
    fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
        Lmdb {
            table: self.tables.index,
            tx: self.t,
        }
        .scan_all(visit)
    }
}
impl mutable::Write for Writer<'_, '_> {
    fn put(&mut self, k: &[u8], v: &[u8]) -> Result<()> {
        if let Some(old) = self.tables.index.get(self.t, k).map_err(io)? {
            xor_record(self.digest, 1, k, old);
        }
        xor_record(self.digest, 1, k, v);
        self.tables.index.put(self.t, k, v).map_err(io)
    }
    fn remove(&mut self, k: &[u8]) -> Result<()> {
        let old = self
            .tables
            .index
            .get(self.t, k)
            .map_err(io)?
            .ok_or_else(|| bad("missing index deletion"))?;
        xor_record(self.digest, 1, k, old);
        if !self.tables.index.delete(self.t, k).map_err(io)? {
            return Err(bad("missing index deletion"));
        }
        Ok(())
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.tables.header(self.t, id)
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.tables.game(self.t, id)
    }
}
#[derive(Debug, Clone, Copy)]
pub struct DictionaryMaintenance {
    pub before: u64,
    pub after: u64,
    pub headers_rewritten: u64,
}
#[derive(Default, Debug, Clone, Copy)]
pub(crate) struct MutationStats {
    pub changed_games: u64,
    pub header_writes: u64,
    pub move_writes: u64,
    pub annotation_writes: u64,
    pub variation_writes: u64,
    pub secondary_writes: u64,
    pub summary_builds: u64,
    pub summary_writes: u64,
    pub fact_writes: u64,
    pub index: mutable::EditStats,
}
impl MutationStats {
    fn add(&mut self, s: mutable::EditStats) {
        self.index.positions_changed += s.positions_changed;
        self.index.posting_writes += s.posting_writes;
        self.index.aggregate_writes += s.aggregate_writes;
        self.index.promotions += s.promotions;
        self.index.demotions += s.demotions;
    }
}
#[derive(Debug, Default, Clone, Copy)]
#[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
pub struct FragmentDiagnostics {
    pub candidates: u64,
    pub headers: u64,
    pub header_projections: u64,
    pub branchless_replays: u64,
    pub branched_replays: u64,
    pub summaries: u64,
    pub header_ns: u64,
    pub summary_get_ns: u64,
    pub summary_filter_ns: u64,
    pub body_ns: u64,
    pub replay_ns: u64,
    pub result_ns: u64,
    pub prefix_ns: u64,
    pub prefix_matches: u64,
    pub prefix_rejections: u64,
    pub bodies: u64,
    pub matches: u64,
    pub direct_ranges: u64,
    pub summary_ranges: u64,
    pub metadata_ranges: u64,
    pub terminal_ranges: u64,
    pub temporal_ranges: u64,
    pub pattern_ranges: u64,
    pub planning_ns: u64,
    pub planner_sampled: u64,
    pub planner_possible: u64,
    pub work: Work,
}
#[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
impl FragmentDiagnostics {
    pub fn merge(&mut self, x: Self) {
        self.candidates += x.candidates;
        self.headers += x.headers;
        self.header_projections += x.header_projections;
        self.branchless_replays += x.branchless_replays;
        self.branched_replays += x.branched_replays;
        self.summaries += x.summaries;
        self.bodies += x.bodies;
        self.matches += x.matches;
        self.direct_ranges += x.direct_ranges;
        self.summary_ranges += x.summary_ranges;
        self.metadata_ranges += x.metadata_ranges;
        self.terminal_ranges += x.terminal_ranges;
        self.temporal_ranges += x.temporal_ranges;
        self.pattern_ranges += x.pattern_ranges;
        self.planning_ns += x.planning_ns;
        self.planner_sampled += x.planner_sampled;
        self.planner_possible += x.planner_possible;
        self.header_ns += x.header_ns;
        self.summary_get_ns += x.summary_get_ns;
        self.summary_filter_ns += x.summary_filter_ns;
        self.body_ns += x.body_ns;
        self.replay_ns += x.replay_ns;
        self.result_ns += x.result_ns;
        self.prefix_ns += x.prefix_ns;
        self.prefix_matches += x.prefix_matches;
        self.prefix_rejections += x.prefix_rejections;
        self.work.positions_tested += x.work.positions_tested;
        self.work.moves_replayed += x.work.moves_replayed;
        self.work.predicate_checks += x.work.predicate_checks;
        self.work.moves_avoided += x.work.moves_avoided;
        self.work.touch_words_examined += x.work.touch_words_examined;
    }
}
pub(crate) struct Pinned<'a> {
    tables: Tables,
    tx: &'a RoTxn<'a>,
    sid: Snapshot,
    next_id: u64,
    // Immutable MVCC snapshot: the header cardinality cannot change during
    // this scope. Lazily obtain it so other operations pay no LMDB stat call.
    count_cache: std::sync::OnceLock<u64>,
    native_domain_cache: std::sync::OnceLock<NativeDomain>,
    coverage: IndexOptions,
    summaries: SummaryMode,
    extended: bool,
    uncertain_text: bool,
    narrow_rating_domain: bool,
}
/// Transaction-bound header. Dictionary and compact text borrow mapped
/// bytes; supplemental facts use their existing checked private decoder.
pub struct NativeHeaderRef<'a> {
    pub id: GameId,
    pub mainline_plies: u32,
    names: [Option<&'a str>; 4],
    scalar: compact_record::OpeningProjection<'a>,
    round: Option<&'a str>,
    attrs: Option<StoredAttributes>,
}
impl chessdb::query::MetadataView for NativeHeaderRef<'_> {
    fn text(&self, field: chessdb::query::TextField) -> Fact<&str> {
        use chessdb::query::TextField as F;
        if self
            .attrs
            .as_ref()
            .is_some_and(|a| a.text_is_undecodable(field))
        {
            return Fact::Undecodable;
        }
        let value = match field {
            F::White => self.names[0],
            F::Black => self.names[1],
            F::Event => self.names[2],
            F::Site => self.names[3],
            F::Eco => self.scalar.eco,
            F::Round => self.round,
            F::Annotator
            | F::Source
            | F::WhiteLastName
            | F::WhiteFirstName
            | F::BlackLastName
            | F::BlackFirstName => self.attrs.as_ref().and_then(|a| a.text(field)),
            _ => return Fact::Unsupported,
        };
        value
            .filter(|s| !s.is_empty())
            .map_or(Fact::Missing, Fact::Value)
    }
    fn number(&self, field: chessdb::query::NumberField) -> Fact<u32> {
        chessdb::query::MetadataView::number(&self.scalar, field)
    }
    fn date(&self) -> Fact<PartialDate> {
        chessdb::query::MetadataView::date(&self.scalar)
    }
    fn score(&self) -> Fact<Score> {
        self.attrs
            .as_ref()
            .map_or(self.scalar.result, StoredAttributes::result)
    }
    fn eco_code(&self) -> Fact<chessdb::metadata::EcoCode> {
        match self
            .attrs
            .as_ref()
            .map_or(Fact::Missing, StoredAttributes::eco)
        {
            Fact::Missing => chessdb::query::MetadataView::eco_code(&self.scalar),
            fact => fact,
        }
    }
    fn time_controls(&self) -> Fact<chessdb::metadata::TimeControls> {
        self.attrs
            .as_ref()
            .map_or(Fact::Missing, StoredAttributes::time_controls)
    }
    fn rating(
        &self,
        side: chessdb::metadata::PlayerSide,
        kind: chessdb::metadata::RatingKind,
    ) -> Fact<u32> {
        if kind == chessdb::metadata::RatingKind::ELO {
            chessdb::query::MetadataView::rating(&self.scalar, side, kind)
        } else {
            self.attrs
                .as_ref()
                .and_then(StoredAttributes::additional)
                .map_or(Fact::Unsupported, |a| a.rating(side, kind))
        }
    }
    fn event_date(&self) -> Fact<PartialDate> {
        self.attrs
            .as_ref()
            .and_then(StoredAttributes::additional)
            .map_or(Fact::Unsupported, |a| a.event_date)
    }
    fn award_method(&self) -> Fact<chessdb::metadata::AwardMethod> {
        self.attrs
            .as_ref()
            .and_then(StoredAttributes::additional)
            .map_or(Fact::Unsupported, |a| a.award_method)
    }
    fn reported_count(
        &self,
        unit: chessdb::metadata::CountUnit,
    ) -> Fact<chessdb::metadata::ReportedCount> {
        self.attrs
            .as_ref()
            .map_or(Fact::Unsupported, |a| a.reported_count(unit))
    }
}
impl Pinned<'_> {
    pub(crate) fn borrowed_header(&self, id: chessdb::GameId) -> Result<NativeHeaderRef<'_>> {
        let local = GameId(id.0);
        let bytes = self
            .tables
            .header
            .get(self.tx, &key(local))
            .map_err(io)?
            .ok_or(Error::NotFound)?;
        let (scalar, round) = compact_record::borrowed_projection(bytes)?;
        if scalar.id != local {
            return Err(bad("header ID"));
        }
        let mut names = [None; 4];
        for (n, name) in scalar.names.iter().copied().zip(&mut names) {
            if n == 0 {
                continue;
            }
            let mut k = [0u8; 5];
            k[0] = b'i';
            k[1..].copy_from_slice(&n.to_be_bytes());
            let v = self
                .tables
                .dictionary
                .get(self.tx, &k)
                .map_err(io)?
                .ok_or_else(|| bad("missing entity name"))?;
            if v.len() > MAX_PAYLOAD {
                return Err(bad("entity name limit"));
            }
            *name = Some(std::str::from_utf8(v).map_err(bad)?);
        }
        let attrs = self.tables.attributes(self.tx, local)?;
        Ok(NativeHeaderRef {
            id: scalar.id,
            mainline_plies: scalar.plies,
            names,
            scalar,
            round,
            attrs,
        })
    }
}
impl Source for Pinned<'_> {
    fn id(&self) -> Snapshot {
        self.sid
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.tables.game(self.tx, id)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.tables.header(self.tx, id)
    }
}
impl plybyte_index::advanced::records::RecordSource for Pinned<'_> {
    fn validate_metadata(
        &self,
        criteria: &plybyte_index::advanced::records::Criteria,
    ) -> Result<()> {
        if criteria.scope == Eligibility::GuidingTexts {
            return Err(Error::Unsupported("guiding text import not implemented"));
        }
        // Native 2CBH flags can be present; classic and authored records
        // expose missing time control rather than fabricated categories.
        Ok(())
    }
    fn facts(&self, id: GameId) -> Result<RecordFacts> {
        let header = self.header(id)?;
        let attributes = match self.tables.attributes(self.tx, id)? {
            Some(a) => a,
            None => {
                let (start, _) = self
                    .tables
                    .borrowed_moves(self.tx, id, header.mainline_plies)?;
                StoredAttributes::authored(&Game {
                    header: header.clone(),
                    start,
                    line: Line::default(),
                })?
            }
        };
        attributes.facts(header)
    }
}
pub(crate) fn shared_query_error(error: chessdb::query::QueryError) -> Error {
    error.into()
}
pub(crate) struct NativeQueryCapabilities {
    witnesses: bool,
}
impl NativeQueryCapabilities {
    pub const fn page() -> Self {
        Self { witnesses: false }
    }
    pub const fn witnesses() -> Self {
        Self { witnesses: true }
    }
}
impl chessdb::query::Capabilities for NativeQueryCapabilities {
    fn variation_scope(&self, scope: chessdb::query::VariationScope) -> bool {
        use chessdb::query::VariationScope as S;
        matches!(scope, S::Mainline | S::AllVariations)
    }
    fn board_atom(&self, atom: &chessdb::query::BoardAtom) -> bool {
        use chessdb::query::BoardAtom as A;
        matches!(
            atom,
            A::Exact(_)
                | A::Fragment(_)
                | A::Material(_)
                | A::RoleCount { .. }
                | A::PawnMask { .. }
        )
    }
    fn record_atom(&self, atom: &chessdb::query::RecordAtom) -> bool {
        use chessdb::query::RecordAtom as A;
        matches!(
            atom,
            A::Metadata(_) | A::Annotation(_) | A::Exists(_) | A::Terminal(_)
        )
    }
    fn projection(&self, p: chessdb::query::Projection) -> bool {
        use chessdb::query::Projection as P;
        if self.witnesses {
            matches!(p, P::Ids | P::FirstWitnessPerClause | P::AllWitnesses)
        } else {
            p == P::Ids
        }
    }

    fn annotation_inventory(&self) -> chessdb::annotation::Inventory {
        chessdb::annotation::Inventory::StoredLogical
    }

    fn annotation(&self, p: &chessdb::annotation::Predicate) -> bool {
        use chessdb::annotation::{Criterion, Kind, Scope};
        matches!(
            p.scope,
            Scope::Any | Scope::Initial | Scope::MainlineMove | Scope::VariationMove
        ) && match &p.criterion {
            Criterion::Any
            | Criterion::Text { .. }
            | Criterion::WholeWord(_)
            | Criterion::Symbol(_) => true,
            Criterion::Kind(k) => matches!(k, Kind::Text | Kind::Symbol),
            _ => false,
        }
    }

    fn eco_scheme(&self, scheme: chessdb::metadata::EcoScheme) -> bool {
        matches!(
            scheme,
            chessdb::metadata::EcoScheme::ChessBase | chessdb::metadata::EcoScheme::Scid
        )
    }
    fn field(&self, field: chessdb::query::Field) -> bool {
        if let chessdb::query::Field::Rating(_, _) = field {
            // Stored canonical metadata can carry every standardized kind.
            // Per-record unsupported facts still remain explicit errors.
            return true;
        }
        use chessdb::query::{Field, NumberField, TextField};
        matches!(
            field,
            Field::Text(
                TextField::White
                    | TextField::Black
                    | TextField::Event
                    | TextField::Site
                    | TextField::Eco
                    | TextField::Round
                    | TextField::Annotator
                    | TextField::Source
                    | TextField::WhiteLastName
                    | TextField::WhiteFirstName
                    | TextField::BlackLastName
                    | TextField::BlackFirstName
            ) | Field::Number(NumberField::Year | NumberField::MainlinePlies)
                | Field::Date
                | Field::EventDate
                | Field::AwardMethod
                | Field::Score
                | Field::TimeControl
                | Field::EcoCode
                | Field::ReportedCount(_)
        )
    }
    fn eligibility(&self, scope: chessdb::query::Eligibility) -> bool {
        use chessdb::query::Eligibility as S;
        matches!(scope, S::Games | S::Analysis | S::GamesAndAnalysis)
    }
    fn sort(&self, sort: chessdb::query::Sort) -> bool {
        use chessdb::query::Sort as S;
        matches!(
            sort,
            S::Id
                | S::YearAscending
                | S::YearDescending
                | S::WhiteEloDescending
                | S::BlackEloDescending
                | S::StrongestDescending
                | S::DateAscending
                | S::DateDescending
        )
    }
}
// Only the branch descriptors and borrowed line slices are retained.
// Mainline and alternatives are each replayed once, with one checkpoint
// per active recursion level, not a materialized game or annotations.
type SharedBranches<'a> = BTreeMap<Vec<u32>, Vec<(u32, u32, &'a [u8])>>;
struct SharedWalk<'data, 'state, 'plan, C: QueryCancel> {
    id: chessdb::GameId,
    labels: chessdb::query::MoveLabels,
    state: &'state mut chessdb_exec::query::ReplayState<'plan>,
    c: &'state C,
    branches: SharedBranches<'data>,
    reuse_material: bool,
    observed: u64,
}
impl<'data, C: QueryCancel> SharedWalk<'data, '_, '_, C> {
    fn line(
        &mut self,
        mut board: gigachess::Board,
        words: &'data [u8],
        base: u32,
        path: &mut Vec<u32>,
    ) -> Result<()> {
        use chessdb::OccurrenceRef;
        let children = self.branches.remove(path.as_slice()).unwrap_or_default();
        let mut children = children.into_iter().peekable();
        let mut checkpoint = Vec::new();
        let checkers = if path.is_empty() {
            self.state.needs_checkers()
        } else {
            self.state.needs_variation_checkers()
        };
        let len = u32::try_from(words.len() / 2).map_err(bad)?;
        for local in 0..=len {
            self.c.check()?;
            self.observed += 1;
            let ply = base
                .checked_add(local)
                .ok_or_else(|| bad("shared ply overflow"))?;
            let next = if local < len {
                let i = local as usize * 2;
                Some(u16::from_le_bytes([words[i], words[i + 1]]))
            } else {
                None
            };
            let endpoint = OccurrenceRef {
                game: self.id,
                variation: path,
                ply,
                next,
            };
            if local == 0 && !path.is_empty() {
                self.state
                    .branch_root(endpoint)
                    .map_err(shared_query_error)?;
            } else {
                let result = if self.reuse_material {
                    self.state.observe_native(&board, self.labels, endpoint)
                } else {
                    self.state.observe(&board, self.labels, endpoint)
                };
                result.map_err(shared_query_error)?;
            }
            if self.state.decided()
                || self
                    .state
                    .line_exhausted(self.labels, ply, !path.is_empty())
            {
                return Ok(());
            }
            if children.peek().is_some_and(|x| x.0 == local) {
                self.state.save_prefix(&mut checkpoint);
                while children.peek().is_some_and(|x| x.0 == local) {
                    let (_, alt, line) = children.next().expect("peeked child");
                    self.state
                        .restore_prefix(&checkpoint)
                        .map_err(shared_query_error)?;
                    path.extend([local, alt]);
                    self.line(board, line, ply, path)?;
                    path.truncate(path.len() - 2);
                    if self.state.decided() {
                        return Ok(());
                    }
                }
                self.state
                    .restore_prefix(&checkpoint)
                    .map_err(shared_query_error)?;
            }
            if let Some(word) = next {
                let mv = gigachess::Move::from_word(word);
                if checkers {
                    board.play_checkered(mv)
                } else {
                    board.play_fast(mv)
                }
                .map_err(|_| bad("illegal shared moves2"))?;
            }
        }
        if children.next().is_some() {
            return Err(bad("shared variation anchor"));
        }
        Ok(())
    }
}
/// Native metadata projection. Numeric-only and position-only queries
/// borrow the compact header prefix and never fetch dictionary names or
/// decode tags. Full text fields retain the existing owned header path.
enum SharedHeader<'a> {
    Full(Header, Option<StoredAttributes>),
    Numeric(
        compact_record::OpeningProjection<'a>,
        Option<StoredAttributes>,
    ),
}
fn shared_needs_attributes(query: &chessdb::query::Query, extended: bool) -> bool {
    use chessdb::query::{Field, TextField};
    if shared_needs_full_attributes(query) {
        return true;
    }
    if extended {
        fn needs(e: &chessdb::query::Expr<chessdb::query::RecordAtom>) -> bool {
            use chessdb::query::{Expr, RecordAtom};
            match e {
                Expr::Atom(RecordAtom::Metadata(m)) => {
                    m.fields().any(|f| matches!(f, Field::Text(_)))
                }
                Expr::All(xs) | Expr::Any(xs) => xs.iter().any(needs),
                Expr::Not(x) => needs(x),
                _ => false,
            }
        }
        if needs(query.expression()) {
            return true;
        }
    }
    [
        Field::Text(TextField::Annotator),
        Field::Text(TextField::Source),
        Field::Score,
        Field::TimeControl,
        Field::EcoCode,
        Field::Text(TextField::WhiteLastName),
        Field::Text(TextField::WhiteFirstName),
        Field::Text(TextField::BlackLastName),
        Field::Text(TextField::BlackFirstName),
    ]
    .into_iter()
    .any(|f| query.references(f))
}
fn shared_needs_full_attributes(query: &chessdb::query::Query) -> bool {
    use chessdb::query::{Expr, Field, RatingKind, RecordAtom};
    fn needs(e: &Expr<RecordAtom>) -> bool {
        match e {
            Expr::Atom(RecordAtom::Metadata(m)) => m.fields().any(|f| match f {
                Field::ReportedCount(_) | Field::EventDate | Field::AwardMethod => true,
                Field::Rating(_, kind) => kind != RatingKind::ELO,
                _ => false,
            }),
            Expr::All(xs) | Expr::Any(xs) => xs.iter().any(needs),
            Expr::Not(x) => needs(x),
            _ => false,
        }
    }
    needs(query.expression())
}
// A numeric posting screen may skip records only when every referenced
// predicate is total over the certified native domain. Otherwise it could
// suppress an Unsupported/Undecodable result before a later false conjunct.
fn safe_numeric_screen(
    expr: &chessdb::query::Expr<chessdb::query::RecordAtom>,
    narrow: bool,
) -> bool {
    use chessdb::query::{Expr, MetadataAtom as M, NumberField, RatingKind, RecordAtom};
    match expr {
        Expr::True | Expr::False => true,
        Expr::All(xs) | Expr::Any(xs) => xs.iter().all(|e| safe_numeric_screen(e, narrow)),
        Expr::Not(x) => safe_numeric_screen(x, narrow),
        Expr::Atom(RecordAtom::Metadata(M::Number {
            field: NumberField::Year | NumberField::MainlinePlies,
            ..
        })) => true,
        Expr::Atom(RecordAtom::Metadata(M::Rating { kind, .. })) => {
            narrow && *kind == RatingKind::ELO
        }
        Expr::Atom(RecordAtom::Metadata(M::RatingPair { .. })) => narrow,
        _ => false,
    }
}
fn narrow_ratings(header: &Header) -> bool {
    [header.white_elo, header.black_elo]
        .into_iter()
        .all(|f| match f {
            Fact::Missing => true,
            Fact::Value(n) => n <= u32::from(u16::MAX),
            _ => false,
        })
}
fn shared_numeric_header(query: &chessdb::query::Query) -> bool {
    use chessdb::query::{Field, TextField as F};
    ![
        F::White,
        F::Black,
        F::Event,
        F::Site,
        F::Eco,
        F::Round,
        F::Annotator,
        F::Source,
        F::WhiteLastName,
        F::WhiteFirstName,
        F::BlackLastName,
        F::BlackFirstName,
    ]
    .into_iter()
    .any(|f| query.references(Field::Text(f)))
}
impl SharedHeader<'_> {
    fn id_and_plies(&self) -> (GameId, u32) {
        match self {
            Self::Full(h, _) => (h.id, h.mainline_plies),
            Self::Numeric(p, _) => (p.id, p.plies),
        }
    }
    fn attrs(&self) -> Option<&StoredAttributes> {
        match self {
            Self::Full(_, a) | Self::Numeric(_, a) => a.as_ref(),
        }
    }
    fn set_attrs(&mut self, attrs: Option<StoredAttributes>) {
        match self {
            Self::Full(_, a) | Self::Numeric(_, a) => *a = attrs,
        }
    }
    fn date_value(&self) -> PartialDate {
        match self {
            Self::Full(h, _) => h.date,
            Self::Numeric(p, _) => p.date,
        }
    }
    fn result_value(&self) -> Fact<Score> {
        match self {
            Self::Full(h, _) => h.result,
            Self::Numeric(p, _) => p.result,
        }
    }
    fn ratings(&self) -> [Fact<u32>; 2] {
        match self {
            Self::Full(h, _) => [h.white_elo, h.black_elo],
            Self::Numeric(p, _) => p.ratings,
        }
    }
}
impl chessdb::query::MetadataView for SharedHeader<'_> {
    fn text(&self, field: chessdb::query::TextField) -> chessdb::query::Fact<&str> {
        use chessdb::query::{Fact, TextField as F};
        let Self::Full(h, attrs) = self else {
            return Fact::Unsupported;
        };
        if attrs.as_ref().is_some_and(|a| a.text_is_undecodable(field)) {
            return Fact::Undecodable;
        }
        let s = match field {
            F::White => h.white.name.as_deref(),
            F::Black => h.black.name.as_deref(),
            F::Event => h.event.name.as_deref(),
            F::Site => h.site.name.as_deref(),
            F::Eco => h.eco.as_deref(),
            F::Round => h.round.as_deref(),
            F::Annotator
            | F::Source
            | F::WhiteLastName
            | F::WhiteFirstName
            | F::BlackLastName
            | F::BlackFirstName => attrs.as_ref().and_then(|a| a.text(field)),
            _ => return Fact::Unsupported,
        };
        s.filter(|s| !s.is_empty())
            .map_or(Fact::Missing, Fact::Value)
    }
    fn eco_code(&self) -> chessdb::query::Fact<chessdb::query::EcoCode> {
        use chessdb::query::{EcoCode, Fact};
        let stored = self.attrs().map_or(Fact::Missing, StoredAttributes::eco);
        if stored != Fact::Missing {
            return stored;
        }
        let text = match self {
            Self::Full(h, _) => h.eco.as_deref(),
            Self::Numeric(h, _) => h.eco,
        };
        match text {
            None => Fact::Missing,
            Some(t) => t.parse::<EcoCode>().map_or(Fact::Undecodable, Fact::Value),
        }
    }
    fn date(&self) -> chessdb::query::Fact<chessdb::query::PartialDate> {
        let d = self.date_value();
        chessdb::query::date_fact(d.year_opt(), d.month, d.day)
    }
    fn score(&self) -> chessdb::query::Fact<chessdb::query::Score> {
        self.attrs()
            .map_or_else(|| self.result_value(), |a| a.result())
    }
    fn time_controls(&self) -> chessdb::query::Fact<chessdb::query::TimeControls> {
        use chessdb::query::Fact;
        self.attrs()
            .map_or(Fact::Missing, StoredAttributes::time_controls)
    }
    fn number(&self, field: chessdb::query::NumberField) -> Fact<u32> {
        header_number(field, self.date_value(), self.id_and_plies().1)
    }
    fn rating(
        &self,
        side: chessdb::metadata::PlayerSide,
        kind: chessdb::metadata::RatingKind,
    ) -> Fact<u32> {
        if kind == chessdb::metadata::RatingKind::ELO {
            self.ratings()[match side {
                chessdb::metadata::PlayerSide::White => 0,
                chessdb::metadata::PlayerSide::Black => 1,
            }]
        } else {
            self.attrs()
                .and_then(StoredAttributes::additional)
                .map_or(Fact::Unsupported, |a| a.rating(side, kind))
        }
    }
    fn event_date(&self) -> Fact<PartialDate> {
        self.attrs()
            .and_then(StoredAttributes::additional)
            .map_or(Fact::Unsupported, |a| a.event_date)
    }
    fn award_method(&self) -> Fact<chessdb::metadata::AwardMethod> {
        self.attrs()
            .and_then(StoredAttributes::additional)
            .map_or(Fact::Unsupported, |a| a.award_method)
    }
    fn reported_count(
        &self,
        unit: chessdb::metadata::CountUnit,
    ) -> Fact<chessdb::metadata::ReportedCount> {
        self.attrs()
            .map_or(Fact::Unsupported, |a| a.reported_count(unit))
    }
}
#[inline]
fn header_number(field: chessdb::query::NumberField, date: PartialDate, plies: u32) -> Fact<u32> {
    use chessdb::query::NumberField as F;
    match field {
        F::Year => date
            .year_opt()
            .map_or(Fact::Missing, |n| Fact::Value(u32::from(n))),
        F::MainlinePlies => Fact::Value(plies),
        _ => Fact::Unsupported,
    }
}
impl chessdb_exec::query::EvaluationView for SharedHeader<'_> {}
// Only used when the compiled request does not need supplemental facts
// or text. The actual physical prefix decoder and logical scalar rules
// are shared with the full header path.
impl chessdb::query::MetadataView for compact_record::OpeningProjection<'_> {
    fn text(&self, _: chessdb::query::TextField) -> Fact<&str> {
        Fact::Unsupported
    }
    fn number(&self, field: chessdb::query::NumberField) -> Fact<u32> {
        header_number(field, self.date, self.plies)
    }
    fn rating(
        &self,
        side: chessdb::metadata::PlayerSide,
        kind: chessdb::metadata::RatingKind,
    ) -> Fact<u32> {
        if kind != chessdb::metadata::RatingKind::ELO {
            return Fact::Unsupported;
        }
        self.ratings[match side {
            chessdb::metadata::PlayerSide::White => 0,
            chessdb::metadata::PlayerSide::Black => 1,
        }]
    }
    fn date(&self) -> Fact<PartialDate> {
        chessdb::query::date_fact(self.date.year_opt(), self.date.month, self.date.day)
    }
    fn score(&self) -> Fact<Score> {
        self.result
    }
    fn time_controls(&self) -> Fact<chessdb::query::TimeControls> {
        Fact::Missing
    }
    fn eco_code(&self) -> Fact<chessdb::query::EcoCode> {
        self.eco.map_or(Fact::Missing, |t| {
            t.parse().map_or(Fact::Undecodable, Fact::Value)
        })
    }
}
/// A single requested dictionary field, borrowing its UTF-8 value from
/// the current read transaction. No owned Header or unrelated text decoding.
struct SelectedName<'a> {
    field: chessdb::query::TextField,
    name: Option<&'a str>,
}
impl chessdb::query::MetadataView for SelectedName<'_> {
    fn number(&self, _: chessdb::query::NumberField) -> Fact<u32> {
        Fact::Unsupported
    }

    fn text(&self, field: chessdb::query::TextField) -> Fact<&str> {
        if self.field == field {
            self.name
                .filter(|s| !s.is_empty())
                .map_or(Fact::Missing, Fact::Value)
        } else {
            Fact::Unsupported
        }
    }
}
/// The common either-player contains query can use the same typed metadata
/// evaluator with two authoritative borrowed dictionary names. The other
/// fields are deliberately unavailable to this narrowly admitted query.
struct SelectedPlayers<'a>([Option<&'a str>; 2]);
impl chessdb::query::MetadataView for SelectedPlayers<'_> {
    fn number(&self, _: chessdb::query::NumberField) -> Fact<u32> {
        Fact::Unsupported
    }

    fn text(&self, field: chessdb::query::TextField) -> Fact<&str> {
        use chessdb::query::TextField as F;
        let name = match field {
            F::White => self.0[0],
            F::Black => self.0[1],
            _ => return Fact::Unsupported,
        };
        name.filter(|s| !s.is_empty())
            .map_or(Fact::Missing, Fact::Value)
    }
}
fn paired_name_contains(query: &chessdb::query::Query) -> bool {
    use chessdb::query::{Expr, MetadataAtom, RecordAtom, TextField as F};
    let Expr::Any(children) = query.expression() else {
        return false;
    };
    let [Expr::Atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: a,
        mode: chessdb::text::TextMatch::Contains,
        value: x,
    })), Expr::Atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: b,
        mode: chessdb::text::TextMatch::Contains,
        value: y,
    }))] = children.as_slice()
    else {
        return false;
    };
    matches!((a, b), (F::White, F::Black) | (F::Black, F::White)) && x == y
}
/// Only a necessary record-level annotation conjunct warrants an eager
/// pre-replay read. Board OR annotation can resolve without touching notes.
fn required_annotation_gate(e: &chessdb::query::Expr<chessdb::query::RecordAtom>) -> bool {
    use chessdb::query::{Expr, RecordAtom};
    match e {
        Expr::Atom(RecordAtom::Annotation(_)) => true,
        Expr::All(v) => v.iter().any(required_annotation_gate),
        Expr::Not(e) => matches!(e.as_ref(), Expr::Atom(RecordAtom::Annotation(_))),
        _ => false,
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExplorerExecutionStats {
    pub candidate_rows: u64,
    pub candidate_count: Option<u64>,
    pub examined: u64,
    pub metadata_matches: u64,
    pub posting_hits: u64,
    pub move_records: u64,
    pub replayed_positions: u64,
    pub candidate_ns: u64,
    pub facts_ns: u64,
    pub header_filter_ns: u64,
    pub move_read_ns: u64,
    pub replay_ns: u64,
    pub rank_ns: u64,
    pub scan_wall_ns: u64,
    pub wall_ns: u64,
}
/// The annotation source is attached only to complete annotation-query
/// evaluation. Ordinary metadata and material queries keep their view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AnnotationExecutionStats {
    pub column_lookups: u64,
    pub payload_bytes: u64,
    pub items: u64,
    pub variation_descriptors: u64,
    pub cache_hits: u64,
    pub replay_avoided: u64,
    pub replayed_positions: u64,
}
impl AnnotationExecutionStats {
    fn add(&self, other: Self) -> Self {
        Self {
            column_lookups: self.column_lookups + other.column_lookups,
            payload_bytes: self.payload_bytes + other.payload_bytes,
            items: self.items + other.items,
            variation_descriptors: self.variation_descriptors + other.variation_descriptors,
            cache_hits: self.cache_hits + other.cache_hits,
            replay_avoided: self.replay_avoided + other.replay_avoided,
            replayed_positions: self.replayed_positions + other.replayed_positions,
        }
    }
}
// Bounded lazy fanout: one traversal for up to sixteen compiled leaves.
// Larger valid expressions fall back to one predicate at a time.
const ANNOTATION_FANOUT: usize = 16;
type AnnotationStats = std::cell::Cell<AnnotationExecutionStats>;
struct AnnotationRecordView<'s, 'db, 'h, C: QueryCancel> {
    pinned: &'s Pinned<'db>,
    header: &'s SharedHeader<'h>,
    cancel: &'s C,
    predicates: &'s [&'s chessdb_exec::annotation::Compiled],
    cache: std::cell::Cell<Option<[chessdb::query::Truth; ANNOTATION_FANOUT]>>,
    stats: &'s AnnotationStats,
    optimize: bool,
}
impl<C: QueryCancel> chessdb::query::MetadataView for AnnotationRecordView<'_, '_, '_, C> {
    fn text(&self, f: chessdb::query::TextField) -> chessdb::query::Fact<&str> {
        self.header.text(f)
    }
    fn number(&self, f: chessdb::query::NumberField) -> chessdb::query::Fact<u32> {
        self.header.number(f)
    }
    fn rating(
        &self,
        side: chessdb::metadata::PlayerSide,
        kind: chessdb::metadata::RatingKind,
    ) -> Fact<u32> {
        self.header.rating(side, kind)
    }
    fn reported_count(
        &self,
        unit: chessdb::metadata::CountUnit,
    ) -> Fact<chessdb::metadata::ReportedCount> {
        self.header.reported_count(unit)
    }
    fn eco_code(&self) -> chessdb::query::Fact<chessdb::query::EcoCode> {
        self.header.eco_code()
    }
    fn date(&self) -> chessdb::query::Fact<chessdb::query::PartialDate> {
        self.header.date()
    }
    fn event_date(&self) -> Fact<PartialDate> {
        self.header.event_date()
    }
    fn award_method(&self) -> Fact<chessdb::metadata::AwardMethod> {
        self.header.award_method()
    }
    fn score(&self) -> chessdb::query::Fact<chessdb::query::Score> {
        self.header.score()
    }
    fn time_controls(&self) -> chessdb::query::Fact<chessdb::query::TimeControls> {
        self.header.time_controls()
    }
}
impl<C: QueryCancel> chessdb_exec::query::EvaluationView for AnnotationRecordView<'_, '_, '_, C> {
    fn annotation(
        &self,
        p: &chessdb_exec::annotation::Compiled,
        scratch: &mut String,
    ) -> chessdb::query::Result<chessdb::query::Truth> {
        use chessdb::query as q;
        use chessdb_exec::annotation::BorrowedAnnotations;
        let cancelled = || self.cancel.check().is_err();
        let cancel = q::Cancellation(Some(&cancelled));
        cancel.check()?;
        if !self.optimize || self.predicates.len() > ANNOTATION_FANOUT {
            return self.evaluate(p, scratch, cancel);
        }
        let Some(i) = self.predicates.iter().position(|a| std::ptr::eq(*a, p)) else {
            return self.evaluate(p, scratch, cancel);
        };
        if let Some(cached) = self.cache.get() {
            self.stats
                .set(self.stats.get().add(AnnotationExecutionStats {
                    cache_hits: 1,
                    ..Default::default()
                }));
            return Ok(cached[i]);
        }
        if self.predicates.len() == 1 {
            let truth = self.evaluate(p, scratch, cancel)?;
            let mut cached = [q::Truth::Unknown; ANNOTATION_FANOUT];
            cached[0] = truth;
            self.cache.set(Some(cached));
            return Ok(truth);
        }
        use chessdb::annotation::Demand;
        use chessdb_exec::annotation::Scan;
        let mut demand = Demand::default();
        let mut scans: [Option<Scan<'_>>; ANNOTATION_FANOUT] = std::array::from_fn(|i| {
            self.predicates.get(i).map(|p| {
                let d = p.demand();
                demand.text |= d.text;
                demand.symbols |= d.symbols;
                p.scan()
            })
        });
        let complete = self.visit_annotations(
            demand,
            |item| {
                for scan in scans.iter_mut().flatten() {
                    if !scan.matched() {
                        scan.observe(item, scratch, cancel)?;
                    }
                }
                Ok(())
            },
            cancel,
        )?;
        let result = scans.map(|s| s.map_or(q::Truth::Unknown, |s| s.finish(complete)));
        self.cache.set(Some(result));
        Ok(result[i])
    }
}
impl<C: QueryCancel> chessdb_exec::annotation::BorrowedAnnotations
    for AnnotationRecordView<'_, '_, '_, C>
{
    fn visit_annotations(
        &self,
        demand: chessdb::annotation::Demand,
        visit: impl FnMut(chessdb::annotation::AnnotationRef<'_>) -> chessdb::query::Result<()>,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> chessdb::query::Result<bool> {
        let (id, plies) = self.header.id_and_plies();
        self.pinned.visit_shared_annotation_items(
            id,
            plies,
            demand,
            visit,
            self.cancel,
            cancel,
            Some(self.stats),
        )
    }
}
impl Pinned<'_> {
    pub fn visit_shared_annotations(
        &self,
        id: GameId,
        demand: chessdb::annotation::Demand,
        visit: impl FnMut(chessdb::annotation::AnnotationRef<'_>) -> chessdb::query::Result<()>,
        c: &Cancel,
    ) -> Result<bool> {
        use chessdb::query as q;
        c.check()?;
        let header = self
            .tables
            .header
            .get(self.tx, &key(id))
            .map_err(io)?
            .ok_or(Error::NotFound)?;
        let (actual, plies) = compact_record::header_identity(header)?;
        if actual != id {
            return Err(bad("header ID"));
        }
        let cancelled = || c.check().is_err();
        self.visit_shared_annotation_items(
            id,
            plies,
            demand,
            visit,
            c,
            q::Cancellation(Some(&cancelled)),
            None,
        )
        .map_err(shared_query_error)
    }
    #[allow(clippy::too_many_arguments)]
    fn visit_shared_annotation_items(
        &self,
        id: GameId,
        plies: u32,
        demand: chessdb::annotation::Demand,
        mut visit: impl FnMut(chessdb::annotation::AnnotationRef<'_>) -> chessdb::query::Result<()>,
        c: &impl QueryCancel,
        cancel: chessdb::query::Cancellation<'_>,
        stats: Option<&AnnotationStats>,
    ) -> chessdb::query::Result<bool> {
        use chessdb::query as q;
        cancel.check()?;
        if let Some(s) = stats {
            s.set(s.get().add(AnnotationExecutionStats {
                column_lookups: 1,
                ..Default::default()
            }));
        }
        let Some(bytes) = self
            .tables
            .ann
            .get(self.tx, &key(id))
            .map_err(|_| q::QueryError::Backend("annotation column read"))?
        else {
            return Ok(true);
        };
        if let Some(s) = stats {
            s.set(s.get().add(AnnotationExecutionStats {
                payload_bytes: bytes.len() as u64,
                ..Default::default()
            }));
        }
        let mut lines = None;
        compact_record::visit_annotation_items(
            bytes,
            demand,
            |path| {
                if path.is_empty() {
                    return Ok(plies);
                }
                if lines.is_none() {
                    let mut all = std::collections::BTreeMap::new();
                    let mut descriptor_bytes = 0usize;
                    self.visit_borrowed_variations(id, c, |path, words| {
                        cancel.check().map_err(shared_query_error)?;
                        // Charge the path plus conservative map/node overhead.
                        descriptor_bytes = descriptor_bytes.saturating_add(path.len() * 4 + 128);
                        if all.len() >= 100_000 || descriptor_bytes > 16 * 1024 * 1024 {
                            return Err(Error::Invalid(
                                "annotation variation descriptor limit".into(),
                            ));
                        }
                        if let Some(s) = stats {
                            s.set(s.get().add(AnnotationExecutionStats {
                                variation_descriptors: 1,
                                ..Default::default()
                            }));
                        }
                        all.insert(path.to_vec(), u32::try_from(words.len() / 2).map_err(bad)?);
                        Ok(())
                    })
                    .map_err(|e| match e {
                        Error::Cancelled => q::QueryError::Cancelled,
                        Error::Invalid(_) => q::QueryError::ResourceLimit,
                        _ => q::QueryError::Undecodable("annotation variation topology"),
                    })?;
                    lines = Some(all);
                }
                lines
                    .as_ref()
                    .and_then(|all| all.get(path))
                    .copied()
                    .ok_or(q::QueryError::Undecodable("annotation variation path"))
            },
            |item| {
                if let Some(s) = stats {
                    s.set(s.get().add(AnnotationExecutionStats {
                        items: 1,
                        ..Default::default()
                    }));
                }
                visit(item)
            },
            cancel,
        )?;
        Ok(true)
    }
    fn finish_shared_record<'s>(
        &self,
        state: &'s mut chessdb_exec::query::ReplayState<'_>,
        view: &SharedHeader<'_>,
        scratch: &mut String,
        annotations: Option<&AnnotationRecordView<'_, '_, '_, impl QueryCancel>>,
    ) -> chessdb::query::Result<(chessdb::query::Truth, &'s [chessdb::query::Witness])> {
        if let Some(annotations) = annotations {
            state.finish(annotations, scratch)
        } else {
            state.finish(view, scratch)
        }
    }
    pub(crate) fn visit_shared_headers<V: chessdb::header::Visitor>(
        &self,
        ids: &[GameId],
        fields: &[chessdb::query::Field],
        cancel: &Cancel,
        visitor: &mut V,
    ) -> std::result::Result<(), chessdb::read::VisitError<Error, V::Error>> {
        use chessdb::query::{Expr, Field, MetadataAtom, Query, RecordAtom};
        use chessdb::read::VisitError;
        let query = Query::new(if fields.is_empty() {
            Expr::True
        } else {
            Expr::All(
                fields
                    .iter()
                    .map(|f: &Field| Expr::atom(RecordAtom::Metadata(MetadataAtom::Present(*f))))
                    .collect(),
            )
        });
        let numeric = shared_numeric_header(&query);
        let attrs = shared_needs_attributes(&query, self.uncertain_text);
        let full_attrs = shared_needs_full_attributes(&query);
        for &id in ids {
            cancel.check().map_err(VisitError::Driver)?;
            let bytes = self
                .tables
                .header
                .get(self.tx, &key(id))
                .map_err(io)
                .map_err(VisitError::Driver)?
                .ok_or(VisitError::Driver(Error::NotFound))?;
            let view = self
                .shared_header(id, bytes, numeric, attrs, full_attrs)
                .map_err(VisitError::Driver)?;
            visitor
                .header(id, chessdb::header::Projection::new(fields, &view))
                .map_err(VisitError::Visitor)?;
        }
        Ok(())
    }
    fn shared_header<'a>(
        &self,
        id: GameId,
        bytes: &'a [u8],
        numeric: bool,
        attrs: bool,
        full_attrs: bool,
    ) -> Result<SharedHeader<'a>> {
        let a = if full_attrs {
            self.tables.attributes(self.tx, id)?
        } else if attrs {
            self.tables.indexed_attributes(self.tx, id)?
        } else {
            None
        };
        let view = if numeric {
            SharedHeader::Numeric(compact_record::opening_projection(bytes)?, a)
        } else {
            SharedHeader::Full(self.tables.decode_header(self.tx, bytes)?, a)
        };
        if view.id_and_plies().0 != id {
            return Err(bad("shared header identity"));
        }
        Ok(view)
    }
    pub(crate) fn borrowed_mainline(&self, id: GameId) -> Result<(Start, &[u8])> {
        let bytes = self
            .tables
            .header
            .get(self.tx, &key(id))
            .map_err(io)?
            .ok_or(Error::NotFound)?;
        let (actual, plies) = compact_record::header_identity(bytes)?;
        if actual != id {
            return Err(bad("header ID"));
        }
        self.tables.borrowed_moves(self.tx, id, plies)
    }
    pub(crate) fn visit_borrowed_variations<'a>(
        &'a self,
        id: GameId,
        c: &impl QueryCancel,
        mut visit: impl FnMut(&[u32], &'a [u8]) -> Result<()>,
    ) -> Result<()> {
        use chessdb::read::VisitError;
        self.visit_borrowed_variations_typed(id, c, |path, words| {
            visit(path, words).map_err(VisitError::Visitor)
        })
        .map_err(|e| match e {
            VisitError::Request(e) | VisitError::Driver(e) | VisitError::Visitor(e) => e,
        })
    }
    pub(crate) fn visit_borrowed_variations_typed<'a, V>(
        &'a self,
        id: GameId,
        c: &impl QueryCancel,
        visit: impl FnMut(
            &[u32],
            &'a [u8],
        ) -> std::result::Result<(), chessdb::read::VisitError<Error, V>>,
    ) -> std::result::Result<(), chessdb::read::VisitError<Error, V>> {
        c.check().map_err(chessdb::read::VisitError::Driver)?;
        let header = self
            .tables
            .header
            .get(self.tx, &key(id))
            .map_err(|e| chessdb::read::VisitError::Driver(io(e)))?
            .ok_or(chessdb::read::VisitError::Driver(Error::NotFound))?;
        let (actual, plies) =
            compact_record::header_identity(header).map_err(chessdb::read::VisitError::Driver)?;
        if actual != id {
            return Err(chessdb::read::VisitError::Driver(bad("header ID")));
        }
        if let Some(bytes) = self
            .tables
            .variations
            .get(self.tx, &key(id))
            .map_err(|e| chessdb::read::VisitError::Driver(io(e)))?
        {
            compact_record::visit_variations(bytes, plies as usize, c, visit)?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn games(&self, c: &Cancel) -> Result<Vec<Game>> {
        self.tables
            .ids(self.tx)?
            .into_iter()
            .map(|id| self.game(id, c))
            .collect()
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn candidates(
        &self,
        q: &Query,
        c: &Cancel,
    ) -> Result<Option<std::collections::BTreeSet<GameId>>> {
        if !self.coverage.metadata {
            return Ok(None);
        }
        use std::ops::Bound;
        crate::metadata_index::candidates_from(
            &mut |lo, hi| {
                let mut out = Vec::new();
                for row in self
                    .tables
                    .secondary
                    .range(self.tx, &(Bound::Included(lo), Bound::Excluded(hi)))?
                {
                    c.check()?;
                    let (k, _) = row?;
                    out.push(crate::metadata_index::key_id(k)?);
                }
                Ok(out)
            },
            &q.filter,
        )
        .map_err(io)
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn scan_ids(
        &self,
        q: &Query,
        allowed: Option<&std::collections::BTreeSet<GameId>>,
    ) -> Result<Vec<GameId>> {
        if self.coverage.exact_positions
            && matches!(
                q.position.as_ref().map(|p| &p.position),
                Some(Position::Exact(_))
            )
        {
            return Ok(vec![]);
        }
        match allowed {
            Some(a) => Ok(a.iter().copied().collect()),
            None => self.tables.ids(self.tx),
        }
    }
    // Exact postings retain priority for broad reference queries; small
    // metadata intersections can avoid decoding an enormous posting list.
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn use_borrowed_opening(
        &self,
        q: &Query,
        allowed: Option<&std::collections::BTreeSet<GameId>>,
    ) -> Result<bool> {
        let mainline_exact = matches!(
            q.position.as_ref(),
            Some(PositionQuery {
                position: Position::Exact(_),
                scope: Scope::Mainline,
                ..
            })
        );
        if !mainline_exact {
            return Ok(false);
        }
        if !self.coverage.exact_positions {
            return Ok(true);
        }
        let Some(ids) = allowed else {
            return Ok(false);
        };
        if ids.is_empty() {
            return Ok(true);
        }
        let Some(PositionQuery {
            position: Position::Exact(start),
            occurrences: Occurrences::FirstPerGame,
            ..
        }) = &q.position
        else {
            return Ok(false);
        };
        // The measured replay win is strongest at the standard initial
        // board. Deeper and repeated-position queries can require a full
        // game replay per metadata candidate even when postings are tiny.
        // Preserve the indexed strategy there, pending a richer cost model.
        if !MainlineExact::new(start)?.is_standard_start() {
            return Ok(false);
        }
        let count = mutable::position_game_count_hint(
            &Lmdb {
                table: self.tables.index,
                tx: self.tx,
            },
            start,
        )?;
        Ok(count.is_some_and(|n| (ids.len() as u64).saturating_mul(64) <= n))
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn borrowed_opening(
        &self,
        q: &Query,
        allowed: Option<&std::collections::BTreeSet<GameId>>,
        c: &Cancel,
    ) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        let Some(PositionQuery {
            position: Position::Exact(start),
            occurrences,
            ..
        }) = &q.position
        else {
            return Err(Error::Invalid("exact opening query".into()));
        };
        let exact = MainlineExact::new(start)?;
        let filter = OpeningFilter::compile(&q.filter);
        let mut stats = BTreeMap::new();
        let mut visit = |id: GameId, bytes: &[u8]| -> Result<()> {
            c.check()?;
            let p = compact_record::opening_projection(bytes)?;
            if p.id != id {
                return Err(bad("header ID"));
            }
            if !filter.matches(&p, &mut |n| self.tables.borrowed_name(self.tx, n))? {
                return Ok(());
            }
            let (start, words) = self.tables.borrowed_moves(self.tx, id, p.plies)?;
            exact.visit_next(&start, words, *occurrences, c, |next| {
                plybyte_index::accumulate_numeric(
                    &mut stats,
                    next,
                    p.result,
                    p.ratings.map(crate::legacy_header::known_rating),
                );
                Ok(())
            })
        };
        if let Some(ids) = allowed {
            for &id in ids {
                c.check()?;
                let bytes = self
                    .tables
                    .header
                    .get(self.tx, &key(id))
                    .map_err(io)?
                    .ok_or(Error::NotFound)?;
                visit(id, bytes)?;
            }
        } else {
            for row in self.tables.header.iter(self.tx).map_err(io)? {
                c.check()?;
                let (k, b) = row.map_err(io)?;
                let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
                visit(id, b)?;
            }
        }
        c.check()?;
        Ok(stats)
    }
    /// Explain the existing exact path without changing its execution.
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn explain_query(&self, q: &Query, c: &Cancel) -> Result<serde_json::Value> {
        c.check()?;
        let timer = Instant::now();
        let allowed = self.candidates(q, c)?;
        let exact = self.coverage.exact_positions
            && matches!(
                q.position.as_ref().map(|p| &p.position),
                Some(Position::Exact(_))
            );
        let opening_cached = opening_cache::cached(self.tables, self.tx, self.sid, q, c)?.is_some();
        let cached = self.coverage.exact_positions
            && mutable::has_cached_aggregate(
                &Lmdb {
                    table: self.tables.index,
                    tx: self.tx,
                },
                q,
            )?;
        Ok(serde_json::json!({
            "strategy":if exact{"exact-postings"}else{"metadata-or-replay"},
            "exact_postings":exact,
            "page_strategy":if q.sort != Sort::Id {"full-sorted-result"} else if self.use_ordered_scan_page(q) {"ordered-scan-page"} else {"exact-posting-page"},
            "metadata_candidates":allowed.as_ref().map(|v|v.len()),
            "cached_aggregate":cached||opening_cached,
            "aggregate_strategy":if opening_cached{"opening-cache"}else if cached{"cached-exact"}else if self.use_borrowed_opening(q,allowed.as_ref())?{"borrowed-mainline-aggregate"}else if exact{"exact-postings"}else{"metadata-or-replay"},
            "independent_opening_cache":opening_cached,
            "planning_ns":timer.elapsed().as_nanos() as u64
        }))
    }
    #[cfg(test)]
    pub fn query(&self, q: &Query, c: &Cancel) -> Result<Vec<Row>> {
        let allowed = self.candidates(q, c)?;
        let ids = self.scan_ids(q, allowed.as_ref())?;
        if !self.coverage.exact_positions {
            return mutable::scan_query(self, q, ids, c);
        }
        mutable::query(
            &Lmdb {
                table: self.tables.index,
                tx: self.tx,
            },
            self,
            q,
            ids,
            allowed.as_ref(),
            c,
        )
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn use_ordered_scan_page(&self, q: &Query) -> bool {
        !self.coverage.exact_positions
            || (q.sort == Sort::Id
                && !matches!(
                    q.position.as_ref().map(|p| &p.position),
                    Some(Position::Exact(_))
                ))
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn page(&self, q: &Query, p: &PageRequest, c: &Cancel) -> Result<Page> {
        let allowed = self.candidates(q, c)?;
        // Exact postings are useful only for an exact-position predicate.
        // For metadata and partial-position ID pages, the existing ordered
        // scanner stops after the lookahead match unless a count is requested.
        // Both scan and previous materialization fallback use the same
        // query-bound offset cursor encoding; no format/API change.
        if self.use_ordered_scan_page(q) && q.sort == Sort::Id && !p.exact_total {
            if let Some(allowed) = &allowed {
                return mutable::scan_page_fallible(self, q, p, allowed.iter().copied().map(Ok), c);
            }
            // Iterate the primary key cursor lazily. In particular, the
            // unfiltered first page must not enumerate every game ID.
            let ids = self.tables.header.iter(self.tx).map_err(io)?.map(|row| {
                let (k, _) = row.map_err(io)?;
                Ok(GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)))
            });
            return mutable::scan_page_fallible(self, q, p, ids, c);
        }
        let ids = self.scan_ids(q, allowed.as_ref())?;
        if self.use_ordered_scan_page(q) {
            return mutable::scan_page(self, q, p, ids, c);
        }
        mutable::page_bits(
            &Lmdb {
                table: self.tables.index,
                tx: self.tx,
            },
            self,
            q,
            p,
            ids,
            allowed.as_ref(),
            mutable::DEFAULT_BITS,
            c,
        )
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn aggregate(
        &self,
        q: &Query,
        c: &Cancel,
    ) -> Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        if let Some(v) = opening_cache::cached(self.tables, self.tx, self.sid, q, c)? {
            return Ok(v);
        }
        let allowed = self.candidates(q, c)?;
        if self.use_borrowed_opening(q, allowed.as_ref())? {
            return self.borrowed_opening(q, allowed.as_ref(), c);
        }
        let ids = self.scan_ids(q, allowed.as_ref())?;
        if !self.coverage.exact_positions {
            return mutable::scan_aggregate(self, q, ids, c);
        }
        mutable::aggregate(
            &Lmdb {
                table: self.tables.index,
                tx: self.tx,
            },
            self,
            q,
            ids,
            allowed.as_ref(),
            c,
        )
    }
    /// Experimental native fragment path. Existing exact paths are untouched.
    /// This fixture source explicitly contains live games only. Other record
    /// kinds and native-only metadata require the typed record-aware importer.
    /// Convenience route for ordinary game records, same matcher and native snapshot.
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    pub fn fragment_visit(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        endings: &[plybyte_index::advanced::records::Ending],
        occurrences: Occurrences,
        prune: bool,
        c: &Cancel,
        visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        let metadata = CompiledMetadata::new(plybyte_index::advanced::records::Criteria {
            endings: endings.to_vec(),
            ..Default::default()
        })?;
        self.fragment_visit_scoped(fragment, filter, &metadata, occurrences, prune, c, visit)
    }
    pub fn playable_record(&self, id: GameId, c: &Cancel) -> Result<PlayableRecord> {
        let game = self.game(id, c)?;
        let attributes = match self.tables.attributes(self.tx, id)? {
            Some(a) => a.into_logical()?,
            None => RecordAttributes::authored(&game)?,
        };
        Ok(PlayableRecord { game, attributes })
    }
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    pub fn fragment_visit_scoped(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        metadata: &CompiledMetadata,
        occurrences: Occurrences,
        prune: bool,
        c: &Cancel,
        visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        self.fragment_visit_range(
            fragment,
            filter,
            metadata,
            occurrences,
            prune,
            None,
            c,
            visit,
        )
    }
    /// ID range is inclusive; used to partition one sealed generation.
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    pub fn fragment_visit_range(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        metadata: &CompiledMetadata,
        occurrences: Occurrences,
        prune: bool,
        range: Option<(GameId, GameId)>,
        c: &Cancel,
        visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        self.fragment_visit_range_profiled(
            fragment,
            filter,
            metadata,
            occurrences,
            prune,
            range,
            c,
            false,
            None,
            visit,
        )
    }
    /// Diagnostic stage timers deliberately opt-in; do not compare profiled
    /// wall time to uninstrumented production latency.
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    pub fn fragment_visit_range_profiled(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        metadata: &CompiledMetadata,
        occurrences: Occurrences,
        prune: bool,
        range: Option<(GameId, GameId)>,
        c: &Cancel,
        profile: bool,
        prefix_plies: Option<usize>,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        self.fragment_execute(
            fragment,
            filter,
            metadata,
            occurrences,
            Some(prune),
            range,
            c,
            profile,
            prefix_plies,
            false,
            |id, hits| {
                visit(id, hits)?;
                Ok(true)
            },
        )
    }
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn fragment_visit_auto(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        metadata: &CompiledMetadata,
        occurrences: Occurrences,
        range: Option<(GameId, GameId)>,
        c: &Cancel,
        profile: bool,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        self.fragment_execute(
            fragment,
            filter,
            metadata,
            occurrences,
            None,
            range,
            c,
            profile,
            None,
            true,
            |id, hits| {
                visit(id, hits)?;
                Ok(true)
            },
        )
    }
    #[cfg(feature = "research")]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fragment_visit_auto_until(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        metadata: &CompiledMetadata,
        occurrences: Occurrences,
        range: Option<(GameId, GameId)>,
        c: &Cancel,
        profile: bool,
        sample_plan: bool,
        visit: impl FnMut(GameId, Vec<Hit>) -> Result<bool>,
    ) -> Result<FragmentDiagnostics> {
        self.fragment_execute(
            fragment,
            filter,
            metadata,
            occurrences,
            None,
            range,
            c,
            profile,
            None,
            sample_plan,
            visit,
        )
    }
    /// Exact negative eligibility proof for a sealed game-only database.
    /// Parallel clients may avoid starting workers when no record can
    /// satisfy the requested scope. Other scopes always use normal search.
    #[cfg(test)]
    pub fn fragment_scope_empty(&self, metadata: &CompiledMetadata, c: &Cancel) -> Result<bool> {
        use plybyte_index::advanced::records::RecordSource;
        c.check()?;
        self.validate_metadata(metadata.criteria())?;
        Ok(!metadata.scope().accepts(RecordKind::Game)
            && self.tables.facts.stat(self.tx).map_err(io)?.entries == 0)
    }
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    fn fragment_execute(
        &self,
        fragment: &CompiledFragment,
        filter: &Filter,
        metadata: &CompiledMetadata,
        occurrences: Occurrences,
        prune: Option<bool>,
        range: Option<(GameId, GameId)>,
        c: &Cancel,
        profile: bool,
        prefix_plies: Option<usize>,
        sample_plan: bool,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<bool>,
    ) -> Result<FragmentDiagnostics> {
        if range.is_some_and(|(a, b)| a > b) {
            return Err(Error::Invalid("invalid id range".into()));
        }
        if prune == Some(true) && !self.summaries.enabled() {
            return Err(Error::Unsupported("fragment summaries not built"));
        }
        use plybyte_index::advanced::records::RecordSource;
        self.validate_metadata(metadata.criteria())?;
        let has_facts = self.tables.facts.stat(self.tx).map_err(io)?.entries != 0;
        // The legacy game-only benchmark has no explicit fact rows. Avoid
        // a per-game lookup in that case. For the scoped path, facts must
        // be checked against the exact typed predicate, not guessed.
        let scope = metadata.scope();
        if !has_facts && !scope.accepts(RecordKind::Game) {
            c.check()?;
            return Ok(FragmentDiagnostics::default());
        }
        let q = Query {
            filter: filter.clone(),
            position: None,
            sort: Sort::Id,
        };
        let planning = profile.then(Instant::now);
        let allowed = self.candidates(&q, c)?;
        let live = self.tables.header.stat(self.tx).map_err(io)?.entries;
        let selective = allowed
            .as_ref()
            .is_some_and(|ids| ids.len() <= 1024 || ids.len().saturating_mul(16) <= live);
        // Terminal classification is cheap and decisive even for short windows.
        // Metadata-first selective scans avoid per-candidate summary seeks.
        let automatic = prune.is_none();
        let mut prune = prune.unwrap_or_else(|| {
            self.summaries.enabled()
                && (metadata.needs_ending()
                    || (!selective
                        && !fragment.prefers_direct_replay()
                        && !fragment.prefers_initial_first(occurrences)))
        });
        // The sample only chooses an exact execution path; it never
        // rejects records. Count-free pages skip the sample so a cheap
        // page does not pay more planning than it needs. Avoid sampling
        // unrelated records for metadata-restricted or partitioned scans.
        let mut planner_sampled = 0u64;
        let mut planner_possible = 0u64;
        if automatic
            && sample_plan
            && prune
            && range.is_none()
            && allowed.is_none()
            && matches!(filter, Filter::All)
            && !metadata.needs_header_facts()
            && !metadata.needs_ending()
            && live >= 4096
            && fragment.short_first_window(occurrences)
        {
            for row in self.tables.summary.iter(self.tx).map_err(io)?.take(64) {
                c.check()?;
                let (_, bytes) = row.map_err(io)?;
                planner_sampled += 1;
                if self.summaries.may_match(bytes, fragment)? {
                    planner_possible += 1;
                }
            }
            if planner_sampled == 64 && planner_possible >= 56 {
                prune = false;
            }
        }
        let mut d = FragmentDiagnostics {
            planner_sampled,
            planner_possible,
            direct_ranges: u64::from(!prune),
            summary_ranges: u64::from(prune),
            metadata_ranges: u64::from(allowed.is_some()),
            terminal_ranges: u64::from(
                prune
                    && metadata.needs_ending()
                    && self.summaries == SummaryMode::SparseEarlyTerminal,
            ),
            temporal_ranges: u64::from(fragment.is_temporal()),
            planning_ns: planning.map_or(0, |t| t.elapsed().as_nanos() as u64),
            ..Default::default()
        };
        let stop = std::cell::Cell::new(false);
        let mut visit = |id, hits| {
            if !visit(id, hits)? {
                stop.set(true);
            }
            Ok(())
        };
        let borrowed = |id,
                        plies,
                        d: &mut FragmentDiagnostics,
                        visit: &mut dyn FnMut(GameId, Vec<Hit>) -> Result<()>|
         -> Result<()> {
            let t = profile.then(Instant::now);
            let (start, words) = self.tables.borrowed_moves(self.tx, id, plies)?;
            let variation = if fragment.scope() == Scope::AllVariations {
                self.tables.variations.get(self.tx, &key(id)).map_err(io)?
            } else {
                None
            };
            let line = if let Some(v) = variation {
                let mut line = compact_record::line(words);
                compact_record::apply_variations(&mut line, v)?;
                d.branched_replays += 1;
                Some(line)
            } else {
                if fragment.scope() == Scope::AllVariations {
                    d.branchless_replays += 1;
                }
                None
            };
            d.bodies += 1;
            if let Some(t) = t {
                d.body_ns += t.elapsed().as_nanos() as u64;
            }
            let t = profile.then(Instant::now);
            let mut hits = vec![];
            let mut emit = |h| {
                hits.push(h);
                Ok(())
            };
            if let Some(line) = line.as_ref() {
                fragment.visit_validated_line_hits(
                    (id, &start, line),
                    occurrences,
                    c,
                    &mut d.work,
                    &mut emit,
                )?;
            } else {
                fragment.visit_validated_branchless_bytes(
                    (id, &start, words),
                    occurrences,
                    c,
                    &mut d.work,
                    &mut emit,
                )?;
            }
            if let Some(t) = t {
                d.replay_ns += t.elapsed().as_nanos() as u64;
            }
            if !hits.is_empty() {
                let t = profile.then(Instant::now);
                d.matches += 1;
                visit(id, hits)?;
                if let Some(t) = t {
                    d.result_ns += t.elapsed().as_nanos() as u64;
                }
            }
            Ok(())
        };
        let mut run = |id,
                       header: Option<&[u8]>,
                       summary: Option<&[u8]>,
                       cursor_ns: u64|
         -> Result<()> {
            c.check()?;
            d.candidates += 1;
            let mut ending_proved = false;
            if let Some(bytes) = summary {
                d.summaries += 1;
                d.summary_get_ns += cursor_ns;
                let t = profile.then(Instant::now);
                if metadata.needs_ending() {
                    if let Some(e) = self.summaries.terminal(bytes)? {
                        if !metadata.accepts_ending(e) {
                            if let Some(t) = t {
                                d.summary_filter_ns += t.elapsed().as_nanos() as u64;
                            }
                            return Ok(());
                        }
                        ending_proved = true;
                    }
                }

                let possible = self.summaries.may_match(bytes, fragment)?;
                if let Some(t) = t {
                    d.summary_filter_ns += t.elapsed().as_nanos() as u64;
                }
                if !possible {
                    return Ok(());
                }
            }
            // For game-only, scope-only requests the header cursor already
            // proves record identity. Read the fixed ID and ply count only;
            // no entity strings or metadata are constructed. Other filters
            // retain the complete typed header decoder.
            if matches!(filter, Filter::All)
                && !metadata.needs_header_facts()
                && (!prune || summary.is_some())
                && prefix_plies.is_none()
                && (!metadata.needs_ending() || ending_proved)
            {
                if let Some(bytes) = header {
                    let t = profile.then(Instant::now);
                    if has_facts && !scope.accepts(self.tables.record_kind(self.tx, id)?) {
                        return Ok(());
                    }
                    let (header_id, plies) = compact_record::header_identity(bytes)?;
                    if header_id != id {
                        return Err(bad("header identity"));
                    }
                    d.header_projections += 1;
                    if let Some(t) = t {
                        d.header_ns += t.elapsed().as_nanos() as u64;
                    }
                    return borrowed(id, plies, &mut d, &mut visit);
                }
            }
            let t = profile.then(Instant::now);
            let h = if let Some(bytes) = header {
                let h = self.tables.decode_header(self.tx, bytes)?;
                if h.id != id {
                    return Err(bad("header ID"));
                }
                h
            } else {
                self.header(id)?
            };
            d.headers += 1;
            if !plybyte_index::header_matches(&h, filter) {
                return Ok(());
            }
            // Authored records (no explicit native facts) are known Games.
            let explicit = if has_facts {
                self.tables.attributes(self.tx, id)?
            } else {
                None
            };
            if !scope.accepts(explicit.as_ref().map_or(RecordKind::Game, |a| a.kind())) {
                return Ok(());
            }
            if let Some(a) = explicit {
                if metadata.needs_header_facts() && !metadata.header_matches(&a.facts(h.clone())?) {
                    return Ok(());
                }
            } else if metadata.needs_header_facts() {
                // Authored native metadata fields not supplied are unknown.
                // Header facts remain available, without loading the body.
                let facts = RecordFacts {
                    kind: RecordKind::Game,
                    header: h.clone(),
                    names: Default::default(),
                    annotator: None,
                    source: None,
                    eco: None,
                    chess960: self
                        .tables
                        .borrowed_moves(self.tx, id, h.mainline_plies)?
                        .0
                        .board()?
                        .is_chess960(),
                    moves: None,
                    round: None,
                    subround: None,
                    time_control: None,
                    time_control_flags: None,
                };
                if !metadata.header_matches(&facts) {
                    return Ok(());
                }
            }
            if let Some(t) = t {
                d.header_ns += t.elapsed().as_nanos() as u64;
            }
            if prune && summary.is_none() {
                let t = profile.then(Instant::now);
                let bytes = self
                    .tables
                    .summary
                    .get(self.tx, &key(id))
                    .map_err(io)?
                    .ok_or_else(|| bad("missing fragment summary"))?;
                d.summaries += 1;
                if let Some(t) = t {
                    d.summary_get_ns += t.elapsed().as_nanos() as u64;
                }
                let t = profile.then(Instant::now);
                if metadata.needs_ending() {
                    if let Some(e) = self.summaries.terminal(bytes)? {
                        if !metadata.accepts_ending(e) {
                            return Ok(());
                        }
                        ending_proved = true;
                    }
                }
                let possible = self.summaries.may_match(bytes, fragment)?;
                if let Some(t) = t {
                    d.summary_filter_ns += t.elapsed().as_nanos() as u64;
                }
                if !possible {
                    return Ok(());
                }
            }
            if let Some(plies) = prefix_plies {
                if occurrences == Occurrences::FirstPerGame
                    && (!metadata.needs_ending() || ending_proved)
                {
                    let t = profile.then(Instant::now);
                    let proof = self.tables.fragment_prefix(self.tx, &h, plies)?.first_hit(
                        id,
                        fragment,
                        c,
                        &mut d.work,
                    )?;
                    if let Some(t) = t {
                        d.prefix_ns += t.elapsed().as_nanos() as u64;
                    }
                    match proof {
                        PrefixFirst::Hit(hit) => {
                            d.prefix_matches += 1;
                            d.matches += 1;
                            let t = profile.then(Instant::now);
                            visit(id, vec![hit])?;
                            if let Some(t) = t {
                                d.result_ns += t.elapsed().as_nanos() as u64;
                            }
                            return Ok(());
                        }
                        PrefixFirst::NoMatch => {
                            d.prefix_rejections += 1;
                            return Ok(());
                        }
                        PrefixFirst::Unresolved => {}
                    }
                }
            }
            // The canonical moves2 stream can be replayed directly.
            // Endings require current checker state; keep their original
            // checked route until the separate terminal projection is selected.
            if !metadata.needs_ending() || ending_proved {
                return borrowed(id, h.mainline_plies, &mut d, &mut visit);
            }
            let t = profile.then(Instant::now);
            let g = if fragment.scope() == Scope::Mainline {
                self.tables.mainline(self.tx, h)?
            } else {
                self.tables.game_moves(self.tx, h)?
            };
            d.bodies += 1;
            if let Some(t) = t {
                d.body_ns += t.elapsed().as_nanos() as u64;
            }
            let t = profile.then(Instant::now);
            let mut hits = Vec::new();
            fragment.visit_hits(&g, occurrences, c, &mut d.work, |h| {
                hits.push(h);
                Ok(())
            })?;
            let matched = !hits.is_empty() && (ending_proved || metadata.ending_matches(&g, c)?);
            if let Some(t) = t {
                d.replay_ns += t.elapsed().as_nanos() as u64;
            }
            if matched {
                let t = profile.then(Instant::now);
                d.matches += 1;
                visit(id, hits)?;
                if let Some(t) = t {
                    d.result_ns += t.elapsed().as_nanos() as u64;
                }
            }
            Ok(())
        };
        if let Some(ids) = allowed {
            if let Some((lo, hi)) = range {
                for &id in ids.range(lo..=hi) {
                    run(id, None, None, 0)?;
                    if stop.get() {
                        break;
                    }
                }
            } else {
                for id in ids {
                    run(id, None, None, 0)?;
                    if stop.get() {
                        break;
                    }
                }
            }
        } else {
            // Merge the header and summary cursors in the same read transaction.
            // Validate one-to-one ID coverage instead of assuming that counts
            // alone prove coverage. No header decode for rejected candidates.
            macro_rules! scan {
                ($headers:expr,$summaries:expr) => {{
                    let headers = $headers;
                    if prune {
                        let mut summaries = $summaries;
                        for row in headers {
                            c.check()?;
                            let (k, h) = row.map_err(io)?;
                            let t = profile.then(Instant::now);
                            let (sk, v) = summaries
                                .next()
                                .transpose()
                                .map_err(io)?
                                .ok_or_else(|| bad("missing summary cursor row"))?;
                            let elapsed = t.map_or(0, |t| t.elapsed().as_nanos() as u64);
                            if k != sk {
                                return Err(bad("summary cursor ID coverage"));
                            }
                            run(
                                GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)),
                                Some(h),
                                Some(v),
                                elapsed,
                            )?;
                            if stop.get() {
                                break;
                            }
                        }
                        if !stop.get() && summaries.next().transpose().map_err(io)?.is_some() {
                            return Err(bad("orphan summary cursor row"));
                        }
                    } else {
                        for row in headers {
                            let (k, h) = row.map_err(io)?;
                            run(
                                GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)),
                                Some(h),
                                None,
                                0,
                            )?;
                            if stop.get() {
                                break;
                            }
                        }
                    }
                }};
            }
            if let Some((lo, hi)) = range {
                use std::ops::Bound;
                let lo = key(lo);
                let hi = key(hi);
                let bounds = (
                    Bound::Included(lo.as_slice()),
                    Bound::Included(hi.as_slice()),
                );
                scan!(
                    self.tables.header.range(self.tx, &bounds).map_err(io)?,
                    self.tables.summary.range(self.tx, &bounds).map_err(io)?
                );
            } else {
                scan!(
                    self.tables.header.iter(self.tx).map_err(io)?,
                    self.tables.summary.iter(self.tx).map_err(io)?
                );
            }
        }
        c.check()?;
        Ok(d)
    }
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn pattern_visit_auto(
        &self,
        q: &Pattern,
        scope: Scope,
        occurrences: Occurrences,
        range: (GameId, GameId),
        profile: bool,
        c: &Cancel,
        visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        q.validate()?;
        let prune = self.summaries.enabled()
            && !(scope == Scope::Mainline
                && occurrences == Occurrences::FirstPerGame
                && q.matches_standard_start()?);
        self.pattern_visit_range(q, scope, occurrences, prune, range, profile, c, visit)
    }
    /// Native material/pawn extension benchmark. Uses the same authoritative
    /// tables and shared exact Pattern matcher; no alternate game store.
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn pattern_visit_range(
        &self,
        q: &Pattern,
        scope: Scope,
        occurrences: Occurrences,
        prune: bool,
        range: (GameId, GameId),
        profile: bool,
        c: &Cancel,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<()>,
    ) -> Result<FragmentDiagnostics> {
        use std::ops::Bound;
        q.validate()?;
        c.check()?;
        if range.0 > range.1 || prune && !self.summaries.enabled() {
            return Err(Error::Invalid("pattern range/profile".into()));
        }
        let lo = key(range.0);
        let hi = key(range.1);
        let bounds = (
            Bound::Included(lo.as_slice()),
            Bound::Included(hi.as_slice()),
        );
        let mut summaries = if prune {
            Some(self.tables.summary.range(self.tx, &bounds).map_err(io)?)
        } else {
            None
        };
        let mut d = FragmentDiagnostics {
            pattern_ranges: 1,
            direct_ranges: u64::from(!prune),
            summary_ranges: u64::from(prune),
            ..Default::default()
        };
        let has_facts = self.tables.facts.stat(self.tx).map_err(io)?.entries != 0;
        for row in self.tables.header.range(self.tx, &bounds).map_err(io)? {
            c.check()?;
            let (k, h) = row.map_err(io)?;
            let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
            d.candidates += 1;
            if let Some(rows) = &mut summaries {
                let t = profile.then(Instant::now);
                let (sk, v) = rows
                    .next()
                    .transpose()
                    .map_err(io)?
                    .ok_or_else(|| bad("missing pattern summary"))?;
                if sk != k {
                    return Err(bad("pattern summary coverage"));
                }
                if let Some(t) = t {
                    d.summary_get_ns += t.elapsed().as_nanos() as u64;
                }
                d.summaries += 1;
                let t = profile.then(Instant::now);
                let possible = self.summaries.may_match_pattern(v, q)?;
                if let Some(t) = t {
                    d.summary_filter_ns += t.elapsed().as_nanos() as u64;
                }
                if !possible {
                    continue;
                }
            }
            let t = profile.then(Instant::now);
            if has_facts && self.tables.record_kind(self.tx, id)? != RecordKind::Game {
                continue;
            }
            let mut hits = vec![];
            if scope == Scope::Mainline {
                let (header_id, plies) = compact_record::header_identity(h)?;
                if header_id != id {
                    return Err(bad("header ID"));
                }
                d.header_projections += 1;
                if let Some(t) = t {
                    d.header_ns += t.elapsed().as_nanos() as u64;
                }
                let t = profile.then(Instant::now);
                let (start, words) = self.tables.borrowed_moves(self.tx, id, plies)?;
                d.bodies += 1;
                if let Some(t) = t {
                    d.body_ns += t.elapsed().as_nanos() as u64;
                }
                let t = profile.then(Instant::now);
                q.visit_mainline_bytes((id, &start, words), occurrences, c, &mut d.work, |h| {
                    hits.push(h);
                    Ok(())
                })?;
                if let Some(t) = t {
                    d.replay_ns += t.elapsed().as_nanos() as u64;
                }
            } else {
                let header = self.tables.decode_header(self.tx, h)?;
                if header.id != id {
                    return Err(bad("header ID"));
                }
                d.headers += 1;
                if let Some(t) = t {
                    d.header_ns += t.elapsed().as_nanos() as u64;
                }
                let t = profile.then(Instant::now);
                let g = self.tables.game_moves(self.tx, header)?;
                d.bodies += 1;
                if let Some(t) = t {
                    d.body_ns += t.elapsed().as_nanos() as u64;
                }
                let t = profile.then(Instant::now);
                q.visit_hits(&g, scope, occurrences, c, &mut d.work, |h| {
                    hits.push(h);
                    Ok(())
                })?;
                if let Some(t) = t {
                    d.replay_ns += t.elapsed().as_nanos() as u64;
                }
            }
            if !hits.is_empty() {
                let t = profile.then(Instant::now);
                d.matches += 1;
                visit(id, hits)?;
                if let Some(t) = t {
                    d.result_ns += t.elapsed().as_nanos() as u64;
                }
            }
        }
        if let Some(mut rows) = summaries {
            if rows.next().transpose().map_err(io)?.is_some() {
                return Err(bad("orphan pattern summary"));
            }
        }
        c.check()?;
        Ok(d)
    }
    pub(crate) fn format_revision(&self) -> Result<u32> {
        let state = self
            .tables
            .meta
            .get(self.tx, b"state")
            .map_err(io)?
            .ok_or_else(|| bad("missing state"))?;
        if state.starts_with(SCHEMA) {
            Ok(FORMAT_REVISION)
        } else {
            Err(Error::Unsupported(
                "unsupported database format; expected PlyByte 0.3.0 (PBYTE030)",
            ))
        }
    }
    pub(crate) fn index_version(&self) -> Result<u16> {
        let raw = self
            .tables
            .meta
            .get(self.tx, PROFILE_DESCRIPTOR_KEY)
            .map_err(io)?
            .ok_or(Error::Unsupported(
                "missing PlyByte 0.3.0 format descriptor",
            ))?;
        decode_profile_descriptor(raw)?;
        Ok(INDEX_VERSION)
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn indexes(&self) -> IndexOptions {
        self.coverage
    }
    pub fn profile(&self) -> Result<ProfileOptions> {
        Ok(self
            .tables
            .profile_descriptor(self.tx, self.sid)?
            .unwrap_or(ProfileOptions::COMPACT))
    }
    pub fn extended_occurrence_positions(&self) -> Result<u64> {
        occurrence_index::selected_count(self.tables, self.tx, self.sid)
    }
    pub fn extended_covers_position(&self, target: &chessdb::query::ExactPosition) -> Result<bool> {
        occurrence_index::covers_key(self.tables, self.tx, self.sid, target)
    }
    pub fn opening_cache_count(&self) -> Result<usize> {
        opening_cache::count(self.tables, self.tx, self.sid)
    }
    pub fn count(&self) -> Result<u64> {
        if let Some(&count) = self.count_cache.get() {
            return Ok(count);
        }
        let count = self.tables.header.stat(self.tx).map_err(io)?.entries as u64;
        if count >= self.next_id {
            return Err(bad("native header count exceeds ID high water"));
        }
        let _ = self.count_cache.set(count);
        Ok(count)
    }
    /// One compiled query, native borrowed move replay per eligible
    /// record, and bounded page collection, with final mainline terminal
    /// classification and exact board identity when requested.
    pub fn shared_query_page(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb::query::Page> {
        Ok(self.shared_query_page_measured(query, request, c)?.page)
    }
    /// Return observed execution facts alongside the same native query page.
    pub fn shared_query_page_measured(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        self.shared_query_page_mode(query, request, c, true)
    }
    /// Experimental exact same-snapshot control for planner qualification.
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn shared_query_page_replay_control(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        self.shared_query_page_mode(query, request, c, false)
    }
    fn shared_query_page_mode(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
        use_summary: bool,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        Ok(self
            .execute_query_page(query, request, c, use_summary, true)?
            .0)
    }
    /// Paired same-snapshot native annotation execution control. No format
    /// change; false retains the original per-leaf decode/replay order.
    #[doc(hidden)]
    #[cfg(test)]
    pub fn shared_query_page_annotation_profile(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
        use_summary: bool,
        optimize: bool,
    ) -> Result<(chessdb_exec::query::MeasuredPage, AnnotationExecutionStats)> {
        self.execute_query_page(query, request, c, use_summary, optimize)
    }
    fn selected_name_page(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &impl QueryCancel,
        field: chessdb::query::TextField,
        slot: usize,
        optimize: bool,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        use chessdb::query as q;
        let matcher =
            chessdb_exec::query::CompiledMetadata::new(query, &NativeQueryCapabilities::page())
                .map_err(shared_query_error)?;
        let snap = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        let mut page = chessdb_exec::query::PageCollector::new(snap, query, request)
            .map_err(shared_query_error)?;
        let resume = page.ordered_resume_after().map(|id| key(GameId(id.0)));
        let bounds = (
            resume.as_ref().map_or(std::ops::Bound::Unbounded, |k| {
                std::ops::Bound::Excluded(k.as_slice())
            }),
            std::ops::Bound::Unbounded,
        );
        // ScidVault-inspired compact request-local decision memo. Unlike
        // the earlier name-reference cache, one byte per dictionary slot
        // suffices. Only counted pages and count-only requests scan beyond
        // the first page. Never inspect unreferenced dictionary entries.
        let mut memo = if optimize
            && request.wants_total()
            && matches!(
                query.expression(),
                q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                    mode: chessdb::text::TextMatch::Exact,
                    ..
                }))
            ) {
            match (
                self.tables.dictionary.stat(self.tx),
                self.tables.header.stat(self.tx),
            ) {
                (Ok(names), Ok(headers))
                    if names.entries % 2 == 0
                        && names.entries / 2 <= 4096
                        && names.entries / 2 <= headers.entries / 8 =>
                {
                    vec![0u8; names.entries / 2 + 1]
                }
                _ => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let mut scratch = String::new();
        let mut diagnostics = chessdb_exec::query::ExecutionDiagnostics::default();
        diagnostics.header_only = true;
        diagnostics.resumed_id_scan = resume.is_some();
        for row in self.tables.header.range(self.tx, &bounds).map_err(io)? {
            c.check()?;
            let (k, bytes) = row.map_err(io)?;
            let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
            if !query
                .eligibility()
                .accepts(self.tables.record_kind(self.tx, id)?)
            {
                continue;
            }
            let (actual, _) = compact_record::header_identity(bytes)?;
            if actual != id {
                return Err(bad("shared header identity"));
            }
            let at = 12 + slot * 4;
            let name_id = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            // Record eligibility, header identity and cancellation are
            // checked before consulting the cache. A malformed referenced
            // name fails on its first encounter, as in the control.
            let decision = memo.get(name_id as usize).copied().unwrap_or(0);
            diagnostics.eligible_headers += 1;
            if decision == 1 {
                diagnostics.header_rejected += 1;
                continue;
            }
            let name = if name_id == 0 {
                None
            } else {
                Some(self.tables.borrowed_name(self.tx, name_id)?)
            };
            let view = SelectedName { field, name };
            let accepted = if decision == 2 {
                true
            } else {
                let yes = matcher
                    .evaluate(&view, &mut scratch)
                    .map_err(shared_query_error)?
                    == q::Truth::Yes;
                if let Some(entry) = memo.get_mut(name_id as usize) {
                    *entry = if yes { 2 } else { 1 };
                }
                yes
            };
            if accepted {
                diagnostics.header_accepted += 1;
                diagnostics.matches += 1;
                page.push(id, &view).map_err(shared_query_error)?;
                if page.ordered_id_complete() {
                    break;
                }
            } else {
                diagnostics.header_rejected += 1;
            }
        }
        c.check()?;
        Ok(chessdb_exec::query::MeasuredPage {
            page: page.finish().map_err(shared_query_error)?,
            diagnostics,
        })
    }
    fn selected_players_page(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &impl QueryCancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        use chessdb::query as q;
        let matcher =
            chessdb_exec::query::CompiledMetadata::new(query, &NativeQueryCapabilities::page())
                .map_err(shared_query_error)?;
        let snap = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        let mut page = chessdb_exec::query::PageCollector::new(snap, query, request)
            .map_err(shared_query_error)?;
        let resume = page.ordered_resume_after().map(|id| key(GameId(id.0)));
        let bounds = (
            resume.as_ref().map_or(std::ops::Bound::Unbounded, |k| {
                std::ops::Bound::Excluded(k.as_slice())
            }),
            std::ops::Bound::Unbounded,
        );
        let mut scratch = String::new();
        let mut diagnostics = chessdb_exec::query::ExecutionDiagnostics::default();
        diagnostics.header_only = true;
        diagnostics.resumed_id_scan = resume.is_some();
        for row in self.tables.header.range(self.tx, &bounds).map_err(io)? {
            c.check()?;
            let (k, bytes) = row.map_err(io)?;
            let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
            if !query
                .eligibility()
                .accepts(self.tables.record_kind(self.tx, id)?)
            {
                continue;
            }
            if compact_record::header_identity(bytes)?.0 != id {
                return Err(bad("shared header identity"));
            }
            let mut names = [None; 2];
            for (slot, name) in names.iter_mut().enumerate() {
                let at = 12 + slot * 4;
                let name_id = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                if name_id != 0 {
                    *name = Some(self.tables.borrowed_name(self.tx, name_id)?);
                }
            }
            let view = SelectedPlayers(names);
            diagnostics.eligible_headers += 1;
            if matcher
                .evaluate(&view, &mut scratch)
                .map_err(shared_query_error)?
                == q::Truth::Yes
            {
                diagnostics.header_accepted += 1;
                diagnostics.matches += 1;
                page.push(id, &view).map_err(shared_query_error)?;
                if page.ordered_id_complete() {
                    break;
                }
            } else {
                diagnostics.header_rejected += 1;
            }
        }
        c.check()?;
        Ok(chessdb_exec::query::MeasuredPage {
            page: page.finish().map_err(shared_query_error)?,
            diagnostics,
        })
    }
    pub(crate) fn execute_query_page(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &impl QueryCancel,
        use_summary: bool,
        optimize: bool,
    ) -> Result<(chessdb_exec::query::MeasuredPage, AnnotationExecutionStats)> {
        self.execute_query_page_access(
            query,
            request,
            c,
            QueryPageAccess {
                use_summary,
                optimize,
                hybrid: optimize,
                lane: optimize.then_some(AccelLane::Prod),
                adaptive_order: optimize,
                ..Default::default()
            },
        )
    }
    #[cfg(feature = "research")]
    pub(crate) fn shared_query_page_ordered_screen(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        Ok(self
            .execute_query_page_access(
                query,
                request,
                c,
                QueryPageAccess {
                    optimize: true,
                    ordered: true,
                    ..Default::default()
                },
            )?
            .0)
    }
    #[cfg(feature = "research")]
    pub(crate) fn shared_query_page_hybrid_screen(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        Ok(self
            .execute_query_page_access(
                query,
                request,
                c,
                QueryPageAccess {
                    optimize: true,
                    hybrid: true,
                    lane: Some(AccelLane::Research),
                    ..Default::default()
                },
            )?
            .0)
    }
    #[cfg(feature = "research")]
    pub(crate) fn shared_query_page_hybrid_native_replay_screen(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        Ok(self
            .execute_query_page_access(
                query,
                request,
                c,
                QueryPageAccess {
                    use_summary: true,
                    optimize: true,
                    hybrid: true,
                    lane: Some(AccelLane::Research),
                    ..Default::default()
                },
            )?
            .0)
    }
    #[cfg(feature = "research")]
    pub(crate) fn shared_query_page_adaptive_order(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        Ok(self
            .execute_query_page_access(
                query,
                request,
                c,
                QueryPageAccess {
                    optimize: true,
                    hybrid: true,
                    lane: Some(AccelLane::Research),
                    adaptive_order: true,
                    ..Default::default()
                },
            )?
            .0)
    }
    #[cfg(feature = "research")]
    pub(crate) fn shared_query_page_full_next(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        if query.projection() != chessdb::query::Projection::Ids {
            return self.shared_query_page_measured(query, request, c);
        }
        if let Some(page) = self.try_native_query_page_full_next(query, request, c)? {
            return Ok(page);
        }
        Ok(self
            .execute_query_page_access(
                query,
                request,
                c,
                QueryPageAccess {
                    use_summary: true,
                    optimize: true,
                    full_gate: true,
                    ..Default::default()
                },
            )?
            .0)
    }
    #[cfg(feature = "research")]
    pub(crate) fn shared_query_page_compact_next(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        Ok(self
            .execute_query_page_access(
                query,
                request,
                c,
                QueryPageAccess {
                    optimize: true,
                    ordered: true,
                    compact_next: true,
                    ..Default::default()
                },
            )?
            .0)
    }
    // Research comparison only. Normal entry points always use default flags.
    fn execute_query_page_access(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &impl QueryCancel,
        access: QueryPageAccess,
    ) -> Result<(chessdb_exec::query::MeasuredPage, AnnotationExecutionStats)> {
        let QueryPageAccess {
            use_summary,
            optimize,
            ordered,
            hybrid,
            compact_next,
            lane,
            #[cfg(feature = "research")]
                full_gate: _full_gate,
            adaptive_order,
        } = access;
        let active_lane = if hybrid { lane } else { None };
        use chessdb::query as q;
        c.check()?;
        if query.projection() != q::Projection::Ids {
            return Err(Error::Unsupported(
                "use shared record witnesses for evidence",
            ));
        }
        if optimize && (use_summary || hybrid) {
            if let Some(page) = self.try_native_query_page(query, request, c)? {
                return Ok((page, Default::default()));
            }
        }
        if let Some(lane) = active_lane {
            if let Some(page) = research_metadata::exact_page(self, query, request, lane, c)? {
                return Ok((page, Default::default()));
            }
            if let Some(page) = research_hybrid::exact_mainline_page(self, lane, query, request, c)?
            {
                return Ok((page, Default::default()));
            }
        }
        if active_lane == Some(AccelLane::Prod) {
            if let Some(page) = occurrence_index::try_exact_page(self, query, request, c)? {
                return Ok((page, Default::default()));
            }
        }
        // Only the exact either-player contains shape is admitted. Other
        // expressions and uncertain source text keep canonical evaluation.
        if optimize
            && !self.uncertain_text
            && query.sort() == q::Sort::Id
            && paired_name_contains(query)
        {
            return Ok((
                self.selected_players_page(query, request, c)?,
                Default::default(),
            ));
        }
        // A selected-field scan is eligible only when no supplemental
        // uncertainty can override the native dictionary facts.
        if !self.uncertain_text && query.sort() == q::Sort::Id {
            if let q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Text { field, .. })) =
                query.expression()
            {
                let slot = match field {
                    q::TextField::White => Some(0),
                    q::TextField::Black => Some(1),
                    q::TextField::Event => Some(2),
                    q::TextField::Site => Some(3),
                    _ => None,
                };
                if let Some(slot) = slot {
                    return Ok((
                        self.selected_name_page(query, request, c, *field, slot, optimize)?,
                        Default::default(),
                    ));
                }
            }
        }
        let plan = chessdb_exec::query::ReplayPlan::new(query, &NativeQueryCapabilities::page())
            .map_err(shared_query_error)?;

        let snap = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        let mut page = chessdb_exec::query::PageCollector::new(snap, query, request)
            .map_err(shared_query_error)?;
        let mut state = plan.state();
        let mut scratch = String::new();
        let needs_attributes = shared_needs_attributes(query, self.uncertain_text);
        let full_attrs = shared_needs_full_attributes(query);
        let numeric = shared_numeric_header(query);
        let annotations = query.references_annotations();
        let early_annotations =
            optimize && annotations && required_annotation_gate(query.expression());
        let predicates = if annotations && optimize {
            plan.annotation_predicates()
        } else {
            Vec::new()
        };
        let stats = AnnotationStats::default();
        let resume = page.ordered_resume_after().map(|id| key(GameId(id.0)));
        let mut diagnostics = chessdb_exec::query::ExecutionDiagnostics::default();
        diagnostics.header_only = !plan.needs_replay() && !annotations;
        diagnostics.resumed_id_scan = resume.is_some();
        if annotations {
            diagnostics.annotation_payload_records = Some(0);
            diagnostics.annotation_topology_records = Some(0);
        }
        // Sampling selects only the execution path; it never selects
        // records. Avoid repeating the sample for resumed ID pages.
        let mut prune = use_summary
            && self.summaries.enabled()
            && self.summaries != SummaryMode::Ever
            && plan.has_material_bounds();
        if prune && self.count()? >= 4096 && resume.is_none() {
            for row in self.tables.summary.iter(self.tx).map_err(io)?.take(64) {
                c.check()?;
                let (_, bytes) = row.map_err(io)?;
                diagnostics.summary_sampled += 1;
                diagnostics.summary_sample_possible +=
                    u64::from(self.summaries.shared_material_exclusions(bytes, &plan)? == 0);
            }
            if diagnostics.summary_sampled == 64 && diagnostics.summary_sample_possible >= 56 {
                prune = false;
            }
        }
        let bounds = (
            resume.as_ref().map_or(std::ops::Bound::Unbounded, |k| {
                std::ops::Bound::Excluded(k.as_slice())
            }),
            std::ops::Bound::Unbounded,
        );
        let facts_empty = ordered && self.tables.facts.stat(self.tx).map_err(io)?.entries == 0;
        let mut move_rows = if ordered && plan.needs_replay() {
            Some(self.tables.moves.range(self.tx, &bounds).map_err(io)?)
        } else {
            None
        };
        let candidates = if let Some(lane) = active_lane {
            if research_metadata::safe_gate(self, query.expression()) {
                let positions =
                    research_hybrid::query_candidates(self, lane, query, c, adaptive_order)?;
                let metadata = research_metadata::candidates(self, query, lane, c)?;
                match (positions, metadata) {
                    (Some(a), Some(b)) => Some(
                        a.into_iter()
                            .filter(|id| b.binary_search(id).is_ok())
                            .collect(),
                    ),
                    (a, b) => a.or(b),
                }
            } else {
                None
            }
        } else {
            None
        };
        #[cfg(feature = "research")]
        let candidates = if _full_gate
            && query.eligibility() == q::Eligibility::Games
            && self.coverage.exact_positions
            && research_metadata::safe_gate(self, query.expression())
        {
            if let Some(native) = c.native() {
                let mut targets = Vec::new();
                research_hybrid::required_exact(query.expression(), &mut targets);
                let index = Lmdb {
                    table: self.tables.index,
                    tx: self.tx,
                };
                // Ordering only: missing directory means singleton OR absent,
                // never proven absence. The exact visitor certifies every gate.
                let mut ranked = Vec::with_capacity(targets.len());
                let multi = targets.len() > 1;
                for target in targets {
                    let hint = if multi {
                        mutable::shared_position_game_count_hint(&index, target)?.unwrap_or(1)
                    } else {
                        1
                    };
                    ranked.push((hint, target));
                }
                ranked.sort_by_key(|x| x.0);
                let mut best: Option<Vec<GameId>> = None;
                let limit = (self.count()? / 4).min(65536) as usize;
                for (_, target) in ranked {
                    if limit == 0 {
                        break;
                    }
                    let mut ids = Vec::new();
                    let mut exceeded = false;
                    mutable::visit_shared_exact_groups(
                        &index,
                        self,
                        target,
                        native,
                        None,
                        |hits| {
                            c.check()?;
                            if ids.len() >= limit {
                                exceeded = true;
                                return Ok(false);
                            }
                            ids.push(hits[0].game);
                            Ok(true)
                        },
                    )?;
                    if !exceeded {
                        // Every candidate is verified by the canonical query,
                        // so one selective required position suffices.
                        best = Some(ids);
                        break;
                    }
                }
                best.or(candidates)
            } else {
                candidates
            }
        } else {
            candidates
        };
        let mut compact_cache = None;
        let compact_prune = if let Some(lane) = active_lane {
            if plan.has_material_bounds()
                && research_summary::seal(self.tables, self.tx, self.sid, lane)?.is_some()
            {
                if candidates.is_some() {
                    true
                } else {
                    let mut n = 0;
                    let mut excluded = 0;
                    for row in self
                        .tables
                        .header
                        .range(self.tx, &bounds)
                        .map_err(io)?
                        .take(64)
                    {
                        c.check()?;
                        let (k, _) = row.map_err(io)?;
                        let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
                        n += 1;
                        excluded += usize::from(
                            research_summary::exclusions(
                                self.tables,
                                self.tx,
                                lane,
                                id,
                                &mut compact_cache,
                                &plan,
                            )? != 0,
                        );
                    }
                    n < 64 || excluded >= 8
                }
            } else {
                false
            }
        } else {
            false
        };
        let mut consume = |k: &[u8], bytes: &[u8]| -> Result<bool> {
            c.check()?;
            let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
            let facts = if compact_next && !facts_empty {
                self.tables.facts.get(self.tx, k).map_err(io)?
            } else {
                None
            };
            let kind = if facts_empty {
                RecordKind::Game
            } else if compact_next {
                facts
                    .map(projected_record_kind)
                    .transpose()?
                    .unwrap_or(RecordKind::Game)
            } else {
                self.tables.record_kind(self.tx, id)?
            };
            if !query.eligibility().accepts(kind) {
                return Ok(false);
            }
            let view = if compact_next {
                let a = if full_attrs {
                    facts.map(StoredAttributes::decode).transpose()?
                } else if needs_attributes {
                    facts.map(StoredAttributes::decode_indexed).transpose()?
                } else {
                    None
                };
                let view = if numeric {
                    SharedHeader::Numeric(compact_record::opening_projection(bytes)?, a)
                } else {
                    SharedHeader::Full(self.tables.decode_header(self.tx, bytes)?, a)
                };
                if view.id_and_plies().0 != id {
                    return Err(bad("shared header identity"));
                }
                view
            } else {
                self.shared_header(id, bytes, numeric, needs_attributes, full_attrs)?
            };
            diagnostics.eligible_headers += 1;
            let before_annotation = stats.get();
            let annotation_view = annotations.then(|| AnnotationRecordView {
                pinned: self,
                header: &view,
                cancel: c,
                predicates: &predicates,
                cache: std::cell::Cell::new(None),
                stats: &stats,
                optimize,
            });
            let annotation_view = annotation_view.as_ref();
            let (matches, header_only) = if plan.needs_replay() {
                if let Some(answer) = plan.header_decision(&view, &mut scratch) {
                    (answer, true)
                } else {
                    let excluded = if prune {
                        if let Some(bytes) = self.tables.summary.get(self.tx, k).map_err(io)? {
                            diagnostics.summary_records += 1;
                            self.summaries.shared_material_exclusions(bytes, &plan)?
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    let excluded = if let (true, Some(lane)) = (compact_prune, active_lane) {
                        diagnostics.summary_records += 1;
                        excluded
                            | research_summary::exclusions(
                                self.tables,
                                self.tx,
                                lane,
                                id,
                                &mut compact_cache,
                                &plan,
                            )?
                    } else {
                        excluded
                    };
                    if let Some(answer) = if excluded != 0 {
                        plan.summary_decision(&view, &mut scratch, excluded)
                    } else {
                        None
                    } {
                        diagnostics.summary_decided += 1;
                        (answer, false)
                    } else if let Some(answer) = annotation_view
                        .filter(|_| early_annotations)
                        .and_then(|v| plan.annotation_decision(v, &mut scratch, excluded))
                    {
                        stats.set(stats.get().add(AnnotationExecutionStats {
                            replay_avoided: 1,
                            ..Default::default()
                        }));
                        (answer, false)
                    } else {
                        state.reset();
                        state.exclude_material(excluded);
                        diagnostics.replayed_records += 1;
                        let observed = if let Some(rows) = &mut move_rows {
                            // Advance only when a body is required. Sparse/deleted IDs
                            // and metadata-rejected records do not imply alignment.
                            // Missing requested moves remain a corruption error.
                            let mut skipped = 0usize;
                            let data = loop {
                                c.check()?;
                                if compact_next && skipped >= 16 {
                                    let v = self
                                        .tables
                                        .moves
                                        .get(self.tx, k)
                                        .map_err(io)?
                                        .ok_or_else(|| bad("missing moves"))?;
                                    *rows = self
                                        .tables
                                        .moves
                                        .range(
                                            self.tx,
                                            &(
                                                std::ops::Bound::Excluded(k),
                                                std::ops::Bound::Unbounded,
                                            ),
                                        )
                                        .map_err(io)?;
                                    break v;
                                }
                                let (mk, mv) = rows
                                    .next()
                                    .ok_or_else(|| bad("missing moves"))?
                                    .map_err(io)?;
                                match mk.cmp(k) {
                                    std::cmp::Ordering::Less => {
                                        skipped += 1;
                                        continue;
                                    }
                                    std::cmp::Ordering::Equal => break mv,
                                    std::cmp::Ordering::Greater => {
                                        return Err(bad("missing moves"))
                                    }
                                }
                            };
                            let (start, words) =
                                compact_record::borrowed(data, view.id_and_plies().1)?;
                            self.replay_shared_words(id, start, words, &mut state, c, use_summary)?
                        } else {
                            self.replay_shared_record(
                                id,
                                view.id_and_plies().1,
                                &mut state,
                                c,
                                use_summary,
                            )?
                        };
                        if annotations {
                            stats.set(stats.get().add(AnnotationExecutionStats {
                                replayed_positions: observed,
                                ..Default::default()
                            }));
                        }
                        (
                            self.finish_shared_record(
                                &mut state,
                                &view,
                                &mut scratch,
                                annotation_view,
                            )
                            .map_err(shared_query_error)?
                            .0 == q::Truth::Yes,
                            false,
                        )
                    }
                }
            } else if let Some(answer) = if annotations && optimize {
                plan.header_decision(&view, &mut scratch)
            } else {
                None
            } {
                (answer, true)
            } else {
                state.reset();
                (
                    self.finish_shared_record(&mut state, &view, &mut scratch, annotation_view)
                        .map_err(shared_query_error)?
                        .0
                        == q::Truth::Yes,
                    !annotations,
                )
            };
            if annotations {
                let after = stats.get();
                *diagnostics.annotation_payload_records.get_or_insert(0) +=
                    u64::from(after.payload_bytes != before_annotation.payload_bytes);
                *diagnostics.annotation_topology_records.get_or_insert(0) += u64::from(
                    after.variation_descriptors != before_annotation.variation_descriptors,
                );
            }
            if header_only {
                if matches {
                    diagnostics.header_accepted += 1;
                } else {
                    diagnostics.header_rejected += 1;
                }
            }
            if matches {
                diagnostics.matches += 1;
                page.push(id, &view).map_err(shared_query_error)?;
                if page.ordered_id_complete() {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        if let Some(ids) = candidates {
            for id in ids {
                c.check()?;
                let k = key(id);
                if resume.as_ref().is_some_and(|r| k <= *r) {
                    continue;
                }
                let bytes = self
                    .tables
                    .header
                    .get(self.tx, &k)
                    .map_err(io)?
                    .ok_or_else(|| bad("research missing candidate header"))?;
                if consume(&k, bytes)? {
                    break;
                }
            }
        } else {
            for row in self.tables.header.range(self.tx, &bounds).map_err(io)? {
                let (k, bytes) = row.map_err(io)?;
                if consume(k, bytes)? {
                    break;
                }
            }
        }
        c.check()?;
        Ok((
            chessdb_exec::query::MeasuredPage {
                page: page.finish().map_err(shared_query_error)?,
                diagnostics,
            },
            stats.get(),
        ))
    }
    /// Exact standard explorer projection. Each matching record contributes
    /// its first mainline continuation only. Read header/facts and mapped
    /// moves2, never the annotation or variation payload.
    pub fn shared_opening_page(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::ExplorerPage> {
        Ok(self
            .shared_opening_page_mode(query, target, request, c, true)?
            .0)
    }
    pub fn shared_opening_page_mode(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
        use_postings: bool,
    ) -> Result<(chessdb_exec::query::ExplorerPage, bool, u64)> {
        self.shared_opening_output(
            query,
            target,
            request,
            c,
            use_postings,
            chessdb_exec::query::ExplorerOutput::Combined,
        )
    }
    pub fn shared_opening_output(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
        use_postings: bool,
        output: chessdb_exec::query::ExplorerOutput,
    ) -> Result<(chessdb_exec::query::ExplorerPage, bool, u64)> {
        let (result, indexed, examined, _) = self.shared_opening_output_profile(
            query,
            target,
            request,
            c,
            use_postings,
            output,
            true,
            false,
        )?;
        Ok((result, indexed, examined))
    }
    /// Qualification control for exact native rank-only selection.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    #[doc(hidden)]
    pub fn shared_opening_output_profile(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
        use_postings: bool,
        output: chessdb_exec::query::ExplorerOutput,
        use_candidates: bool,
        profile: bool,
    ) -> Result<(
        chessdb_exec::query::ExplorerPage,
        bool,
        u64,
        ExplorerExecutionStats,
    )> {
        self.shared_opening_output_profile_access(
            query,
            target,
            request,
            c,
            use_postings,
            output,
            use_candidates,
            profile,
            false,
        )
    }
    #[cfg(feature = "research")]
    pub(crate) fn shared_opening_hybrid_screen(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
        output: chessdb_exec::query::ExplorerOutput,
    ) -> Result<(chessdb_exec::query::ExplorerPage, bool, u64)> {
        let (page, indexed, examined, _) = self.shared_opening_output_profile_access(
            query, target, request, c, true, output, true, false, true,
        )?;
        Ok((page, indexed, examined))
    }
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn shared_opening_output_profile_access(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
        use_postings: bool,
        output: chessdb_exec::query::ExplorerOutput,
        use_candidates: bool,
        profile: bool,
        _hybrid: bool,
    ) -> Result<(
        chessdb_exec::query::ExplorerPage,
        bool,
        u64,
        ExplorerExecutionStats,
    )> {
        use chessdb::query as q;
        c.check()?;
        let wall = profile.then(Instant::now);
        let mut diag = ExplorerExecutionStats::default();
        let clock = || profile.then(Instant::now);
        let elapsed = |t: Option<Instant>| t.map_or(0, |t| t.elapsed().as_nanos() as u64);
        let snapshot = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        let mut collector = chessdb_exec::query::ExplorerCollector::new_mode(
            snapshot,
            query,
            target,
            request,
            &NativeQueryCapabilities::page(),
            output,
        )
        .map_err(shared_query_error)?;
        let resume = collector.ordered_resume_after().map(|id| key(GameId(id.0)));
        let mut scratch = String::new();
        let numeric = shared_numeric_header(query);
        let needs_attributes = shared_needs_attributes(query, self.uncertain_text);
        let full_attrs = shared_needs_full_attributes(query);
        let standard_root = target.holds(&gigachess::Board::startpos());
        // The measured root replay control deliberately retains the original
        // two facts lookups and initial board construction.
        let fast_root = use_postings && standard_root;
        let reuse_facts = use_postings || !standard_root;
        // An empty native facts table proves every record is an ordinary
        // game and no supplemental facts exist in this read transaction.
        // The optimization does not require a persistent certificate.
        // Preserve the deliberate unoptimized replay control.
        let has_facts = !use_postings || self.tables.facts.stat(self.tx).map_err(io)?.entries != 0;

        let mut examined = 0u64;
        let records = self.count()?;
        let index = Lmdb {
            table: self.tables.index,
            tx: self.tx,
        };
        // Limit speculative index work and temporary IDs. A bounded
        // candidate screen can only reject records outside a required
        // positive numeric conjunct. Broad or unsupported shapes fall back.
        let candidate_clock = clock();
        let mut allowed = None;
        if use_candidates
            && use_postings
            && self.coverage.metadata
            && records >= 4096
            && safe_numeric_screen(query.expression(), self.narrow_rating_domain)
            && output == chessdb_exec::query::ExplorerOutput::Rows
            && (query.sort() != q::Sort::Id || request.wants_total())
        {
            let hint = if self.coverage.exact_positions {
                mutable::shared_position_game_count_hint(&index, target)?
            } else {
                None
            };
            if hint.is_none_or(|n| n >= records / 16) {
                let budget = (records / 3).min(65536) as usize;
                use std::ops::Bound;
                for (lo, hi) in
                    crate::metadata_index::shared_required_number_ranges(query.expression())
                        .into_iter()
                        .take(2)
                {
                    let mut ids = std::collections::BTreeSet::new();
                    let mut exceeded = false;
                    for row in self
                        .tables
                        .secondary
                        .range(
                            self.tx,
                            &(
                                Bound::Included(lo.as_slice()),
                                Bound::Excluded(hi.as_slice()),
                            ),
                        )
                        .map_err(io)?
                    {
                        c.check()?;
                        diag.candidate_rows += 1;
                        if ids.len() >= budget {
                            exceeded = true;
                            break;
                        }
                        let (k, _) = row.map_err(io)?;
                        ids.insert(crate::metadata_index::key_id(k).map_err(bad)?);
                    }
                    if !exceeded {
                        if allowed.as_ref().is_none_or(
                            |old: &std::collections::BTreeSet<GameId>| ids.len() < old.len(),
                        ) {
                            allowed = Some(ids);
                        }
                        if allowed.as_ref().is_some_and(|ids| ids.len() <= budget / 4) {
                            break;
                        }
                    }
                }
            }
        }
        let open_lane = if _hybrid {
            Some(AccelLane::Research)
        } else if use_postings {
            Some(AccelLane::Prod)
        } else {
            None
        };
        // The explorer target is a necessary positive exact position for
        // every output mode. All-branch membership is a safe superset of
        // mainline occurrences, never a continuation or statistic.
        let first_rows = if let Some(lane) = open_lane {
            !standard_root
                && !self.coverage.exact_positions
                && research_metadata::safe_gate(self, query.expression())
                && research_hybrid::has_mainline_rows(self, lane, target)?
        } else {
            false
        };
        if let Some(lane) = open_lane {
            if !first_rows
                && !standard_root
                && !self.coverage.exact_positions
                && research_metadata::safe_gate(self, query.expression())
            {
                if let Some(ids) = research_hybrid::exact_candidates(self, lane, target, c)? {
                    let ids: std::collections::BTreeSet<_> = ids.into_iter().collect();
                    allowed = Some(match allowed.take() {
                        Some(old) => old.intersection(&ids).copied().collect(),
                        None => ids,
                    });
                }
            }
            if !self.coverage.metadata {
                if let Some(ids) = research_metadata::candidates(self, query, lane, c)? {
                    let ids: std::collections::BTreeSet<_> = ids.into_iter().collect();
                    allowed = Some(match allowed.take() {
                        Some(old) => old.intersection(&ids).copied().collect(),
                        None => ids,
                    });
                }
            }
        }
        diag.candidate_ns = elapsed(candidate_clock);
        diag.candidate_count = allowed.as_ref().map(|a| a.len() as u64);
        let mut choose_postings = use_postings
            && self.coverage.exact_positions
            && !(output == chessdb_exec::query::ExplorerOutput::Rows
                && query.sort() == q::Sort::Id
                && !request.wants_total());
        // Wide position postings lose to a sequential header scan when
        // almost no records pass metadata. Sample only to choose a plan.
        // Errors in sampled noncandidate headers never become query errors;
        // the actual selected execution still validates all needed facts.
        let sample_wide_postings = if allowed.is_none()
            && choose_postings
            && records >= 4096
            && !matches!(query.expression(), q::Expr::True)
        {
            mutable::shared_position_game_count_hint(&index, target)?.is_some_and(|n| {
                n.saturating_mul(4) > records && n.saturating_mul(4) <= records.saturating_mul(3)
            })
        } else {
            false
        };
        if sample_wide_postings {
            let mut sample = 0u64;
            let mut matches = 0u64;
            let mut reliable = true;
            for row in self.tables.header.iter(self.tx).map_err(io)?.take(64) {
                c.check()?;
                sample += 1;
                let result = (|| -> Result<bool> {
                    let (k, bytes) = row.map_err(io)?;
                    let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
                    let kind = if has_facts {
                        self.tables.record_kind(self.tx, id)?
                    } else {
                        RecordKind::Game
                    };
                    if !query.eligibility().accepts(kind) {
                        return Ok(false);
                    }
                    let view =
                        self.shared_header(id, bytes, numeric, needs_attributes, full_attrs)?;
                    collector
                        .matches_header(&view, &mut scratch)
                        .map_err(shared_query_error)
                })();
                match result {
                    Ok(v) => matches += u64::from(v),
                    Err(_) => {
                        reliable = false;
                        break;
                    }
                }
            }
            if reliable && sample == 64 && matches <= 1 {
                choose_postings = false;
            }
        }
        let mut consume =
            |id: GameId, bytes: &[u8], posting: Option<(u32, Option<u16>)>| -> Result<bool> {
                c.check()?;
                examined += 1;
                let t = clock();
                let facts = if has_facts && reuse_facts {
                    self.tables.facts.get(self.tx, &key(id)).map_err(io)?
                } else {
                    None
                };
                let kind = if !has_facts {
                    RecordKind::Game
                } else if reuse_facts {
                    facts
                        .map(projected_record_kind)
                        .transpose()?
                        .unwrap_or(RecordKind::Game)
                } else {
                    self.tables.record_kind(self.tx, id)?
                };
                let load_attrs = || {
                    if !has_facts {
                        return Ok(None);
                    }
                    if full_attrs {
                        if reuse_facts {
                            facts.map(StoredAttributes::decode).transpose()
                        } else {
                            self.tables.attributes(self.tx, id)
                        }
                    } else if reuse_facts {
                        facts.map(StoredAttributes::decode_indexed).transpose()
                    } else {
                        self.tables.indexed_attributes(self.tx, id)
                    }
                };
                diag.facts_ns += elapsed(t);
                if !query.eligibility().accepts(kind) {
                    return Ok(collector.ordered_id_complete());
                }
                let t = clock();
                if numeric && !needs_attributes && !output.aggregates() {
                    let mut view = compact_record::opening_projection(bytes)?;
                    if view.id != id {
                        return Err(bad("shared header identity"));
                    }
                    let plies = view.plies;
                    return self.consume_opening_view(
                        id,
                        plies,
                        &mut view,
                        |_| Ok(()),
                        posting,
                        target,
                        fast_root,
                        c,
                        &mut collector,
                        &mut scratch,
                        profile,
                        &mut diag,
                        t,
                    );
                }
                let mut view = self.shared_header(id, bytes, numeric, false, false)?;
                if needs_attributes {
                    view.set_attrs(load_attrs()?);
                }
                let plies = view.id_and_plies().1;
                self.consume_opening_view(
                    id,
                    plies,
                    &mut view,
                    |v| {
                        if output.aggregates() && !needs_attributes {
                            v.set_attrs(load_attrs()?);
                        }
                        Ok(())
                    },
                    posting,
                    target,
                    fast_root,
                    c,
                    &mut collector,
                    &mut scratch,
                    profile,
                    &mut diag,
                    t,
                )
            };
        let scan_clock = clock();
        let hot_indexed = if let (true, Some(lane)) = (first_rows, open_lane) {
            research_hybrid::visit_mainline_rows(self, lane, target, c, |id, posting| {
                if allowed.as_ref().is_some_and(|ids| !ids.contains(&id))
                    || resume.as_ref().is_some_and(|r| key(id) <= *r)
                {
                    return Ok(true);
                }
                let bytes = self
                    .tables
                    .header
                    .get(self.tx, &key(id))
                    .map_err(io)?
                    .ok_or_else(|| bad("adaptive first row header missing"))?;
                Ok(!consume(id, bytes, Some(posting))?)
            })?
        } else {
            false
        };
        let indexed = if hot_indexed {
            true
        } else if choose_postings {
            mutable::visit_shared_mainline_first_allowed(
                &index,
                self,
                target,
                records,
                c,
                allowed.as_ref(),
                |hit| {
                    let bytes = self
                        .tables
                        .header
                        .get(self.tx, &key(hit.game))
                        .map_err(io)?
                        .ok_or_else(|| bad("posting header missing"))?;
                    consume(hit.game, bytes, Some((hit.ply, hit.next))).map(|_| ())
                },
            )?
        } else {
            false
        };
        if !indexed {
            if let Some(ids) = &allowed {
                for &id in ids {
                    if resume.as_ref().is_some_and(|r| key(id) <= *r) {
                        continue;
                    }
                    c.check()?;
                    let bytes = self
                        .tables
                        .header
                        .get(self.tx, &key(id))
                        .map_err(io)?
                        .ok_or_else(|| bad("secondary header missing"))?;
                    if consume(id, bytes, None)? {
                        break;
                    }
                }
            } else {
                let bounds = (
                    resume.as_ref().map_or(std::ops::Bound::Unbounded, |k| {
                        std::ops::Bound::Excluded(k.as_slice())
                    }),
                    std::ops::Bound::Unbounded,
                );
                for row in self.tables.header.range(self.tx, &bounds).map_err(io)? {
                    let (k, bytes) = row.map_err(io)?;
                    if consume(
                        GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)),
                        bytes,
                        None,
                    )? {
                        break;
                    }
                }
            }
        }
        c.check()?;
        diag.scan_wall_ns = elapsed(scan_clock);
        diag.examined = examined;
        let result = collector.finish().map_err(shared_query_error)?;
        diag.wall_ns = elapsed(wall);
        Ok((result, indexed, examined, diag))
    }

    /// Prepare an owned, snapshot-bound opening explorer dataset, reusing
    /// native exact-position postings whenever available without full-corpus replay.
    pub fn shared_prepare_opening(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
        c: &Cancel,
    ) -> Result<chessdb_exec::query::PreparedOpeningRows> {
        self.shared_prepare_opening_lane(query, target, limits, c, Some(AccelLane::Prod), true)
    }

    #[cfg(feature = "research")]
    pub(crate) fn shared_prepare_opening_mode(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
        c: &Cancel,
        hybrid: bool,
        metadata_gate: bool,
    ) -> Result<chessdb_exec::query::PreparedOpeningRows> {
        self.shared_prepare_opening_lane(
            query,
            target,
            limits,
            c,
            hybrid.then_some(AccelLane::Research),
            metadata_gate,
        )
    }

    fn shared_prepare_opening_lane(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
        c: &Cancel,
        prep_lane: Option<AccelLane>,
        use_metadata_gate: bool,
    ) -> Result<chessdb_exec::query::PreparedOpeningRows> {
        use chessdb::query as q;
        c.check()?;
        let snapshot = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        let mut builder =
            chessdb_exec::query::PreparedOpeningRowsBuilder::new(snapshot, query, target, limits)
                .map_err(shared_query_error)?;
        let selection = builder.selection().clone();
        let count_only = q::PageRequest::count_only();
        let filter = chessdb_exec::query::ExplorerCollector::new_mode(
            snapshot,
            &selection,
            target,
            &count_only,
            &NativeQueryCapabilities::page(),
            chessdb_exec::query::ExplorerOutput::Rows,
        )
        .map_err(shared_query_error)?;
        let mut scratch = String::new();
        let numeric = shared_numeric_header(&selection);
        let needs_attributes = shared_needs_attributes(&selection, self.uncertain_text);
        let full_attrs = shared_needs_full_attributes(&selection);
        let standard_root = target.holds(&gigachess::Board::startpos());
        let has_facts = self.tables.facts.stat(self.tx).map_err(io)?.entries != 0;
        let records = self.count()?;
        let index = Lmdb {
            table: self.tables.index,
            tx: self.tx,
        };
        let choose_postings = self.coverage.exact_positions && !standard_root;

        // Unfiltered indexed preparation needs only the exact native
        // occurrence groups. No header/attribute loads for membership.
        let domain = NativeDomain::get(self.tables, self.tx, self.sid)?;
        if standard_root
            && domain.standard()
            && domain.all_games()
            && selection.eligibility() == q::Eligibility::Games
            && matches!(selection.expression(), q::Expr::True)
        {
            let mut moves = self.tables.moves.iter(self.tx).map_err(io)?;
            for row in self.tables.header.iter(self.tx).map_err(io)? {
                c.check()?;
                let (k, bytes) = row.map_err(io)?;
                let (mk, words) = moves
                    .next()
                    .ok_or_else(|| bad("missing opening moves"))?
                    .map_err(io)?;
                let (id, plies) = compact_record::header_identity(bytes)?;
                if k != mk || k != key(id) {
                    return Err(bad("opening native cursor alignment"));
                }
                let (start, words) = compact_record::borrowed(words, plies)?;
                if start != Start::Standard {
                    return Err(bad("opening standard-start proof"));
                }
                builder
                    .push(q::ExplorerRow {
                        id,
                        ply: 0,
                        next: words.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]])),
                    })
                    .map_err(shared_query_error)?;
            }
            if moves.next().is_some() {
                return Err(bad("orphan opening moves"));
            }
            c.check()?;
            return Ok(builder.finish());
        }
        if self.coverage.exact_positions
            && selection.eligibility() == q::Eligibility::Games
            && (domain.all_games() || !has_facts)
            && matches!(selection.expression(), q::Expr::True)
        {
            mutable::visit_shared_exact_groups(&index, self, target, c, None, |hits| {
                c.check()?;
                if let Some(hit) = hits
                    .iter()
                    .filter(|h| h.variation.is_empty())
                    .min_by_key(|h| h.ply)
                {
                    builder
                        .push(q::ExplorerRow {
                            id: hit.game,
                            ply: hit.ply,
                            next: hit.next,
                        })
                        .map_err(shared_query_error)?;
                }
                Ok(true)
            })?;
            c.check()?;
            return Ok(builder.finish());
        }

        let hot_rows = if let Some(lane) = prep_lane {
            !standard_root
                && !self.coverage.exact_positions
                && research_metadata::safe_gate(self, selection.expression())
                && research_hybrid::has_mainline_rows(self, lane, target)?
        } else {
            false
        };
        if let (true, Some(lane)) = (hot_rows, prep_lane) {
            if selection.eligibility() == q::Eligibility::Games
                && (domain.all_games() || !has_facts)
                && matches!(selection.expression(), q::Expr::True)
            {
                research_hybrid::visit_mainline_rows(self, lane, target, c, |id, (ply, next)| {
                    c.check()?;
                    builder
                        .push(q::ExplorerRow { id, ply, next })
                        .map_err(shared_query_error)?;
                    Ok(true)
                })?;
                c.check()?;
                return Ok(builder.finish());
            }
        }

        let mut metadata_gate = if let (Some(lane), true) = (prep_lane, use_metadata_gate) {
            research_metadata::ExactTextGate::new(self, &selection, lane)?
        } else {
            None
        };

        let mut consume =
            |id: GameId, bytes: &[u8], posting: Option<(u32, Option<u16>)>| -> Result<()> {
                c.check()?;
                if let Some(gate) = &mut metadata_gate {
                    if !gate.permits(self, id)? {
                        return Ok(());
                    }
                }
                let facts = if has_facts && !domain.all_games() {
                    self.tables.facts.get(self.tx, &key(id)).map_err(io)?
                } else {
                    None
                };
                let kind = if !has_facts || domain.all_games() {
                    RecordKind::Game
                } else {
                    facts
                        .map(projected_record_kind)
                        .transpose()?
                        .unwrap_or(RecordKind::Game)
                };
                if !selection.eligibility().accepts(kind) {
                    return Ok(());
                }
                let (matched, plies) = if numeric && !needs_attributes {
                    let view = compact_record::opening_projection(bytes)?;
                    if view.id != id {
                        return Err(bad("shared header identity"));
                    }
                    (
                        filter
                            .matches_header(&view, &mut scratch)
                            .map_err(shared_query_error)?,
                        view.plies,
                    )
                } else {
                    let view =
                        self.shared_header(id, bytes, numeric, needs_attributes, full_attrs)?;
                    let plies = compact_record::opening_projection(bytes)?.plies;
                    (
                        filter
                            .matches_header(&view, &mut scratch)
                            .map_err(shared_query_error)?,
                        plies,
                    )
                };
                if !matched {
                    return Ok(());
                }
                let found = if let Some(hit) = posting {
                    Some(hit)
                } else {
                    let (start, words) = self.tables.borrowed_moves(self.tx, id, plies)?;
                    if standard_root && start == Start::Standard {
                        Some((0, words.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]]))))
                    } else {
                        let mut board = start.board()?;
                        let mut found = None;
                        for (ply, b) in words.chunks_exact(2).enumerate() {
                            c.check()?;
                            let word = u16::from_le_bytes([b[0], b[1]]);
                            if target.holds(&board) {
                                found = Some((u32::try_from(ply).map_err(bad)?, Some(word)));
                                break;
                            }
                            board
                                .play_checkered(gigachess::Move::from_word(word))
                                .map_err(|_| bad("illegal explorer moves2"))?;
                        }
                        if found.is_none() && target.holds(&board) {
                            found = Some((plies, None));
                        }
                        found
                    }
                };
                if let Some((ply, next)) = found {
                    builder
                        .push(q::ExplorerRow { id, ply, next })
                        .map_err(shared_query_error)?;
                }
                Ok(())
            };

        if let (true, Some(lane)) = (hot_rows, prep_lane) {
            research_hybrid::visit_mainline_rows(self, lane, target, c, |id, posting| {
                let bytes = self
                    .tables
                    .header
                    .get(self.tx, &key(id))
                    .map_err(io)?
                    .ok_or_else(|| bad("adaptive prepared row header missing"))?;
                consume(id, bytes, Some(posting))?;
                Ok(true)
            })?;
            c.check()?;
            return Ok(builder.finish());
        }
        if let Some(lane) = prep_lane {
            if !standard_root
                && !self.coverage.exact_positions
                && research_metadata::safe_gate(self, selection.expression())
                && research_hybrid::visit_ordered_cold_candidates(self, lane, target, c, |id| {
                    let bytes = self
                        .tables
                        .header
                        .get(self.tx, &key(id))
                        .map_err(io)?
                        .ok_or_else(|| bad("adaptive prepared candidate header missing"))?;
                    consume(id, bytes, None)
                })?
            {
                return Ok(builder.finish());
            }
        }
        let indexed = if choose_postings {
            mutable::visit_shared_mainline_first_allowed(
                &index,
                self,
                target,
                records,
                c,
                None,
                |hit| {
                    let bytes = self
                        .tables
                        .header
                        .get(self.tx, &key(hit.game))
                        .map_err(io)?
                        .ok_or_else(|| bad("posting header missing"))?;
                    consume(hit.game, bytes, Some((hit.ply, hit.next)))
                },
            )?
        } else {
            false
        };
        if !indexed {
            for row in self.tables.header.iter(self.tx).map_err(io)? {
                let (k, bytes) = row.map_err(io)?;
                consume(
                    GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)),
                    bytes,
                    None,
                )?;
            }
        }
        c.check()?;
        Ok(builder.finish())
    }

    pub(crate) fn shared_prepared_statistics(
        &self,
        prepared: &chessdb_exec::query::PreparedOpeningRows,
        c: &Cancel,
    ) -> Result<chessdb::query::OpeningStatistics> {
        use chessdb::query as q;
        let snapshot = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        use chessdb::read::PreparedOpening;
        prepared
            .validate_snapshot(snapshot)
            .map_err(shared_query_error)?;
        if let Some(stats) =
            self.try_native_root_statistics(prepared.selection(), prepared.target(), c)?
        {
            if stats.total != prepared.rows_slice().len() as u64 {
                return Err(bad("prepared native root membership"));
            }
            return Ok(stats);
        }
        let stopped = || c.check().is_err();
        let has_facts = self.tables.facts.stat(self.tx).map_err(io)?.entries != 0;
        prepared
            .statistics(
                snapshot,
                &NativeQueryCapabilities::page(),
                q::Cancellation(Some(&stopped)),
                |id, stats| {
                    let bytes = self
                        .tables
                        .header
                        .get(self.tx, &key(id))
                        .map_err(|_| q::QueryError::Undecodable("prepared header"))?
                        .ok_or(q::QueryError::Undecodable("prepared header missing"))?;
                    let view = self
                        .shared_header(id, bytes, true, has_facts, false)
                        .map_err(|_| q::QueryError::Undecodable("prepared header view"))?;
                    stats.observe(&view)
                },
            )
            .map_err(shared_query_error)
    }

    pub(crate) fn shared_prepared_rows(
        &self,
        prepared: &chessdb_exec::query::PreparedOpeningRows,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<chessdb::query::OpeningRows> {
        use chessdb::query as q;
        let snapshot = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        let stopped = || c.check().is_err();
        let has_facts = self.tables.facts.stat(self.tx).map_err(io)?.entries != 0;
        prepared
            .rows(
                snapshot,
                query,
                target,
                request,
                &NativeQueryCapabilities::page(),
                q::Cancellation(Some(&stopped)),
                |id, sort| {
                    let bytes = self
                        .tables
                        .header
                        .get(self.tx, &key(id))
                        .map_err(|_| q::QueryError::Undecodable("prepared header"))?
                        .ok_or(q::QueryError::Undecodable("prepared header missing"))?;
                    let view = self
                        .shared_header(id, bytes, true, has_facts, false)
                        .map_err(|_| q::QueryError::Undecodable("prepared header view"))?;
                    sort.key(id, &view)
                },
            )
            .map_err(shared_query_error)
    }
    #[allow(clippy::too_many_arguments)]
    fn consume_opening_view<V: chessdb::query::MetadataView>(
        &self,
        id: GameId,
        plies: u32,
        view: &mut V,
        prepare_output: impl FnOnce(&mut V) -> Result<()>,
        posting: Option<(u32, Option<u16>)>,
        target: &chessdb::query::ExactPosition,
        fast_root: bool,
        c: &Cancel,
        collector: &mut chessdb_exec::query::ExplorerCollector<'_>,
        scratch: &mut String,
        profile: bool,
        diag: &mut ExplorerExecutionStats,
        header_clock: Option<Instant>,
    ) -> Result<bool> {
        let clock = || profile.then(Instant::now);
        let elapsed = |t: Option<Instant>| t.map_or(0, |t| t.elapsed().as_nanos() as u64);
        let matched = collector
            .matches_header(view, scratch)
            .map_err(shared_query_error)?;
        diag.header_filter_ns += elapsed(header_clock);
        if !matched {
            return Ok(collector.ordered_id_complete());
        }
        diag.metadata_matches += 1;
        let found = if let Some(hit) = posting {
            diag.posting_hits += 1;
            Some(hit)
        } else {
            let t = clock();
            diag.move_records += 1;
            let (start, words) = self.tables.borrowed_moves(self.tx, id, plies)?;
            diag.move_read_ns += elapsed(t);
            if fast_root && start == Start::Standard {
                Some((0, words.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]]))))
            } else {
                let t = clock();
                let mut board = start.board()?;
                let mut found = None;
                for (ply, b) in words.chunks_exact(2).enumerate() {
                    c.check()?;
                    let word = u16::from_le_bytes([b[0], b[1]]);
                    if profile {
                        diag.replayed_positions += 1;
                    }
                    if target.holds(&board) {
                        found = Some((u32::try_from(ply).map_err(bad)?, Some(word)));
                        break;
                    }
                    board
                        .play_checkered(gigachess::Move::from_word(word))
                        .map_err(|_| bad("illegal explorer moves2"))?;
                }
                if found.is_none() {
                    if profile {
                        diag.replayed_positions += 1;
                    }
                    if target.holds(&board) {
                        found = Some((plies, None));
                    }
                }
                diag.replay_ns += elapsed(t);
                found
            }
        };
        if let Some((ply, next)) = found {
            let t = clock();
            prepare_output(view)?;
            collector
                .push(id, ply, next, view)
                .map_err(shared_query_error)?;
            diag.rank_ns += elapsed(t);
        }
        Ok(collector.ordered_id_complete())
    }
    /// Diagnostic unoptimized root scan. Measures stage wall time with
    /// per-record clock overhead, preserving the combined result exactly.
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn shared_opening_root_profile(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        c: &Cancel,
    ) -> Result<(chessdb_exec::query::ExplorerPage, [u64; 8])> {
        use chessdb::query as q;
        use std::time::Instant;
        c.check()?;
        let target = q::ExactPosition::from_board(&gigachess::Board::startpos());
        let snapshot = q::Snapshot {
            source: self.sid.source,
            generation: self.sid.generation,
        };
        let mut collector = chessdb_exec::query::ExplorerCollector::new(
            snapshot,
            query,
            &target,
            request,
            &NativeQueryCapabilities::page(),
        )
        .map_err(shared_query_error)?;
        let mut scratch = String::new();
        let numeric = shared_numeric_header(query);
        let needs_attributes = shared_needs_attributes(query, self.uncertain_text);
        let full_attrs = shared_needs_full_attributes(query);
        // facts, header/filter, move access, board construction, matching,
        // aggregation, ranking, entire wall time.
        let mut ns = [0u64; 8];
        let wall = Instant::now();
        for row in self.tables.header.iter(self.tx).map_err(io)? {
            c.check()?;
            let (k, bytes) = row.map_err(io)?;
            let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
            let t = Instant::now();
            let kind = self.tables.record_kind(self.tx, id)?;
            ns[0] += t.elapsed().as_nanos() as u64;
            if !query.eligibility().accepts(kind) {
                continue;
            }
            let t = Instant::now();
            let mut view = self.shared_header(id, bytes, numeric, false, false)?;
            ns[1] += t.elapsed().as_nanos() as u64;
            if needs_attributes {
                let t = Instant::now();
                view.set_attrs(if full_attrs {
                    self.tables.attributes(self.tx, id)?
                } else {
                    self.tables.indexed_attributes(self.tx, id)?
                });
                ns[0] += t.elapsed().as_nanos() as u64;
            }
            let t = Instant::now();
            let accepted = collector
                .matches_header(&view, &mut scratch)
                .map_err(shared_query_error)?;
            ns[1] += t.elapsed().as_nanos() as u64;
            if !accepted {
                continue;
            }
            let t = Instant::now();
            let (start, words) = self
                .tables
                .borrowed_moves(self.tx, id, view.id_and_plies().1)?;
            ns[2] += t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            let mut board = start.board()?;
            ns[3] += t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            let mut found = None;
            for (ply, b) in words.chunks_exact(2).enumerate() {
                c.check()?;
                let word = u16::from_le_bytes([b[0], b[1]]);
                if target.holds(&board) {
                    found = Some((u32::try_from(ply).map_err(bad)?, Some(word)));
                    break;
                }
                board
                    .play_checkered(gigachess::Move::from_word(word))
                    .map_err(|_| bad("illegal explorer moves2"))?;
            }
            if found.is_none() && target.holds(&board) {
                found = Some((view.id_and_plies().1, None));
            }
            ns[4] += t.elapsed().as_nanos() as u64;
            if let Some((ply, next)) = found {
                if !needs_attributes {
                    let t = Instant::now();
                    view.set_attrs(if full_attrs {
                        self.tables.attributes(self.tx, id)?
                    } else {
                        self.tables.indexed_attributes(self.tx, id)?
                    });
                    ns[0] += t.elapsed().as_nanos() as u64;
                }
                let stages = collector
                    .push_profiled(id, ply, next, &view)
                    .map_err(shared_query_error)?;
                ns[5] += stages[0];
                ns[6] += stages[1];
            }
        }
        c.check()?;
        let result = collector.finish().map_err(shared_query_error)?;
        ns[7] = wall.elapsed().as_nanos() as u64;
        Ok((result, ns))
    }
    /// Return attributed witnesses for one selected record, with no arbitrary
    /// matching board for independent clauses. None is nonmembership;
    /// Some(empty) is a valid selected record with no positive evidence.
    pub fn shared_record_witnesses(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
        c: &Cancel,
    ) -> Result<Option<Vec<chessdb::query::Witness>>> {
        if let Some(res) = occurrence_index::try_record_witnesses(self, id, query, c)? {
            return Ok(res);
        }
        self.shared_record_witnesses_mode(id, query, c, true)
    }
    /// Stream exact ordered occurrence witnesses across the snapshot using
    /// Extended complete-occurrence coverage when available, Balanced
    /// prepared candidate replay otherwise, and exact canonical replay fallback
    /// for all other queries.
    pub fn shared_visit_exact_witnesses(
        &self,
        query: &chessdb::query::Query,
        c: &Cancel,
        mut visit: impl FnMut(GameId, &[chessdb::query::Witness]) -> Result<()>,
    ) -> Result<()> {
        use chessdb::query as q;
        c.check()?;
        let plan =
            chessdb_exec::query::ReplayPlan::new(query, &NativeQueryCapabilities::witnesses())
                .map_err(shared_query_error)?;
        if occurrence_index::try_visit_exact_witnesses(self, query, c, &mut visit)? {
            return Ok(());
        }
        let mut state = plan.state();
        let mut scratch = String::new();
        let numeric = shared_numeric_header(query);
        let attributes = shared_needs_attributes(query, self.uncertain_text);
        let full_attributes = shared_needs_full_attributes(query);
        let mut eval_id = |id: GameId| -> Result<()> {
            c.check()?;
            let bytes = self
                .tables
                .header
                .get(self.tx, &key(id))
                .map_err(io)?
                .ok_or(Error::NotFound)?;
            let view = self.shared_header(id, bytes, numeric, attributes, full_attributes)?;
            if !query
                .eligibility()
                .accepts(self.tables.record_kind(self.tx, id)?)
            {
                return Ok(());
            }
            state.reset();
            if plan.needs_replay() {
                self.replay_shared_record(id, view.id_and_plies().1, &mut state, c, true)?;
            }
            let (truth, ws) = state
                .finish(&view, &mut scratch)
                .map_err(shared_query_error)?;
            c.check()?;
            if truth == q::Truth::Yes {
                visit(id, ws)?;
            }
            Ok(())
        };
        if let q::Expr::Atom(q::RecordAtom::Exists(search)) = query.expression() {
            if let q::Expr::Atom(q::BoardAtom::Exact(target)) = &search.expression {
                if search.window.length() == 1
                    && query.sort() == q::Sort::Id
                    && research_hybrid::visit_ordered_evidence_candidates(
                        self,
                        AccelLane::Prod,
                        target,
                        c,
                        &mut eval_id,
                    )?
                {
                    return Ok(());
                }
            }
        }
        for row in self.tables.header.iter(self.tx).map_err(io)? {
            let (k, _) = row.map_err(io)?;
            eval_id(GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)))?;
        }
        Ok(())
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn shared_record_witnesses_replay_control(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
        c: &Cancel,
    ) -> Result<Option<Vec<chessdb::query::Witness>>> {
        self.shared_record_witnesses_mode(id, query, c, false)
    }
    /// Research-only single exact existential evidence projection.
    /// Keep every unsupported or nonstandard case on canonical replay.
    #[cfg(feature = "research")]
    pub(crate) fn shared_record_witnesses_full_next(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
        c: &Cancel,
    ) -> Result<Option<Vec<chessdb::query::Witness>>> {
        use chessdb::query as q;
        let fallback = || self.shared_record_witnesses(id, query, c);
        if !self.coverage.exact_positions
            || query.eligibility() != q::Eligibility::Games
            || !matches!(
                query.projection(),
                q::Projection::FirstWitnessPerClause | q::Projection::AllWitnesses
            )
        {
            return fallback();
        }
        let q::Expr::Atom(q::RecordAtom::Exists(p)) = query.expression() else {
            return fallback();
        };
        let q::Expr::Atom(q::BoardAtom::Exact(target)) = &p.expression else {
            return fallback();
        };
        if p.window.length() != 1 {
            return fallback();
        }
        c.check()?;
        // Same validation, record existence, identity and eligibility as replay.
        let _plan =
            chessdb_exec::query::ReplayPlan::new(query, &NativeQueryCapabilities::witnesses())
                .map_err(shared_query_error)?;
        let bytes = self
            .tables
            .header
            .get(self.tx, &key(id))
            .map_err(io)?
            .ok_or(Error::NotFound)?;
        let view = self.shared_header(
            id,
            bytes,
            shared_numeric_header(query),
            shared_needs_attributes(query, self.uncertain_text),
            shared_needs_full_attributes(query),
        )?;
        if !query
            .eligibility()
            .accepts(self.tables.record_kind(self.tx, id)?)
        {
            return Ok(None);
        }
        let (start, _) = self
            .tables
            .borrowed_moves(self.tx, id, view.id_and_plies().1)?;
        if start != Start::Standard {
            return fallback();
        }
        let labels = q::MoveLabels::new(&gigachess::Board::startpos());
        let index = Lmdb {
            table: self.tables.index,
            tx: self.tx,
        };
        let mut result = Vec::new();
        let mut charged = 0usize;
        let first = query.projection() == q::Projection::FirstWitnessPerClause;
        mutable::visit_shared_exact_groups(
            &index,
            self,
            target,
            c,
            id.0.checked_sub(1).map(GameId),
            |hits| {
                if hits[0].game != id {
                    return Ok(false);
                }
                for h in hits {
                    c.check()?;
                    if p.window.scope() == q::VariationScope::Mainline && !h.variation.is_empty() {
                        continue;
                    }
                    let label = labels.at(h.ply, p.window.numbering());
                    if !(u32::from(p.window.first())..=u32::from(p.window.last())).contains(&label)
                    {
                        continue;
                    }
                    let w = q::Witness {
                        clause: 0,
                        game: chessdb::GameId(id.0),
                        variation: h.variation.clone(),
                        ply: h.ply,
                        next: h.next,
                        start_ply: h.ply,
                    };
                    if first {
                        if result.first().is_none_or(|old: &q::Witness| {
                            (&w.variation, w.ply, w.next) < (&old.variation, old.ply, old.next)
                        }) {
                            result.clear();
                            result.push(w);
                        }
                    } else {
                        charged = charged
                            .checked_add(std::mem::size_of::<q::Witness>() + w.variation.len() * 4)
                            .ok_or_else(|| shared_query_error(q::QueryError::ResourceLimit))?;
                        if charged > q::MAX_WITNESS_BYTES {
                            return Err(shared_query_error(q::QueryError::ResourceLimit));
                        }
                        result.push(w);
                    }
                }
                Ok(false)
            },
        )?;
        c.check()?;
        result.sort_unstable_by(|a, b| {
            (&a.variation, a.ply, a.next, a.clause).cmp(&(&b.variation, b.ply, b.next, b.clause))
        });
        Ok((!result.is_empty()).then_some(result))
    }
    // Cross-record evidence experiment. Stream complete, ordered witness
    // groups; never retain an unbounded corpus-wide occurrence vector.
    // mode 0: canonical replay; 1: Adaptive candidate stream + replay;
    // mode 2: certified Full exact occurrence stream.
    #[cfg(feature = "research")]
    pub(crate) fn shared_visit_exact_witnesses_screen(
        &self,
        query: &chessdb::query::Query,
        mode: u8,
        c: &Cancel,
        mut visit: impl FnMut(GameId, &[chessdb::query::Witness]) -> Result<()>,
    ) -> Result<bool> {
        use chessdb::query as q;
        c.check()?;
        let plan =
            chessdb_exec::query::ReplayPlan::new(query, &NativeQueryCapabilities::witnesses())
                .map_err(shared_query_error)?;
        let q::Expr::Atom(q::RecordAtom::Exists(p)) = query.expression() else {
            return Err(Error::Unsupported("evidence screen expression"));
        };
        let q::Expr::Atom(q::BoardAtom::Exact(target)) = &p.expression else {
            return Err(Error::Unsupported("evidence screen target"));
        };
        if query.eligibility() != q::Eligibility::Games
            || query.projection() != q::Projection::AllWitnesses
            || query.sort() != q::Sort::Id
            || p.window.length() != 1
        {
            return Err(Error::Unsupported("evidence screen scope"));
        }
        if mode == 2 {
            let domain = NativeDomain::get(self.tables, self.tx, self.sid)?;
            if !self.coverage.exact_positions || !domain.standard() || !domain.all_games() {
                return Ok(false);
            }
            let labels = q::MoveLabels::new(&gigachess::Board::startpos());
            let index = Lmdb {
                table: self.tables.index,
                tx: self.tx,
            };
            mutable::visit_shared_exact_groups(&index, self, target, c, None, |hits| {
                let id = hits[0].game;
                let mut ws = Vec::new();
                let mut charged = 0usize;
                for h in hits {
                    c.check()?;
                    if p.window.scope() == q::VariationScope::Mainline && !h.variation.is_empty() {
                        continue;
                    }
                    let label = labels.at(h.ply, p.window.numbering());
                    if !(u32::from(p.window.first())..=u32::from(p.window.last())).contains(&label)
                    {
                        continue;
                    }
                    charged = charged
                        .checked_add(std::mem::size_of::<q::Witness>() + h.variation.len() * 4)
                        .ok_or_else(|| shared_query_error(q::QueryError::ResourceLimit))?;
                    if charged > q::MAX_WITNESS_BYTES {
                        return Err(shared_query_error(q::QueryError::ResourceLimit));
                    }
                    ws.push(q::Witness {
                        clause: 0,
                        game: chessdb::GameId(id.0),
                        variation: h.variation.clone(),
                        ply: h.ply,
                        next: h.next,
                        start_ply: h.ply,
                    });
                }
                ws.sort_unstable_by(|a, b| {
                    (&a.variation, a.ply, a.next, a.clause).cmp(&(
                        &b.variation,
                        b.ply,
                        b.next,
                        b.clause,
                    ))
                });
                if !ws.is_empty() {
                    visit(id, &ws)?;
                }
                Ok(true)
            })?;
            c.check()?;
            return Ok(true);
        }
        if mode == 4 {
            // Same admitted single exact query, but compile once and reuse
            // replay state across candidates. Each record still gets its own
            // reset, header, eligibility, move frame and complete verification.
            let mut state = plan.state();
            let mut scratch = String::new();
            let numeric = shared_numeric_header(query);
            let attributes = shared_needs_attributes(query, self.uncertain_text);
            let full_attributes = shared_needs_full_attributes(query);
            return research_hybrid::visit_ordered_evidence_candidates(
                self,
                AccelLane::Research,
                target,
                c,
                |id| {
                    c.check()?;
                    let bytes = self
                        .tables
                        .header
                        .get(self.tx, &key(id))
                        .map_err(io)?
                        .ok_or(Error::NotFound)?;
                    let view =
                        self.shared_header(id, bytes, numeric, attributes, full_attributes)?;
                    if !query
                        .eligibility()
                        .accepts(self.tables.record_kind(self.tx, id)?)
                    {
                        return Ok(());
                    }
                    state.reset();
                    if plan.needs_replay() {
                        self.replay_shared_record(id, view.id_and_plies().1, &mut state, c, true)?;
                    }
                    let (truth, ws) = state
                        .finish(&view, &mut scratch)
                        .map_err(shared_query_error)?;
                    c.check()?;
                    if truth == q::Truth::Yes {
                        visit(id, ws)?;
                    }
                    Ok(())
                },
            );
        }
        let mut evaluate = |id| {
            c.check()?;
            if let Some(ws) = self.shared_record_witnesses_mode(id, query, c, mode != 0)? {
                visit(id, &ws)?;
            }
            Ok(())
        };
        if mode == 1 {
            return research_hybrid::visit_ordered_evidence_candidates(
                self,
                AccelLane::Research,
                target,
                c,
                evaluate,
            );
        }
        if mode != 0 {
            return Err(Error::Invalid("evidence screen mode".into()));
        }
        for row in self.tables.header.iter(self.tx).map_err(io)? {
            let (k, _) = row.map_err(io)?;
            evaluate(GameId(u64::from_be_bytes(k.try_into().map_err(bad)?)))?;
        }
        Ok(true)
    }
    pub(crate) fn shared_record_witnesses_mode(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
        c: &impl QueryCancel,
        reuse_material: bool,
    ) -> Result<Option<Vec<chessdb::query::Witness>>> {
        use chessdb::query as q;
        c.check()?;
        let plan =
            chessdb_exec::query::ReplayPlan::new(query, &NativeQueryCapabilities::witnesses())
                .map_err(shared_query_error)?;
        let bytes = self
            .tables
            .header
            .get(self.tx, &key(id))
            .map_err(io)?
            .ok_or(Error::NotFound)?;
        let view = self.shared_header(
            id,
            bytes,
            shared_numeric_header(query),
            shared_needs_attributes(query, self.uncertain_text),
            shared_needs_full_attributes(query),
        )?;
        if !query
            .eligibility()
            .accepts(self.tables.record_kind(self.tx, id)?)
        {
            return Ok(None);
        }
        let mut state = plan.state();
        if plan.needs_replay() {
            self.replay_shared_record(id, view.id_and_plies().1, &mut state, c, reuse_material)?;
        }
        let predicates = plan.annotation_predicates();
        let stats = AnnotationStats::default();
        let annotation_view = query
            .references_annotations()
            .then(|| AnnotationRecordView {
                pinned: self,
                header: &view,
                cancel: c,
                predicates: &predicates,
                cache: std::cell::Cell::new(None),
                stats: &stats,
                optimize: true,
            });
        let (truth, witnesses) = self
            .finish_shared_record(
                &mut state,
                &view,
                &mut String::new(),
                annotation_view.as_ref(),
            )
            .map_err(shared_query_error)?;
        c.check()?;
        Ok((truth == q::Truth::Yes).then(|| witnesses.to_vec()))
    }
    fn replay_shared_record(
        &self,
        id: GameId,
        plies: u32,
        state: &mut chessdb_exec::query::ReplayState<'_>,
        c: &impl QueryCancel,
        reuse_material: bool,
    ) -> Result<u64> {
        let (start, words) = self.tables.borrowed_moves(self.tx, id, plies)?;
        self.replay_shared_words(id, start, words, state, c, reuse_material)
    }
    fn replay_shared_words(
        &self,
        id: GameId,
        start: Start,
        words: &[u8],
        state: &mut chessdb_exec::query::ReplayState<'_>,
        c: &impl QueryCancel,
        reuse_material: bool,
    ) -> Result<u64> {
        use chessdb::query::MoveLabels;
        let board = start.board()?;
        let mut branches = SharedBranches::default();
        if state.needs_variations() {
            let mut count = 0usize;
            self.visit_borrowed_variations(id, c, |path, words| {
                count += 1;
                if count > 100_000 {
                    return Err(Error::Invalid("shared variation descriptor limit".into()));
                }
                let n = path.len();
                branches.entry(path[..n - 2].to_vec()).or_default().push((
                    path[n - 2],
                    path[n - 1],
                    words,
                ));
                Ok(())
            })?;
        }
        let mut walk = SharedWalk {
            id,
            labels: MoveLabels::new(&board),
            state,
            c,
            branches,
            reuse_material,
            observed: 0,
        };
        walk.line(board, words, 0, &mut Vec::new())?;
        c.check()?;
        Ok(walk.observed)
    }
    pub fn visit_records(
        &self,
        c: &Cancel,
        mut visit: impl FnMut(PlayableRecord) -> Result<()>,
    ) -> Result<()> {
        for row in self.tables.header.iter(self.tx).map_err(io)? {
            c.check()?;
            let (k, _) = row.map_err(io)?;
            let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
            visit(self.playable_record(id, c)?)?;
        }
        c.check()
    }
    pub(crate) fn stream_records<V>(
        &self,
        scope: Eligibility,
        c: &Cancel,
        mut visit: impl FnMut(
            chessdb::read::ReadRecord<chessdb::read::StoredLogicalCoverage>,
        ) -> std::result::Result<(), V>,
    ) -> std::result::Result<chessdb::read::RecordCatalogue, chessdb::read::VisitError<Error, V>>
    {
        use chessdb::read::{ReadRecord, RecordCatalogue, StoredLogicalCoverage, VisitError};
        if !matches!(
            scope,
            Eligibility::Games | Eligibility::Analysis | Eligibility::GamesAndAnalysis
        ) {
            return Err(VisitError::Request(Error::Unsupported(
                "requested scope has no playable body stream",
            )));
        }
        c.check().map_err(VisitError::Driver)?;
        let mut catalogue = RecordCatalogue::default();
        for row in self
            .tables
            .header
            .iter(self.tx)
            .map_err(io)
            .map_err(VisitError::Driver)?
        {
            c.check().map_err(VisitError::Driver)?;
            let (k, _) = row.map_err(io).map_err(VisitError::Driver)?;
            let id = GameId(u64::from_be_bytes(
                k.try_into().map_err(bad).map_err(VisitError::Driver)?,
            ));
            let record = if scope == Eligibility::GamesAndAnalysis {
                Some(self.playable_record(id, c).map_err(VisitError::Driver)?)
            } else {
                None
            };
            let kind = match &record {
                Some(r) => r.attributes.kind,
                None => self
                    .tables
                    .record_kind(self.tx, id)
                    .map_err(VisitError::Driver)?,
            };
            if !Eligibility::GamesAndAnalysis.accepts(kind) {
                return Err(VisitError::Driver(Error::Corrupt(
                    "nonplayable stored record".into(),
                )));
            }
            catalogue.observe(kind).map_err(VisitError::Driver)?;
            if scope.accepts(kind) {
                let record = match record {
                    Some(r) => r,
                    None => self.playable_record(id, c).map_err(VisitError::Driver)?,
                };
                visit(ReadRecord {
                    record,
                    coverage: StoredLogicalCoverage,
                    state: chessdb::lifecycle::RecordState::Active,
                })
                .map_err(VisitError::Visitor)?;
                catalogue.delivered().map_err(VisitError::Driver)?;
            }
        }
        c.check().map_err(VisitError::Driver)?;
        Ok(catalogue)
    }
    #[cfg_attr(not(any(test, feature = "research")), allow(dead_code))]
    pub fn high_water(&self) -> Result<u64> {
        Ok(self.tables.state(self.tx)?.1.saturating_sub(1))
    }
    /// Allocated live B-tree pages (excludes shared freelist and meta pages).
    pub fn physical_table_bytes(&self) -> Result<BTreeMap<&'static str, u64>> {
        let mut result = BTreeMap::new();
        for (name, table) in [
            ("meta", self.tables.meta),
            ("headers", self.tables.header),
            ("moves", self.tables.moves),
            ("annotations", self.tables.ann),
            ("variation-moves", self.tables.variations),
            ("entity-names", self.tables.dictionary),
            ("position-index", self.tables.index),
            ("secondary", self.tables.secondary),
            ("fragment-summary", self.tables.summary),
            ("record-facts", self.tables.facts),
        ] {
            let st = table.stat(self.tx).map_err(io)?;
            result.insert(
                name,
                (st.branch_pages + st.leaf_pages + st.overflow_pages) as u64
                    * u64::from(st.page_size),
            );
        }
        Ok(result)
    }
    #[cfg(test)]
    pub fn summary_bytes(&self) -> Result<u64> {
        let mut n = 0u64;
        for row in self.tables.summary.iter(self.tx).map_err(io)? {
            let (_, v) = row.map_err(io)?;
            n += v.len() as u64;
        }
        Ok(n)
    }
    #[cfg(test)]
    pub fn duplicates(&self, g: &Game, c: &Cancel) -> Result<Vec<GameId>> {
        use std::ops::Bound;
        let mut normalized = g.clone();
        normalized.header.id = GameId(0);
        if !self.coverage.metadata {
            let mut out = vec![];
            for id in self.tables.ids(self.tx)? {
                c.check()?;
                let mut candidate = self.game(id, c)?;
                candidate.header.id = GameId(0);
                if candidate == normalized {
                    out.push(id);
                }
            }
            return Ok(out);
        }
        let prefix =
            crate::metadata_index::duplicate_prefix(&crate::encode_storage(g).map_err(io)?)
                .map_err(io)?;
        let mut hi = prefix.clone();
        while let Some(b) = hi.pop() {
            if b != 255 {
                hi.push(b + 1);
                break;
            }
        }
        let mut out = Vec::new();
        for row in self
            .tables
            .secondary
            .range(
                self.tx,
                &(
                    Bound::Included(prefix.as_slice()),
                    Bound::Excluded(hi.as_slice()),
                ),
            )
            .map_err(io)?
        {
            c.check()?;
            let (k, _) = row.map_err(io)?;
            let id = crate::metadata_index::key_id(k).map_err(io)?;
            let mut candidate = self.game(id, c)?;
            candidate.header.id = GameId(0);
            if candidate == normalized {
                out.push(id);
            }
        }
        Ok(out)
    }
    pub fn mutation_receipt(&self, key: MutationKey) -> Result<Option<CommitReceipt>> {
        let (_, next, _, _) = self.tables.state(self.tx)?;
        self.tables
            .meta
            .get(self.tx, &receipt_key(key))
            .map_err(io)?
            .map(|bytes| parse_receipt(bytes, self.sid, next).map(|(_, receipt)| receipt))
            .transpose()
    }
    #[cfg(feature = "research")]
    pub(crate) fn research_hybrid_memberships(
        &self,
        target: &Start,
        c: &Cancel,
    ) -> Result<Option<Vec<GameId>>> {
        research_hybrid::memberships(self, AccelLane::Research, target, c)
    }
    #[cfg(feature = "research")]
    pub(crate) fn research_hybrid_hot_count(&self) -> Result<usize> {
        research_hybrid::hot_count(self, AccelLane::Research)
    }
    #[cfg(feature = "research")]
    pub(crate) fn verify_research_hybrid(&self, c: &Cancel) -> Result<usize> {
        research_hybrid::verify(self, AccelLane::Research, c)
    }
    #[cfg(feature = "research")]
    pub(crate) fn verify_research_summary(&self, c: &Cancel) -> Result<usize> {
        research_summary::verify(self, AccelLane::Research, c)
    }
    #[cfg(feature = "research")]
    pub(crate) fn verify_research_metadata(&self, c: &Cancel) -> Result<usize> {
        research_metadata::verify(self, AccelLane::Research, c)
    }
    pub fn verify(&self, c: &Cancel) -> Result<usize> {
        let (_, next, _, _) = self.tables.state(self.tx)?;
        for row in self.tables.meta.iter(self.tx).map_err(io)? {
            c.check()?;
            let (key, bytes) = row.map_err(io)?;
            if key.starts_with(RECEIPT_PREFIX) {
                if key.len() != RECEIPT_PREFIX.len() + 16 {
                    return Err(bad("mutation receipt key"));
                }
                parse_receipt(bytes, self.sid, next)?;
            }
        }
        if !self.coverage.exact_positions
            && self.tables.index.stat(self.tx).map_err(io)?.entries != 0
            || !self.coverage.metadata
                && self.tables.secondary.stat(self.tx).map_err(io)?.entries != 0
        {
            return Err(bad("disabled index contains records"));
        }
        let mut n = 0;
        let mut digest = [0u8; 32];
        let native_domain = NativeDomain::get(self.tables, self.tx, self.sid)?;
        let mut root_stats = BTreeMap::new();
        for id in self.tables.ids(self.tx)? {
            c.check()?;
            if id.0 == 0 || id.0 >= next {
                return Err(bad("record ID outside allocation domain"));
            }
            let g = self.game(id, c)?;
            projection::validate_game(&g, c)?;
            native_domain.validate(&g, self.tables.record_kind(self.tx, id)?)?;
            if native_domain.root_stats() {
                native_query::verify_root_game(
                    &mut root_stats,
                    &g,
                    self.tables.attributes(self.tx, id)?.as_ref(),
                )?;
            }
            if self.narrow_rating_domain && !narrow_ratings(&g.header) {
                return Err(bad("incorrect narrow rating domain marker"));
            }
            if let Some(a) = self.tables.attributes(self.tx, id)? {
                if a.uncertain_text() && !self.uncertain_text {
                    return Err(bad("missing uncertain text marker"));
                }
                if a.is_extended() && !self.extended {
                    return Err(bad("extended facts without format marker"));
                }
                a.validate_playable(&g)?;
            }
            if self.summaries.enabled() {
                let expected = self.summaries.encode_game(&g, c)?;
                if self.tables.summary.get(self.tx, &key(id)).map_err(io)?
                    != Some(expected.as_slice())
                {
                    return Err(bad("fragment summary semantic mismatch"));
                }
            }
            let encoded = crate::encode_storage(&g).map_err(io)?;
            xor_record(&mut digest, 0, &key(id), &encoded);
            n += 1;
        }
        native_domain.verify_root(self.tables, self.tx, &root_stats, c)?;
        let (_, _, expected, expected_index) = self.tables.state(self.tx)?;
        if digest != expected {
            return Err(bad("game content digest mismatch"));
        }
        let mut index_digest = [0u8; 32];
        for (domain, table) in [
            (1, self.tables.index),
            (2, self.tables.secondary),
            (3, self.tables.summary),
            (4, self.tables.facts),
            (5, self.tables.dictionary),
        ] {
            for row in table.iter(self.tx).map_err(io)? {
                c.check()?;
                let (k, v) = row.map_err(io)?;
                if domain == 4 && self.tables.header.get(self.tx, k).map_err(io)?.is_none() {
                    return Err(bad("orphan record facts"));
                }
                xor_record(&mut index_digest, domain, k, v);
            }
        }
        if index_digest != expected_index {
            return Err(bad("index content digest mismatch"));
        }
        for table in [self.tables.ann, self.tables.variations] {
            for row in table.iter(self.tx).map_err(io)? {
                c.check()?;
                let (k, v) = row.map_err(io)?;
                if v.is_empty() || self.tables.header.get(self.tx, k).map_err(io)?.is_none() {
                    return Err(bad("orphan or empty sparse record"));
                }
            }
        }
        let mut names = 0usize;
        for row in self.tables.dictionary.iter(self.tx).map_err(io)? {
            c.check()?;
            let (k, v) = row.map_err(io)?;
            match k.first() {
                Some(b'i') if k.len() == 5 => {
                    let id = u32::from_be_bytes(k[1..].try_into().unwrap());
                    let mut lookup = vec![b'n'];
                    lookup.extend(Sha256::digest(v));
                    if id == 0
                        || self.tables.dictionary.get(self.tx, &lookup).map_err(io)?
                            != Some(id.to_le_bytes().as_slice())
                    {
                        return Err(bad("dictionary reverse mismatch"));
                    }
                    names += 1;
                }
                Some(b'n') if k.len() == 33 && v.len() == 4 => {}
                _ => return Err(bad("dictionary record shape")),
            }
        }
        if self.tables.dictionary.stat(self.tx).map_err(io)?.entries != names * 2 {
            return Err(bad("dictionary cardinality"));
        }
        for table in [self.tables.moves] {
            if table.stat(self.tx).map_err(io)?.entries != n {
                return Err(bad("split table count"));
            }
        }
        if self.tables.summary.stat(self.tx).map_err(io)?.entries
            != if self.summaries.enabled() { n } else { 0 }
        {
            return Err(bad("fragment summary count"));
        }
        opening_cache::verify(self.tables, self.tx, self.sid, c)?;
        if let Some(raw) = self
            .tables
            .meta
            .get(self.tx, PROFILE_DESCRIPTOR_KEY)
            .map_err(io)?
        {
            let (profile, generation) = decode_profile_descriptor(raw)?;
            if generation == self.sid.generation {
                match profile.profile {
                    StorageProfile::Compact => {}
                    StorageProfile::Balanced => {
                        if research_hybrid::verify(self, AccelLane::Prod, c)? != n {
                            return Err(bad("balanced hybrid count mismatch"));
                        }
                        if research_metadata::verify(self, AccelLane::Prod, c)? != n {
                            return Err(bad("balanced metadata count mismatch"));
                        }
                    }
                    StorageProfile::Extended => {
                        if research_hybrid::verify(self, AccelLane::Prod, c)? != n {
                            return Err(bad("extended balanced hybrid count mismatch"));
                        }
                        if research_metadata::verify(self, AccelLane::Prod, c)? != n {
                            return Err(bad("extended balanced metadata count mismatch"));
                        }
                        if occurrence_index::verify(self, c)? != n {
                            return Err(bad("extended occurrence count mismatch"));
                        }
                    }
                }
                if profile.material_bounds
                    && research_summary::verify(self, AccelLane::Prod, c)? != n
                {
                    return Err(bad("material bounds count mismatch"));
                }
            }
        }
        Ok(n)
    }
}
pub(crate) struct UnifiedLab {
    env: Env,
    tables: Tables,
    gate: Gate,
    map_bytes: usize,
    read_only: bool,
}
impl UnifiedLab {
    /// Trusted lab fixtures only. Checksummed files are explicitly rejected
    /// before native open. No arbitrary/untrusted database file parsing claim.
    #[cfg(test)]
    pub(crate) fn open(path: &Path, scratch: &Path, create: Option<[u8; 16]>) -> Result<Self> {
        Self::open_inner(
            path,
            scratch,
            create,
            false,
            MAP_BYTES,
            false,
            SummaryMode::SparseEarlyTerminal,
        )
    }
    /// The caller exclusively created an empty, correctly configured native
    /// environment, e.g. using official mdb_env_set_pagesize before open.
    #[allow(dead_code)]
    pub(crate) fn initialize_precreated_empty(
        path: &Path,
        scratch: &Path,
        source: [u8; 16],
    ) -> Result<Self> {
        Self::open_inner(
            path,
            scratch,
            Some(source),
            true,
            MAP_BYTES,
            false,
            SummaryMode::SparseEarlyTerminal,
        )
    }
    #[allow(dead_code)]
    pub(crate) fn open_with_map(
        path: &Path,
        scratch: &Path,
        create: Option<[u8; 16]>,
        map_bytes: usize,
    ) -> Result<Self> {
        Self::open_inner(
            path,
            scratch,
            create,
            false,
            map_bytes,
            false,
            SummaryMode::SparseEarlyTerminal,
        )
    }
    /// Native read-only access to an existing, trusted qualification image.
    /// A writable lock-file directory is still required.
    #[cfg(test)]
    pub(crate) fn open_readonly(path: &Path, scratch: &Path, map_bytes: usize) -> Result<Self> {
        Self::open_inner(
            path,
            scratch,
            None,
            false,
            map_bytes,
            true,
            SummaryMode::SparseEarlyTerminal,
        )
    }
    /// Explicit A/B physical baseline: create with or without summary records.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn create_profile(
        path: &Path,
        scratch: &Path,
        source: [u8; 16],
        map_bytes: usize,
        summaries: bool,
    ) -> Result<Self> {
        Self::create_summary_profile(
            path,
            scratch,
            source,
            map_bytes,
            if summaries {
                SummaryMode::Full
            } else {
                SummaryMode::Off
            },
        )
    }
    #[cfg(test)]
    fn create_summary_profile(
        path: &Path,
        scratch: &Path,
        source: [u8; 16],
        map_bytes: usize,
        summaries: SummaryMode,
    ) -> Result<Self> {
        Self::open_inner(
            path,
            scratch,
            Some(source),
            false,
            map_bytes,
            false,
            summaries,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn open_inner(
        path: &Path,
        _scratch: &Path,
        create: Option<[u8; 16]>,
        precreated: bool,
        map_bytes: usize,
        read_only: bool,
        summaries_on_create: SummaryMode,
    ) -> Result<Self> {
        Self::open_configured_inner(
            path,
            create,
            precreated,
            map_bytes,
            read_only,
            summaries_on_create,
            None,
            Duration::from_secs(5),
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn open_configured_inner(
        path: &Path,
        create: Option<[u8; 16]>,
        precreated: bool,
        map_bytes: usize,
        read_only: bool,
        summaries_on_create: SummaryMode,
        coverage_on_create: Option<IndexOptions>,
        max_read_age: Duration,
    ) -> Result<Self> {
        require_official_runtime()?;
        if read_only && create.is_some() {
            return Err(Error::ReadOnly);
        }
        if create.is_some() && !precreated {
            create_native_file(path, map_bytes)?;
        } else {
            let mut f = std::fs::File::open(path).map_err(io)?;
            f.seek(SeekFrom::Start(4094)).map_err(io)?;
            let mut marker = [0; 2];
            f.read_exact(&mut marker).map_err(io)?;
            if marker != [0, 0] {
                return Err(bad("checksummed file not qualified"));
            }
        }
        let gate = Gate::new(Limits {
            readers: 16,
            queued_writers: 8,
            max_read_age,
            max_retained_growth: 64 * 1024 * 1024,
        })
        .map_err(admission)?;
        // Exclusive generation file ownership by application; no truncation while mapped.
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(map_bytes)
                .max_dbs(10)
                .max_readers(32)
                .flags(
                    EnvFlags::NO_SUB_DIR
                        | if read_only {
                            EnvFlags::READ_ONLY
                        } else {
                            EnvFlags::empty()
                        },
                )
                .open(path)
        }
        .map_err(io)?;
        if env.stat().page_size != 4096 {
            return Err(bad("not a qualified 4 KiB native file"));
        }
        let tables = if let Some(source) = create {
            if env.stat().entries != 0 {
                return Err(bad("precreated database is not empty"));
            }
            let mut t = env.write_txn().map_err(io)?;
            let tables = Tables::create(&env, &mut t)?;
            let sid = Snapshot {
                source,
                generation: 0,
            };
            tables
                .meta
                .put(&mut t, b"state", &meta_bytes(sid, 1, [0; 32], [0; 32]))
                .map_err(io)?;
            NativeDomain::empty().put(tables, &mut t, sid)?;
            tables
                .meta
                .put(&mut t, b"narrow-rating-domain", &[1])
                .map_err(io)?;
            tables
                .meta
                .put(&mut t, b"summary-mode", &[summaries_on_create as u8])
                .map_err(io)?;
            tables
                .meta
                .put(
                    &mut t,
                    b"index-coverage",
                    &[coverage_on_create.map_or(3, |coverage| coverage.flags())],
                )
                .map_err(io)?;
            tables
                .meta
                .put(
                    &mut t,
                    PROFILE_DESCRIPTOR_KEY,
                    &encode_profile_descriptor(ProfileOptions::COMPACT, sid.generation),
                )
                .map_err(io)?;
            t.commit().map_err(io)?;
            tables
        } else {
            let t = env.read_txn().map_err(io)?;
            let meta = env
                .open_database::<Bytes, Bytes>(&t, Some("meta"))
                .map_err(io)?
                .ok_or_else(|| bad("missing meta"))?;
            parse_meta(
                meta.get(&t, b"state")
                    .map_err(io)?
                    .ok_or_else(|| bad("missing state"))?,
            )?;
            let tables = Tables::open(&env, &t)?;
            tables.coverage(&t)?;
            let raw = tables
                .meta
                .get(&t, PROFILE_DESCRIPTOR_KEY)
                .map_err(io)?
                .ok_or(Error::Unsupported(
                    "missing PlyByte 0.3.0 format descriptor",
                ))?;
            decode_profile_descriptor(raw)?;
            occurrence_index::validate_on_open(tables, &t)?;
            t.commit().map_err(io)?;
            tables
        };
        Ok(Self {
            env,
            tables,
            gate,
            map_bytes,
            read_only,
        })
    }
    pub(crate) fn open_configured(
        path: &Path,
        create: Option<([u8; 16], IndexOptions)>,
        read_only: bool,
        map_bytes: usize,
        max_read_age: Duration,
    ) -> Result<Self> {
        let (source, coverage) = match create {
            Some((id, c)) => (Some(id), Some(c)),
            None => (None, None),
        };
        let summaries = if coverage.is_some_and(|c| !c.advanced_search) {
            SummaryMode::Off
        } else {
            SummaryMode::SparseEarlyTerminal
        };
        Self::open_configured_inner(
            path,
            source,
            false,
            map_bytes,
            read_only,
            summaries,
            coverage,
            max_read_age,
        )
    }
    /// Initialize a file exclusively created with the official native 4 KiB
    /// page-size API. Only the public native bootstrap calls this entry.
    pub(crate) fn initialize_configured(
        path: &Path,
        source: [u8; 16],
        coverage: IndexOptions,
        map_bytes: usize,
        max_read_age: Duration,
    ) -> Result<Self> {
        let summary = if coverage.advanced_search {
            SummaryMode::SparseEarlyTerminal
        } else {
            SummaryMode::Off
        };
        Self::open_configured_inner(
            path,
            Some(source),
            true,
            map_bytes,
            false,
            summary,
            Some(coverage),
            max_read_age,
        )
    }
    fn allocated(&self) -> u64 {
        (self.env.info().last_page_number as u64 + 1) * u64::from(self.env.stat().page_size)
    }
    pub fn read<T>(&self, f: impl FnOnce(&Pinned<'_>, &Cancel) -> Result<T>) -> Result<T> {
        self.read_with_cancel(&Cancel::default(), f)
    }
    pub fn read_with_cancel<T>(
        &self,
        caller: &Cancel,
        f: impl FnOnce(&Pinned<'_>, &Cancel) -> Result<T>,
    ) -> Result<T> {
        caller.check()?;
        // Acquire lease before native transaction, drop native transaction first.
        let mut lease = self
            .gate
            .read(
                Snapshot {
                    source: [0; 16],
                    generation: 0,
                },
                self.allocated(),
                Instant::now(),
            )
            .map_err(admission)?;
        let t = self.env.read_txn().map_err(io)?;
        let (sid, next_id, _, _) = self.tables.state(&t)?;
        lease.snapshot = sid;
        let (coverage, summaries) = self.tables.coverage(&t)?;
        let cancel = lease.cancellation().linked(caller);
        let result = f(
            &Pinned {
                tables: self.tables,
                tx: &t,
                sid,
                next_id,
                count_cache: std::sync::OnceLock::new(),
                native_domain_cache: std::sync::OnceLock::new(),
                coverage,
                summaries,
                extended: self.tables.extended(&t)?,
                uncertain_text: self.tables.uncertain_text(&t)?,
                narrow_rating_domain: self.tables.narrow_rating_domain(&t)?,
            },
            &cancel,
        );
        lease.check(Instant::now()).map_err(|_| Error::Cancelled)?;
        caller.check()?;
        drop(t);
        drop(lease);
        result
    }
    pub fn apply(
        &self,
        expected: Snapshot,
        changes: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<(Snapshot, Vec<GameId>)> {
        let (sid, ids, _) = self.apply_measured(expected, changes, cancel)?;
        Ok((sid, ids))
    }
    /// Counts actual changed logical records. Native page writes are separate.
    pub fn apply_measured(
        &self,
        expected: Snapshot,
        changes: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<(Snapshot, Vec<GameId>, MutationStats)> {
        self.apply_inner(expected, changes, None, cancel)
    }
    pub fn apply_idempotent(
        &self,
        expected: Snapshot,
        key: MutationKey,
        changes: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<CommitReceipt> {
        let (snapshot, inserted, _) = self.apply_inner(expected, changes, Some(key), cancel)?;
        Ok(CommitReceipt { snapshot, inserted })
    }
    fn apply_inner(
        &self,
        expected: Snapshot,
        changes: Vec<Mutation>,
        request_key: Option<MutationKey>,
        cancel: &Cancel,
    ) -> Result<(Snapshot, Vec<GameId>, MutationStats)> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        cancel.check()?;
        if changes.is_empty() || changes.len() > MAX_BATCH {
            return Err(Error::Invalid("batch size".into()));
        }
        let request = request_key
            .map(|key| {
                request_digest(expected, &changes, cancel).map(|digest| (receipt_key(key), digest))
            })
            .transpose()?;
        let ticket = self.gate.enqueue().map_err(admission)?;
        // Admission estimate, not a hard native page bound. LMDB enforces map size.
        // Large imports cannot retain old snapshots through this gate.
        let reserve = (changes.len() as u64)
            .saturating_mul(4 * 1024 * 1024)
            .min(self.map_bytes as u64);
        ticket
            .try_start(self.allocated(), reserve, Instant::now())
            .map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, mut next, mut digest, mut index_digest) = self.tables.state(&t)?;
        if let Some((key, fingerprint)) = &request {
            if let Some(bytes) = self.tables.meta.get(&t, key).map_err(io)? {
                let (original, receipt) = parse_receipt(bytes, sid, next)?;
                if original != *fingerprint {
                    return Err(Error::Conflict);
                }
                cancel.check()?;
                return Ok((receipt.snapshot, receipt.inserted, MutationStats::default()));
            }
        }
        if sid != expected {
            return Err(Error::Conflict);
        }
        let (coverage, summaries) = self.tables.coverage(&t)?;
        let mut opening = opening_cache::seal(self.tables, &t, sid)?;
        let prod_profile = self.tables.profile_descriptor(&t, sid)?;
        let mut prod_hybrid = research_hybrid::seal(self.tables, &t, sid, AccelLane::Prod)?;
        let mut prod_metadata = research_metadata::seal(self.tables, &t, sid, AccelLane::Prod)?;
        let mut prod_summary = research_summary::seal(self.tables, &t, sid, AccelLane::Prod)?;
        let mut prod_occ = occurrence_index::seal(self.tables, &t, sid)?;
        #[cfg(feature = "research")]
        let mut hybrid = research_hybrid::seal(self.tables, &t, sid, AccelLane::Research)?;
        #[cfg(feature = "research")]
        let mut packed_metadata =
            research_metadata::seal(self.tables, &t, sid, AccelLane::Research)?;
        #[cfg(feature = "research")]
        let mut compact_summary =
            research_summary::seal(self.tables, &t, sid, AccelLane::Research)?;
        let mut native_domain = NativeDomain::get(self.tables, &t, sid)?;
        let mut rating_exception = false;
        let mut inserted = Vec::new();
        let mut stats = MutationStats::default();
        let mut extended = false;
        for change in changes {
            cancel.check()?;
            let (old, new, new_attrs, explicit) = match change {
                Mutation::Insert(mut g) => {
                    g.header.id = GameId(next);
                    next = next
                        .checked_add(1)
                        .ok_or_else(|| Error::Invalid("ID exhaustion".into()))?;
                    inserted.push(g.header.id);
                    (None, Some(g), None, false)
                }
                Mutation::InsertRecord(mut r) => {
                    r.game.header.id = GameId(next);
                    next = next
                        .checked_add(1)
                        .ok_or_else(|| Error::Invalid("ID exhaustion".into()))?;
                    inserted.push(r.game.header.id);
                    {
                        let attrs =
                            StoredAttributes::from_logical(r.attributes, r.game.header.result)?;
                        (None, Some(r.game), Some(attrs), true)
                    }
                }
                Mutation::Replace(g) => (
                    Some(self.tables.game(&t, g.header.id)?),
                    Some(g),
                    None,
                    false,
                ),
                Mutation::ReplaceRecord(r) => {
                    let attrs = StoredAttributes::from_logical(r.attributes, r.game.header.result)?;
                    (
                        Some(self.tables.game(&t, r.game.header.id)?),
                        Some(r.game),
                        Some(attrs),
                        true,
                    )
                }
                Mutation::Delete(id) => (Some(self.tables.game(&t, id)?), None, None, true),
                _ => return Err(Error::Unsupported("mutation kind")),
            };
            let id = old.as_ref().or(new.as_ref()).unwrap().header.id;
            let k = key(id);
            let old_attrs = self.tables.attributes(&t, id)?;
            if old_attrs.is_some() && !explicit {
                return Err(Error::Invalid("typed record replacement required".into()));
            }
            if old == new && old_attrs == new_attrs {
                continue;
            }
            if let Some(g) = &new {
                projection::validate_game(g, cancel)?;
                native_domain.observe(
                    g,
                    new_attrs
                        .as_ref()
                        .map_or(RecordKind::Game, StoredAttributes::kind),
                );
                rating_exception |= !narrow_ratings(&g.header);
                if let Some(a) = &new_attrs {
                    a.validate_playable(g)?;
                } else if crate::legacy_header::LegacyResult::of(g.header.result).fact()
                    != g.header.result
                {
                    return Err(Error::Unsupported("score requires typed record facts"));
                }
            }
            native_domain.update_root(
                self.tables,
                &mut t,
                old.as_ref().map(|g| (g, old_attrs.as_ref())),
                new.as_ref().map(|g| (g, new_attrs.as_ref())),
            )?;
            if let Some(opening) = &mut opening {
                opening_cache::update(
                    self.tables,
                    &mut t,
                    opening,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            if let Some(h) = &mut prod_hybrid {
                research_hybrid::update(
                    self.tables,
                    &mut t,
                    h,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            if let Some(m) = &mut prod_metadata {
                research_metadata::update(
                    self.tables,
                    &mut t,
                    m,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            if let Some(s) = &mut prod_summary {
                research_summary::update(
                    self.tables,
                    &mut t,
                    s,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            if let Some(o) = &mut prod_occ {
                occurrence_index::update(
                    self.tables,
                    &mut t,
                    o,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            #[cfg(feature = "research")]
            if let Some(hybrid) = &mut hybrid {
                research_hybrid::update(
                    self.tables,
                    &mut t,
                    hybrid,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            #[cfg(feature = "research")]
            if let Some(s) = &mut packed_metadata {
                research_metadata::update(
                    self.tables,
                    &mut t,
                    s,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            #[cfg(feature = "research")]
            if let Some(s) = &mut compact_summary {
                research_summary::update(
                    self.tables,
                    &mut t,
                    s,
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?;
            }
            if old_attrs != new_attrs {
                if let Some(v) = self.tables.facts.get(&t, &k).map_err(io)? {
                    xor_record(&mut index_digest, 4, &k, v);
                }
                if let Some(a) = &new_attrs {
                    let bytes = a.encode()?;
                    extended |= a.is_extended();
                    if a.uncertain_text() {
                        self.tables
                            .meta
                            .put(&mut t, b"uncertain-text", &[1])
                            .map_err(io)?;
                    }

                    if bytes.len() > MAX_PAYLOAD {
                        return Err(Error::Invalid("record facts limit".into()));
                    }
                    self.tables.facts.put(&mut t, &k, &bytes).map_err(io)?;
                    xor_record(&mut index_digest, 4, &k, &bytes);
                } else if !self.tables.facts.delete(&mut t, &k).map_err(io)? {
                    return Err(bad("missing record facts"));
                }
                stats.fact_writes += 1;
            }
            let old_encoded = old.as_ref().map(encode_storage).transpose().map_err(io)?;
            let new_encoded = new.as_ref().map(encode_storage).transpose().map_err(io)?;
            if coverage.metadata {
                if native_domain.folded() {
                    native_query::update_folded(
                        self.tables,
                        &mut t,
                        &mut index_digest,
                        old.as_ref(),
                        new.as_ref(),
                    )?;
                }
                let old_meta =
                    crate::metadata_index::metadata_keys(id, old_encoded.as_deref()).map_err(io)?;
                let new_meta =
                    crate::metadata_index::metadata_keys(id, new_encoded.as_deref()).map_err(io)?;
                for k in old_meta.difference(&new_meta) {
                    if !self.tables.secondary.delete(&mut t, k).map_err(io)? {
                        return Err(bad("missing secondary deletion"));
                    }
                    xor_record(&mut index_digest, 2, k, b"");
                    stats.secondary_writes += 1;
                }
                for k in new_meta.difference(&old_meta) {
                    if self.tables.secondary.get(&t, k).map_err(io)?.is_some() {
                        return Err(bad("duplicate secondary key"));
                    }
                    self.tables.secondary.put(&mut t, k, b"").map_err(io)?;
                    xor_record(&mut index_digest, 2, k, b"");
                    stats.secondary_writes += 1;
                }
            }
            // Compact columns are versioned together. Logical content and
            // secondary/dedup digests still use the unchanged PBX2 transport.
            let both = old.as_ref().zip(new.as_ref());
            let same_header = both.is_some_and(|(a, b)| a.header == b.header);
            let same_moves = both.is_some_and(|(a, b)| {
                a.start == b.start
                    && a.line
                        .moves
                        .iter()
                        .map(|n| n.word)
                        .eq(b.line.moves.iter().map(|n| n.word))
            });
            let same_tree = both.is_some_and(|(a, b)| mutable::same_line(&a.line, &b.line));
            let same_annotations = both.is_some_and(|(a, b)| a.line == b.line);
            for (i, table) in [
                self.tables.header,
                self.tables.moves,
                self.tables.ann,
                self.tables.variations,
            ]
            .into_iter()
            .enumerate()
            {
                if [same_header, same_moves, same_annotations, same_tree][i] {
                    continue;
                }
                let part = if let Some(g) = &new {
                    match i {
                        0 => Some(compact_record::header(&g.header, |name| {
                            self.tables.intern(&mut t, name, &mut index_digest)
                        })?),
                        1 => Some(compact_record::moves(g)?),
                        2 => compact_record::annotations(&g.line)?,
                        _ => compact_record::variations(&g.line)?,
                    }
                } else {
                    None
                };
                if table.get(&t, &k).map_err(io)? == part.as_deref() {
                    continue;
                }
                if let Some(part) = part {
                    table.put(&mut t, &k, &part).map_err(io)?;
                } else if !table.delete(&mut t, &k).map_err(io)? {
                    return Err(bad("missing compact column"));
                }
                match i {
                    0 => stats.header_writes += 1,
                    1 => stats.move_writes += 1,
                    2 => stats.annotation_writes += 1,
                    _ => stats.variation_writes += 1,
                }
            }
            if let Some(b) = old_encoded {
                xor_record(&mut digest, 0, &k, &b);
            }
            if let Some(b) = new_encoded {
                xor_record(&mut digest, 0, &k, &b);
            }
            // Reuse exactly the tree comparison used by the existing posting
            // update. Summary records and their seal share the native write txn.
            if summaries.enabled()
                && !old.as_ref().zip(new.as_ref()).is_some_and(|(a, b)| {
                    a.start == b.start && mutable::same_line(&a.line, &b.line)
                })
            {
                let previous = self
                    .tables
                    .summary
                    .get(&t, &k)
                    .map_err(io)?
                    .map(|v| v.to_vec());
                if previous.is_some() != old.is_some() {
                    return Err(bad("summary mutation membership"));
                }
                let replacement = new
                    .as_ref()
                    .map(|g| summaries.encode_game(g, cancel))
                    .transpose()?;
                stats.summary_builds += u64::from(replacement.is_some());
                if previous.as_deref() != replacement.as_deref() {
                    if let Some(v) = previous {
                        xor_record(&mut index_digest, 3, &k, &v);
                    }
                    if let Some(v) = replacement {
                        self.tables.summary.put(&mut t, &k, &v).map_err(io)?;
                        xor_record(&mut index_digest, 3, &k, &v);
                    } else if !self.tables.summary.delete(&mut t, &k).map_err(io)? {
                        return Err(bad("summary delete"));
                    }
                    stats.summary_writes += 1;
                }
            }
            if coverage.exact_positions {
                stats.add(mutable::apply(
                    &mut Writer {
                        tables: self.tables,
                        t: &mut t,
                        digest: &mut index_digest,
                    },
                    old.as_ref(),
                    new.as_ref(),
                    cancel,
                )?);
            }
            stats.changed_games += 1;
        }
        if rating_exception {
            self.tables
                .meta
                .put(&mut t, b"narrow-rating-domain", &[0])
                .map_err(io)?;
        }
        self.tables
            .meta
            .put(&mut t, b"index-coverage", &[coverage.flags()])
            .map_err(io)?;
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("generation exhaustion".into()))?;
        self.tables
            .write_state(&mut t, sid, next, digest, index_digest, extended)?;
        native_domain.put(self.tables, &mut t, sid)?;
        opening_cache::finish(self.tables, &mut t, opening, sid)?;
        if let Some(mut h) = prod_hybrid {
            research_hybrid::finish_updates(self.tables, &mut t, &mut h, cancel)?;
            research_hybrid::finish(self.tables, &mut t, h, sid)?;
        }
        if let Some(m) = prod_metadata {
            research_metadata::finish(self.tables, &mut t, m, sid)?;
        }
        if let Some(s) = prod_summary {
            research_summary::finish(self.tables, &mut t, s, sid)?;
        }
        if let Some(o) = prod_occ {
            occurrence_index::finish(self.tables, &mut t, o, sid)?;
        }
        if let Some(profile) = prod_profile {
            self.tables
                .meta
                .put(
                    &mut t,
                    PROFILE_DESCRIPTOR_KEY,
                    &encode_profile_descriptor(profile, sid.generation),
                )
                .map_err(io)?;
        }
        #[cfg(feature = "research")]
        if let Some(mut hybrid) = hybrid {
            research_hybrid::finish_updates(self.tables, &mut t, &mut hybrid, cancel)?;
            research_hybrid::finish(self.tables, &mut t, hybrid, sid)?;
        }
        #[cfg(feature = "research")]
        if let Some(s) = packed_metadata {
            research_metadata::finish(self.tables, &mut t, s, sid)?;
        }
        #[cfg(feature = "research")]
        if let Some(s) = compact_summary {
            research_summary::finish(self.tables, &mut t, s, sid)?;
        }

        if let Some((key, fingerprint)) = request {
            self.tables
                .meta
                .put(&mut t, &key, &receipt_bytes(fingerprint, sid, &inserted))
                .map_err(io)?;
        }
        cancel.check()?;
        t.commit().map_err(io)?;
        drop(ticket);
        Ok((sid, inserted, stats))
    }
    #[cfg(feature = "research")]
    pub(crate) fn configure_research_hybrid(
        &self,
        expected: Snapshot,
        starts: &[Start],
        c: &Cancel,
    ) -> Result<Snapshot> {
        self.configure_research_hybrid_auto(expected, starts, 0, c)
    }
    #[cfg(feature = "research")]
    pub(crate) fn configure_research_hybrid_auto(
        &self,
        expected: Snapshot,
        starts: &[Start],
        auto_hot: usize,
        c: &Cancel,
    ) -> Result<Snapshot> {
        self.configure_research_hybrid_layout(expected, starts, auto_hot, false, c)
    }
    #[cfg(feature = "research")]
    pub(crate) fn configure_research_hybrid_layout(
        &self,
        expected: Snapshot,
        starts: &[Start],
        auto_hot: usize,
        routed: bool,
        c: &Cancel,
    ) -> Result<Snapshot> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        c.check()?;
        let _exclusive = self.gate.resize().map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, next, digest, index_digest) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let native_domain = NativeDomain::get(self.tables, &t, sid)?;
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| bad("generation exhaustion"))?;
        let packed = research_metadata::seal(self.tables, &t, expected, AccelLane::Research)?;
        let summary = research_summary::seal(self.tables, &t, expected, AccelLane::Research)?;
        research_hybrid::configure(
            self.tables,
            &mut t,
            sid,
            research_hybrid::HybridConfig {
                lane: AccelLane::Research,
                starts,
                auto_hot,
                routed,
            },
            c,
        )?;
        if let Some(s) = summary {
            research_summary::finish(self.tables, &mut t, s, sid)?;
        }
        if let Some(s) = packed {
            research_metadata::finish(self.tables, &mut t, s, sid)?;
        }

        self.tables
            .write_state(&mut t, sid, next, digest, index_digest, false)?;
        native_domain.put(self.tables, &mut t, sid)?;
        opening_cache::advance(self.tables, &mut t, expected, sid)?;
        c.check()?;
        t.commit().map_err(io)?;
        Ok(sid)
    }
    #[cfg(feature = "research")]
    pub(crate) fn configure_research_metadata(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> Result<Snapshot> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        c.check()?;
        let _exclusive = self.gate.resize().map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, next, digest, index_digest) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let native_domain = NativeDomain::get(self.tables, &t, sid)?;
        let hybrid = research_hybrid::seal(self.tables, &t, sid, AccelLane::Research)?;
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| bad("generation exhaustion"))?;
        let summary = research_summary::seal(self.tables, &t, expected, AccelLane::Research)?;
        research_metadata::configure(self.tables, &mut t, sid, AccelLane::Research, c)?;
        if let Some(s) = summary {
            research_summary::finish(self.tables, &mut t, s, sid)?;
        }
        if let Some(hybrid) = hybrid {
            research_hybrid::finish(self.tables, &mut t, hybrid, sid)?;
        }
        self.tables
            .write_state(&mut t, sid, next, digest, index_digest, false)?;
        native_domain.put(self.tables, &mut t, sid)?;
        opening_cache::advance(self.tables, &mut t, expected, sid)?;
        c.check()?;
        t.commit().map_err(io)?;
        Ok(sid)
    }
    #[cfg(feature = "research")]
    pub(crate) fn configure_research_summary(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> Result<Snapshot> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        c.check()?;
        let _exclusive = self.gate.resize().map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, next, digest, index_digest) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let domain = NativeDomain::get(self.tables, &t, sid)?;
        let hybrid = research_hybrid::seal(self.tables, &t, sid, AccelLane::Research)?;
        let metadata = research_metadata::seal(self.tables, &t, sid, AccelLane::Research)?;
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| bad("generation exhaustion"))?;
        research_summary::configure(self.tables, &mut t, sid, AccelLane::Research, c)?;
        if let Some(s) = hybrid {
            research_hybrid::finish(self.tables, &mut t, s, sid)?;
        }
        if let Some(s) = metadata {
            research_metadata::finish(self.tables, &mut t, s, sid)?;
        }
        self.tables
            .write_state(&mut t, sid, next, digest, index_digest, false)?;
        domain.put(self.tables, &mut t, sid)?;
        opening_cache::advance(self.tables, &mut t, expected, sid)?;
        c.check()?;
        t.commit().map_err(io)?;
        Ok(sid)
    }
    /// Atomically construct or remove selected accelerators. This operation
    /// can be large: run on a private maintenance generation with sufficient
    /// map space. Cancellation/MapFull aborts the entire transaction.
    fn advance_prod_accelerators(
        &self,
        t: &mut RwTxn,
        expected: Snapshot,
        sid: Snapshot,
    ) -> Result<()> {
        if let Some(h) = research_hybrid::seal(self.tables, t, expected, AccelLane::Prod)? {
            research_hybrid::finish(self.tables, t, h, sid)?;
        }
        if let Some(m) = research_metadata::seal(self.tables, t, expected, AccelLane::Prod)? {
            research_metadata::finish(self.tables, t, m, sid)?;
        }
        if let Some(s) = research_summary::seal(self.tables, t, expected, AccelLane::Prod)? {
            research_summary::finish(self.tables, t, s, sid)?;
        }
        occurrence_index::advance(self.tables, t, expected, sid)?;
        if let Some(profile) = self.tables.profile_descriptor(t, expected)? {
            self.tables
                .meta
                .put(
                    t,
                    PROFILE_DESCRIPTOR_KEY,
                    &encode_profile_descriptor(profile, sid.generation),
                )
                .map_err(io)?;
        }
        Ok(())
    }

    pub(crate) fn initialize_profile(
        path: &Path,
        source: [u8; 16],
        profile: ProfileOptions,
        map_bytes: usize,
        max_read_age: Duration,
    ) -> Result<Self> {
        let lab = Self::initialize_configured(
            path,
            source,
            IndexOptions::COMPACT,
            map_bytes,
            max_read_age,
        )?;
        let c = Cancel::default();
        let mut t = lab.env.write_txn().map_err(io)?;
        let (sid, next, digest, index_digest) = lab.tables.state(&t)?;
        let domain = NativeDomain::get(lab.tables, &t, sid)?;
        match profile.profile {
            StorageProfile::Compact => {}
            StorageProfile::Balanced => {
                let seeds = default_balanced_seeds();
                research_hybrid::configure(
                    lab.tables,
                    &mut t,
                    sid,
                    research_hybrid::HybridConfig {
                        lane: AccelLane::Prod,
                        starts: &seeds,
                        auto_hot: 512,
                        routed: true,
                    },
                    &c,
                )?;
                research_metadata::configure(lab.tables, &mut t, sid, AccelLane::Prod, &c)?;
            }
            StorageProfile::Extended => {
                let seeds = default_balanced_seeds();
                research_hybrid::configure(
                    lab.tables,
                    &mut t,
                    sid,
                    research_hybrid::HybridConfig {
                        lane: AccelLane::Prod,
                        starts: &seeds,
                        auto_hot: 512,
                        routed: true,
                    },
                    &c,
                )?;
                research_metadata::configure(lab.tables, &mut t, sid, AccelLane::Prod, &c)?;
                occurrence_index::configure(
                    lab.tables,
                    &mut t,
                    sid,
                    occurrence_index::Policy::default(),
                    &c,
                )?;
            }
        }
        if profile.material_bounds {
            research_summary::configure(lab.tables, &mut t, sid, AccelLane::Prod, &c)?;
        }
        lab.tables
            .meta
            .put(
                &mut t,
                PROFILE_DESCRIPTOR_KEY,
                &encode_profile_descriptor(profile, sid.generation),
            )
            .map_err(io)?;
        lab.tables
            .write_state_versioned(&mut t, sid, next, digest, index_digest, true, true)?;
        domain.put(lab.tables, &mut t, sid)?;
        t.commit().map_err(io)?;
        Ok(lab)
    }

    /// Atomically transition to a qualified production storage profile
    /// (`Compact`, `Balanced`, or `Extended`) inside one LMDB write
    /// transaction. Cancellation, conflict, or MapFull commits nothing.
    pub fn set_profile(
        &self,
        expected: Snapshot,
        target: ProfileOptions,
        c: &Cancel,
    ) -> Result<Snapshot> {
        self.change_profile(expected, target, false, c)
    }

    /// Atomically rebuild the current production profile's accelerators from
    /// authoritative logical records (re-learning hot positions and Extended
    /// occurrence coverage).
    pub fn rebuild_profile(&self, expected: Snapshot, c: &Cancel) -> Result<Snapshot> {
        let current = self.read(|p, _| p.profile())?;
        self.change_profile(expected, current, true, c)
    }

    fn change_profile(
        &self,
        expected: Snapshot,
        target: ProfileOptions,
        rebuild: bool,
        c: &Cancel,
    ) -> Result<Snapshot> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        c.check()?;
        let _exclusive = self.gate.resize().map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, next, digest, mut index_digest) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let current_profile = self.tables.profile_descriptor(&t, sid)?;
        let (old_cov, old_sum) = self.tables.coverage(&t)?;
        let has_legacy = old_cov.metadata || old_cov.exact_positions || old_sum.enabled();
        if !rebuild && !has_legacy && current_profile == Some(target) {
            return Ok(sid);
        }

        // Clear any legacy index tables so a single authoritative acceleration
        // set exists without duplicate space consumption.
        for (domain, table) in [
            (1u8, self.tables.index),
            (2u8, self.tables.secondary),
            (3u8, self.tables.summary),
        ] {
            if table.stat(&t).map_err(io)?.entries == 0 {
                continue;
            }
            for row in table.iter(&t).map_err(io)? {
                c.check()?;
                let (k, v) = row.map_err(io)?;
                xor_record(&mut index_digest, domain, k, v);
            }
            table.clear(&mut t).map_err(io)?;
        }

        // Clear existing production accelerators before rebuilding.
        research_hybrid::clear(self.tables, &mut t, AccelLane::Prod, c)?;
        research_metadata::clear(self.tables, &mut t, AccelLane::Prod, c)?;
        research_summary::clear(self.tables, &mut t, AccelLane::Prod, c)?;
        occurrence_index::clear(self.tables, &mut t, c)?;

        // Certify native domain and narrow-rating-domain from authoritative records.
        let mut native_domain = NativeDomain::get(self.tables, &t, sid)?;
        native_domain.begin_rescan();
        let mut narrow = true;
        let ids = self.tables.ids(&t)?;
        let records = ids.len();
        for id in ids {
            c.check()?;
            let g = self.tables.game(&t, id)?;
            native_domain.observe(&g, self.tables.record_kind(&t, id)?);
            narrow &= narrow_ratings(&g.header);
        }
        self.tables
            .meta
            .put(&mut t, b"narrow-rating-domain", &[u8::from(narrow)])
            .map_err(io)?;

        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| bad("generation exhaustion"))?;

        match target.profile {
            StorageProfile::Compact => {}
            StorageProfile::Balanced => {
                let seeds = default_balanced_seeds();
                research_hybrid::configure(
                    self.tables,
                    &mut t,
                    sid,
                    research_hybrid::HybridConfig {
                        lane: AccelLane::Prod,
                        starts: &seeds,
                        auto_hot: 512,
                        routed: true,
                    },
                    c,
                )?;
                research_metadata::configure(self.tables, &mut t, sid, AccelLane::Prod, c)?;
            }
            StorageProfile::Extended => {
                let seeds = default_balanced_seeds();
                let occurrence_policy = occurrence_index::Policy::default();
                let mut sketch =
                    occurrence_index::FrequencySketch::for_profile(records, occurrence_policy);
                research_hybrid::configure_with_observer(
                    self.tables,
                    &mut t,
                    sid,
                    research_hybrid::HybridConfig {
                        lane: AccelLane::Prod,
                        starts: &seeds,
                        auto_hot: 512,
                        routed: true,
                    },
                    c,
                    |k| {
                        if let Some(sketch) = &mut sketch {
                            sketch.observe(k);
                        }
                    },
                )?;
                research_metadata::configure(self.tables, &mut t, sid, AccelLane::Prod, c)?;
                occurrence_index::configure_with_sketch(
                    self.tables,
                    &mut t,
                    sid,
                    occurrence_policy,
                    sketch,
                    c,
                )?;
            }
        }
        if target.material_bounds {
            research_summary::configure(self.tables, &mut t, sid, AccelLane::Prod, c)?;
        }

        self.tables
            .meta
            .put(&mut t, b"index-coverage", &[IndexOptions::COMPACT.flags()])
            .map_err(io)?;
        self.tables
            .meta
            .put(&mut t, b"summary-mode", &[SummaryMode::Off as u8])
            .map_err(io)?;
        self.tables
            .meta
            .put(
                &mut t,
                PROFILE_DESCRIPTOR_KEY,
                &encode_profile_descriptor(target, sid.generation),
            )
            .map_err(io)?;
        self.tables
            .write_state_versioned(&mut t, sid, next, digest, index_digest, true, true)?;
        native_domain.put(self.tables, &mut t, sid)?;
        opening_cache::advance(self.tables, &mut t, expected, sid)?;
        c.check()?;
        t.commit().map_err(io)?;
        Ok(sid)
    }

    #[cfg(any(test, feature = "research"))]
    pub(crate) fn set_indexes(
        &self,
        expected: Snapshot,
        target: IndexOptions,
        c: &Cancel,
    ) -> Result<Snapshot> {
        self.change_indexes(expected, target, false, c)
    }
    #[cfg(any(test, feature = "research"))]
    pub(crate) fn rebuild_indexes(&self, expected: Snapshot, c: &Cancel) -> Result<Snapshot> {
        let has_profile =
            self.read(|p, _| Ok(p.tables.profile_descriptor(p.tx, p.sid)?.is_some()))?;
        if has_profile {
            return self.rebuild_profile(expected, c);
        }
        let current = self.read(|p, _| Ok(p.indexes()))?;
        self.change_indexes(expected, current, true, c)
    }
    #[cfg(any(test, feature = "research"))]
    fn change_indexes(
        &self,
        expected: Snapshot,
        target: IndexOptions,
        rebuild: bool,
        c: &Cancel,
    ) -> Result<Snapshot> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        c.check()?;
        let _exclusive = self.gate.resize().map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, next, digest, mut index_digest) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let mut native_domain = NativeDomain::get(self.tables, &t, sid)?;
        let (old, old_summary) = self.tables.coverage(&t)?;
        let summary = if target.advanced_search {
            SummaryMode::SparseEarlyTerminal
        } else {
            SummaryMode::Off
        };
        let change_exact =
            old.exact_positions != target.exact_positions || rebuild && target.exact_positions;
        let change_meta = old.metadata != target.metadata || rebuild && target.metadata;
        let change_summary = old_summary != summary || rebuild && target.advanced_search;
        if !change_exact && !change_meta && !change_summary {
            return Ok(sid);
        }
        for (changed, domain, table) in [
            (change_exact, 1, self.tables.index),
            (change_meta, 2, self.tables.secondary),
            (change_summary, 3, self.tables.summary),
        ] {
            if !changed {
                continue;
            }
            for row in table.iter(&t).map_err(io)? {
                c.check()?;
                let (k, v) = row.map_err(io)?;
                xor_record(&mut index_digest, domain, k, v);
            }
            table.clear(&mut t).map_err(io)?;
        }
        // Bounded batches of IDs avoid holding a cursor across native writes.
        // Stable game IDs and logical records are never modified.
        use std::ops::Bound;
        let mut last: Option<[u8; 8]> = None;
        let mut narrow = true;
        if change_exact && target.exact_positions
            || change_meta && target.metadata
            || change_summary && target.advanced_search
        {
            native_domain.begin_rescan();
            loop {
                c.check()?;
                let batch = {
                    let lo = last
                        .as_ref()
                        .map_or(Bound::Unbounded, |v| Bound::Excluded(v.as_slice()));
                    let mut ids = Vec::with_capacity(256);
                    for row in self
                        .tables
                        .header
                        .range(&t, &(lo, Bound::Unbounded))
                        .map_err(io)?
                        .take(256)
                    {
                        let (k, _) = row.map_err(io)?;
                        ids.push(<[u8; 8]>::try_from(k).map_err(bad)?);
                    }
                    ids
                };
                if batch.is_empty() {
                    break;
                }
                for k in batch {
                    c.check()?;
                    last = Some(k);
                    let id = GameId(u64::from_be_bytes(k));
                    let g = self.tables.game(&t, id)?;
                    native_domain.observe(&g, self.tables.record_kind(&t, id)?);
                    if change_meta && target.metadata {
                        native_query::update_folded(
                            self.tables,
                            &mut t,
                            &mut index_digest,
                            None,
                            Some(&g),
                        )?;
                        narrow &= narrow_ratings(&g.header);
                        let encoded = crate::encode_storage(&g).map_err(io)?;
                        for k in
                            crate::metadata_index::metadata_keys(id, Some(&encoded)).map_err(io)?
                        {
                            self.tables.secondary.put(&mut t, &k, b"").map_err(io)?;
                            xor_record(&mut index_digest, 2, &k, b"");
                        }
                    }
                    if change_summary && target.advanced_search {
                        let v = summary.encode_game(&g, c)?;
                        self.tables.summary.put(&mut t, &k, &v).map_err(io)?;
                        xor_record(&mut index_digest, 3, &k, &v);
                    }
                    if change_exact && target.exact_positions {
                        mutable::apply(
                            &mut Writer {
                                tables: self.tables,
                                t: &mut t,
                                digest: &mut index_digest,
                            },
                            None,
                            Some(&g),
                            c,
                        )?;
                    }
                }
            }
        }
        if change_meta && target.metadata {
            native_domain.certify_folded();
            self.tables
                .meta
                .put(&mut t, b"narrow-rating-domain", &[u8::from(narrow)])
                .map_err(io)?;
        }
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| bad("generation exhaustion"))?;
        self.tables
            .meta
            .put(&mut t, b"index-coverage", &[target.flags()])
            .map_err(io)?;
        self.tables
            .meta
            .put(&mut t, b"summary-mode", &[summary as u8])
            .map_err(io)?;
        research_hybrid::clear(self.tables, &mut t, AccelLane::Prod, c)?;
        research_metadata::clear(self.tables, &mut t, AccelLane::Prod, c)?;
        research_summary::clear(self.tables, &mut t, AccelLane::Prod, c)?;
        occurrence_index::clear(self.tables, &mut t, c)?;
        self.tables
            .meta
            .put(
                &mut t,
                PROFILE_DESCRIPTOR_KEY,
                &encode_profile_descriptor(ProfileOptions::COMPACT, sid.generation),
            )
            .map_err(io)?;
        self.tables
            .write_state(&mut t, sid, next, digest, index_digest, false)?;
        native_domain.put(self.tables, &mut t, sid)?;
        opening_cache::advance(self.tables, &mut t, expected, sid)?;
        c.check()?;
        t.commit().map_err(io)?;
        Ok(sid)
    }
    /// Build exact aggregates for explicitly selected positions. Empty
    /// selection removes the accelerator. No game or exact posting changes.
    pub fn configure_opening_cache(
        &self,
        expected: Snapshot,
        starts: &[Start],
        c: &Cancel,
    ) -> Result<Snapshot> {
        self.change_opening_cache(expected, starts, false, c)
    }
    pub fn update_opening_cache_selection(
        &self,
        expected: Snapshot,
        starts: &[Start],
        c: &Cancel,
    ) -> Result<Snapshot> {
        self.change_opening_cache(expected, starts, true, c)
    }
    fn change_opening_cache(
        &self,
        expected: Snapshot,
        starts: &[Start],
        reuse: bool,
        c: &Cancel,
    ) -> Result<Snapshot> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        c.check()?;
        let _exclusive = self.gate.resize().map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, next, digest, index_digest) = self.tables.state(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let native_domain = NativeDomain::get(self.tables, &t, sid)?;
        let (coverage, _) = self.tables.coverage(&t)?;
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| bad("generation exhaustion"))?;
        opening_cache::configure(
            self.tables,
            &mut t,
            starts,
            reuse.then_some(expected),
            sid,
            c,
        )?;
        self.tables
            .meta
            .put(&mut t, b"index-coverage", &[coverage.flags()])
            .map_err(io)?;
        self.tables
            .write_state(&mut t, sid, next, digest, index_digest, false)?;
        native_domain.put(self.tables, &mut t, sid)?;
        self.advance_prod_accelerators(&mut t, expected, sid)?;
        c.check()?;
        t.commit().map_err(io)?;
        Ok(sid)
    }
    /// Explicit dictionary maintenance on a private writable generation.
    /// No per-record reference counts or ordinary-edit write amplification.
    /// Internal dictionary IDs are dense and may be reassigned; public
    /// GameId and source EntityId values never change. Cancel/MapFull rolls
    /// back every rewrite. Compact and publish a separate verified copy next.
    pub fn reclaim_dictionary(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> Result<(Snapshot, DictionaryMaintenance)> {
        use std::collections::BTreeSet;
        use std::ops::Bound;
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        c.check()?;
        let _exclusive = self.gate.resize().map_err(admission)?;
        let mut t = self.env.write_txn().map_err(io)?;
        let (mut sid, next, digest, mut index_digest) = self.tables.state(&t)?;
        let (coverage, _) = self.tables.coverage(&t)?;
        if sid != expected {
            return Err(Error::Conflict);
        }
        let native_domain = NativeDomain::get(self.tables, &t, sid)?;
        let entries = self.tables.dictionary.stat(&t).map_err(io)?.entries;
        if entries % 2 != 0 || entries > 2_000_000 {
            return Err(Error::Invalid("dictionary maintenance entry limit".into()));
        }
        let before = entries / 2;
        let mut live = BTreeSet::new();
        for row in self.tables.header.iter(&t).map_err(io)? {
            c.check()?;
            let (_, h) = row.map_err(io)?;
            compact_record::header_identity(h)?;
            for b in h[12..28].chunks_exact(4) {
                let id = u32::from_le_bytes(b.try_into().unwrap());
                if id != 0 {
                    live.insert(id);
                }
            }
            if live.len() > before {
                return Err(bad("dictionary coverage"));
            }
        }
        let mut names = vec![];
        let mut bytes = 0usize;
        let mut remap = BTreeMap::new();
        for id in live {
            c.check()?;
            let name = self.tables.name(&t, id)?;
            bytes = bytes
                .checked_add(name.len())
                .ok_or_else(|| bad("dictionary bytes"))?;
            if bytes > 64 * 1024 * 1024 {
                return Err(Error::Invalid("dictionary maintenance memory limit".into()));
            }
            let new = u32::try_from(names.len() + 1).map_err(bad)?;
            let mut lookup = vec![b'n'];
            lookup.extend(Sha256::digest(name.as_bytes()));
            if self.tables.dictionary.get(&t, &lookup).map_err(io)?
                != Some(id.to_le_bytes().as_slice())
            {
                return Err(bad("dictionary reverse mismatch"));
            }
            remap.insert(id, new);
            names.push(name);
        }
        let mut report = DictionaryMaintenance {
            before: before as u64,
            after: names.len() as u64,
            headers_rewritten: 0,
        };
        if before == names.len() {
            return Ok((sid, report));
        }
        // Remove the old dictionary contribution to the shared index seal.
        for row in self.tables.dictionary.iter(&t).map_err(io)? {
            c.check()?;
            let (k, v) = row.map_err(io)?;
            xor_record(&mut index_digest, 5, k, v);
        }
        // Read/rewrite bounded batches; no mutating a live immutable cursor.
        let mut last = None;
        loop {
            c.check()?;
            let batch = {
                let lo = last.as_ref().map_or(Bound::Unbounded, |v: &[u8; 8]| {
                    Bound::Excluded(v.as_slice())
                });
                let mut out = Vec::new();
                for row in self
                    .tables
                    .header
                    .range(&t, &(lo, Bound::Unbounded))
                    .map_err(io)?
                    .take(256)
                {
                    let (k, v) = row.map_err(io)?;
                    let k: [u8; 8] = k.try_into().map_err(bad)?;
                    let mut h = v.to_vec();
                    compact_record::header_identity(&h)?;
                    let mut changed = false;
                    for b in h[12..28].chunks_exact_mut(4) {
                        let id = u32::from_le_bytes(b.try_into().unwrap());
                        if id == 0 {
                            continue;
                        }
                        let new = *remap.get(&id).ok_or_else(|| bad("missing live name"))?;
                        if new != id {
                            b.copy_from_slice(&new.to_le_bytes());
                            changed = true;
                        }
                    }
                    out.push((k, changed.then_some(h)));
                }
                out
            };
            if batch.is_empty() {
                break;
            }
            for (k, v) in batch {
                last = Some(k);
                if let Some(h) = v {
                    self.tables.header.put(&mut t, &k, &h).map_err(io)?;
                    report.headers_rewritten += 1;
                }
            }
        }
        self.tables.dictionary.clear(&mut t).map_err(io)?;
        for (name, id) in names.iter().zip(1u32..) {
            c.check()?;
            let actual = self.tables.intern(&mut t, name, &mut index_digest)?;
            if actual != id {
                return Err(bad("dictionary rebuild identity"));
            }
        }
        self.tables
            .meta
            .put(&mut t, b"index-coverage", &[coverage.flags()])
            .map_err(io)?;
        sid.generation = sid
            .generation
            .checked_add(1)
            .ok_or_else(|| bad("generation exhaustion"))?;
        self.tables
            .write_state(&mut t, sid, next, digest, index_digest, false)?;
        native_domain.put(self.tables, &mut t, sid)?;
        opening_cache::advance(self.tables, &mut t, expected, sid)?;
        self.advance_prod_accelerators(&mut t, expected, sid)?;
        c.check()?;
        t.commit().map_err(io)?;
        Ok((sid, report))
    }
    /// Copy a consistent native snapshot into an exclusively created file.
    /// The caller must verify the output before publishing it. Never overwrite
    /// an existing or potentially mapped image.
    pub fn compact_copy(&self, destination: &Path) -> Result<u64> {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(destination)
            .map_err(io)?;
        let result = self
            .env
            .copy_to_file(&mut file, CompactionOption::Enabled)
            .map_err(io)
            .and_then(|()| {
                file.sync_all().map_err(io)?;
                Ok(file.metadata().map_err(io)?.len())
            });
        drop(file);
        if result.is_err() {
            let _ = std::fs::remove_file(destination);
        }
        result
    }
    pub(crate) fn handle_configuration(&self) -> (bool, usize, Limits) {
        (self.read_only, self.map_bytes, self.gate.limits())
    }
    pub fn physical_bytes(&self) -> u64 {
        self.allocated()
    }
    pub fn close(self) {
        self.env.prepare_for_closing().wait();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    #[test]
    fn indexed_numeric_screen_preserves_exceptional_fact_errors() {
        use chessdb::query as q;
        use chessdb_exec::query::ExplorerOutput;
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "rating-domain").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open_configured(
            &root.join("db"),
            Some(([43; 16], IndexOptions::PERSONAL)),
            false,
            128 * 1024 * 1024,
            Duration::from_secs(600),
        )
        .unwrap();
        let c = Cancel::default();
        let mut sid = db.read(|p, _| Ok(p.id())).unwrap();
        let mut g = plybyte_conformance::sample_game();
        g.header.date.year = 2020;
        g.header.white_elo = Fact::Value(1000);
        for batch in 0..32 {
            let mut changes = vec![Mutation::Insert(g.clone()); 128];
            if batch == 0 {
                let mut high = g.clone();
                high.header.white_elo = Fact::Value(2300);
                changes[0] = Mutation::Insert(high);
            }
            sid = db.apply(sid, changes, &c).unwrap().0;
        }
        let rating = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
            side: q::PlayerSide::White,
            kind: q::RatingKind::ELO,
            min: Some(2200),
            max: None,
        }));
        let query = q::Query::new(rating).with_sort(q::Sort::StrongestDescending);
        let target = q::ExactPosition::from_board(&gigachess::Board::startpos());
        let req = q::PageRequest::new(10).unwrap().with_total();
        db.read(|p, c| {
            let (page, _, _, diag) = p.shared_opening_output_profile(
                &query,
                &target,
                &req,
                c,
                true,
                ExplorerOutput::Rows,
                true,
                false,
            )?;
            assert_eq!(page.page.ids, [GameId(1)]);
            assert_eq!(diag.candidate_count, Some(1));
            Ok(())
        })
        .unwrap();
        // Simulate an earlier file with no proof of its rating domain.
        {
            let mut txn = db.env.write_txn().unwrap();
            db.tables
                .meta
                .delete(&mut txn, b"narrow-rating-domain")
                .unwrap();
            txn.commit().unwrap();
        }
        db.read(|p, c| {
            let (page, _, _, diag) = p.shared_opening_output_profile(
                &query,
                &target,
                &req,
                c,
                true,
                ExplorerOutput::Rows,
                true,
                false,
            )?;
            assert_eq!(page.page.ids, [GameId(1)]);
            assert_eq!(diag.candidate_count, None);
            Ok(())
        })
        .unwrap();
        sid = db.rebuild_indexes(sid, &c).unwrap();
        db.read(|p, _| {
            assert!(p.narrow_rating_domain);
            Ok(())
        })
        .unwrap();
        let mut invalid = g;
        invalid.header.id = GameId(2);
        invalid.header.white_elo = Fact::Undecodable;
        db.apply(sid, vec![Mutation::Replace(invalid)], &c).unwrap();
        db.read(|p, c| {
            assert!(!p.narrow_rating_domain);
            for candidates in [false, true] {
                let err = p
                    .shared_opening_output_profile(
                        &query,
                        &target,
                        &req,
                        c,
                        true,
                        ExplorerOutput::Rows,
                        candidates,
                        false,
                    )
                    .expect_err("exception must propagate");
                assert!(matches!(err, Error::Corrupt(_)), "{err:?}");
            }
            assert_eq!(p.verify(c)?, 4096);
            Ok(())
        })
        .unwrap();
        db.close();
    }
    #[test]
    fn opening_projection_preserves_every_filter_field_and_boolean_semantics() {
        let mut h = plybyte_conformance::fixtures::semantic_games()
            .unwrap()
            .remove(0)
            .header;
        h.white.name = Some("Ångström".into());
        h.black.name = Some("Иванов".into());
        h.event.name = Some("Tournament".into());
        h.site.name = None;
        h.eco = Some("B20".into());
        h.round = Some("17".into());
        h.tags.insert("Long".into(), "unrelated".repeat(100));
        h.date.year = 2025;
        h.white_elo = Fact::Value(2400);
        h.black_elo = Fact::Missing;
        let mut names = vec![];
        let bytes = compact_record::header(&h, |s| {
            names.push(s.to_owned());
            Ok(names.len() as u32)
        })
        .unwrap();
        let p = compact_record::opening_projection(&bytes).unwrap();
        assert_eq!(
            (p.id, p.plies, p.date, p.ratings, p.result, p.eco),
            (
                h.id,
                h.mainline_plies,
                h.date,
                [h.white_elo, h.black_elo],
                h.result,
                h.eco.as_deref()
            )
        );
        let mut fs = vec![
            Filter::All,
            Filter::Year {
                min: 2020,
                max: 2026,
            },
            Filter::EloBoth { min: 1, max: 3000 },
            Filter::Result(h.result),
            Filter::Result(Fact::Missing),
        ];
        for field in [
            Field::White,
            Field::Black,
            Field::EitherPlayer,
            Field::Event,
            Field::Site,
            Field::Eco,
        ] {
            for mode in [TextMatch::Exact, TextMatch::Prefix, TextMatch::Contains] {
                for value in ["ÅNGSTRÖM", "иван", "b20", "TOURNAMENT", "", "unknown"] {
                    fs.push(Filter::Text {
                        field,
                        mode,
                        value: value.into(),
                    });
                }
            }
        }
        let mut combined = fs.clone();
        for f in fs {
            combined.push(Filter::Not(Box::new(f.clone())));
            combined.push(Filter::And(vec![
                f.clone(),
                Filter::Year {
                    min: 2020,
                    max: 2030,
                },
            ]));
            combined.push(Filter::Or(vec![f, Filter::EloBoth { min: 1, max: 3000 }]));
        }
        for f in combined {
            let got = OpeningFilter::compile(&f)
                .matches(&p, &mut |n| Ok(names[(n - 1) as usize].as_str()))
                .unwrap();
            assert_eq!(got, plybyte_index::header_matches(&h, &f), "{f:?}");
        }
        assert!(OpeningFilter::All
            .matches(&p, &mut |_| panic!(
                "unfiltered projection must not load names"
            ))
            .unwrap());
        assert!(compact_record::opening_projection(&bytes[..28]).is_err());
    }
    #[test]
    fn annotation_fanout_and_early_replay_match_control() {
        use chessdb::text::TextMatch;
        use chessdb::{
            annotation::{Criterion, Predicate, Scope},
            query as q,
        };
        let root = plybyte_index::create_scratch_dir(&std::env::temp_dir(), "p3-annotation-fanout")
            .unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([95; 16])).unwrap();
        let c = Cancel::default();
        let mut games = Vec::new();
        pgn::read_pgn(
            br#"[Event "A"]
[Result "*"]

{root} 1. e4 $1 {cafe} (1. d4 $2 {branch} d5) e5 *

[Event "B"]
[Result "*"]

1. e4 e5 *

[Event "A"]
[Result "*"]

1. d4 $1 {cafe} d5 *
"#
            .as_slice(),
            &c,
            |g| {
                games.push(g);
                Ok(())
            },
        )
        .unwrap();
        db.apply(
            db.read(|s, _| Ok(s.id())).unwrap(),
            games.into_iter().map(Mutation::Insert).collect(),
            &c,
        )
        .unwrap();
        let ann = |scope, criterion| {
            q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)))
        };
        let text = ann(
            Scope::Any,
            Criterion::Text {
                value: "cafe".into(),
                mode: TextMatch::Exact,
            },
        );
        let symbol = ann(Scope::MainlineMove, Criterion::Symbol(1));
        let mut e4 = gigachess::Board::startpos();
        gigachess::san::play_san(&mut e4, &["e4"]).unwrap();
        let board = q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(&e4))),
                q::Window::new(
                    1,
                    20,
                    1,
                    chessdb::MoveNumbering::Relative,
                    q::VariationScope::AllVariations,
                )
                .unwrap(),
            )
            .unwrap(),
        ));
        let meta = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
            field: q::TextField::Event,
            mode: TextMatch::Exact,
            value: "A".into(),
        }));
        let req = q::PageRequest::new(10).unwrap().with_total();
        db.read(|s, c| {
            for (expr, expected) in [
                (text.clone().and(symbol.clone()), vec![1, 3]),
                (text.clone().and(symbol.clone()).and(board.clone()), vec![1]),
                (board.clone().or(text.clone()), vec![1, 2, 3]),
                (text.clone().negate().and(board.clone()), vec![2]),
                (
                    ann(Scope::VariationMove, Criterion::Symbol(2)).and(board.clone()),
                    vec![1],
                ),
                (
                    ann(Scope::Any, Criterion::Symbol(999)).and(meta.clone()),
                    vec![],
                ),
            ] {
                let q = q::Query::new(expr.clone());
                let (base, b) = s.shared_query_page_annotation_profile(&q, &req, c, true, false)?;
                let (opt, a) = s.shared_query_page_annotation_profile(&q, &req, c, true, true)?;
                assert_eq!(base.page, opt.page);
                assert_eq!(
                    opt.page.ids.iter().map(|x| x.0).collect::<Vec<_>>(),
                    expected
                );
                assert!(a.column_lookups <= b.column_lookups);
                assert!(opt.diagnostics.replayed_records <= base.diagnostics.replayed_records);
                let w = q::Query::new(expr).with_projection(q::Projection::AllWitnesses);
                for id in 1..=3 {
                    let got = s.shared_record_witnesses(GameId(id), &w, c)?;
                    assert_eq!(got.is_some(), expected.contains(&id));
                    assert_eq!(
                        got,
                        s.shared_record_witnesses_replay_control(GameId(id), &w, c)?
                    );
                }
            }
            let q = q::Query::new(text.clone().and(symbol.clone()).and(board.clone()));
            let (base, b) = s.shared_query_page_annotation_profile(&q, &req, c, true, false)?;
            let (opt, a) = s.shared_query_page_annotation_profile(&q, &req, c, true, true)?;
            assert!(a.cache_hits > 0);
            assert!(a.payload_bytes < b.payload_bytes);
            assert_eq!(a.replay_avoided, 1);
            assert_eq!(base.diagnostics.replayed_records, 3);
            assert_eq!(opt.diagnostics.replayed_records, 2);
            Ok(())
        })
        .unwrap();
        db.close();
    }
    #[test]
    fn legacy_idempotent_request_digest_is_unchanged() {
        let bytes = include_bytes!("testdata/record.bin");
        let ((header, start, line), attrs): (crate::legacy_header::LegacyGame, LegacyAttributes) =
            bincode::deserialize(bytes).unwrap();
        let mut game = Game {
            header: header.logical(),
            start,
            line,
        };
        game.header.result = attrs.result();
        let record = PlayableRecord {
            game,
            attributes: attrs.into_logical().unwrap(),
        };
        let digest = request_digest(
            Snapshot {
                source: [7; 16],
                generation: 3,
            },
            &[Mutation::InsertRecord(record)],
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(
            digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            "3f193ad6afc9f129d9855b15fd22aec2704a921c000468670c1a83734b403f9b"
        );
    }
    #[test]
    fn shared_numeric_projection_matches_full_header_facts() {
        use chessdb::query::{MetadataView, NumberField};
        let mut g = plybyte_conformance::sample_game();
        g.header.date = PartialDate {
            year: 2024,
            month: Some(2),
            day: None,
        };
        g.header.white_elo = Fact::Value(2100);
        g.header.black_elo = Fact::Missing;
        g.header.result = Fact::Missing;
        let mut attrs = LegacyAttributes::authored(&g).unwrap();
        attrs.score = crate::stored_metadata::StoredScore::BothLost;
        attrs.native_result_code = Some(7);
        attrs.time_control_flags = Some(0x60);
        let bytes = compact_record::header(&g.header, |_| Ok(1)).unwrap();
        let projected = SharedHeader::Numeric(
            compact_record::opening_projection(&bytes).unwrap(),
            Some(StoredAttributes::Legacy(attrs.clone())),
        );
        let full = SharedHeader::Full(g.header, Some(StoredAttributes::Legacy(attrs)));
        assert_eq!(projected.id_and_plies(), full.id_and_plies());
        assert_eq!(projected.date(), full.date());
        assert_eq!(projected.score(), full.score());
        assert_eq!(projected.time_controls(), full.time_controls());
        for field in [NumberField::Year, NumberField::MainlinePlies] {
            assert_eq!(projected.number(field), full.number(field));
        }
        for side in [
            chessdb::metadata::PlayerSide::White,
            chessdb::metadata::PlayerSide::Black,
        ] {
            assert_eq!(
                projected.rating(side, chessdb::metadata::RatingKind::ELO),
                full.rating(side, chessdb::metadata::RatingKind::ELO)
            );
        }
    }
    #[test]
    fn record_kind_projection_matches_full_attributes() {
        let g = plybyte_conformance::fixtures::semantic_games()
            .unwrap()
            .remove(0);
        for kind in [
            RecordKind::Game,
            RecordKind::Analysis,
            RecordKind::GuidingText,
            RecordKind::NonPlayable,
        ] {
            let mut attrs = LegacyAttributes::authored(&g).unwrap();
            attrs.kind = kind;
            attrs.annotator = Some("A long unrelated name".repeat(20));
            let bytes = bincode::serialize(&attrs).unwrap();
            assert_eq!(projected_record_kind(&bytes).unwrap(), kind);
        }
        assert!(projected_record_kind(&[0, 0, 0]).is_err());
        assert!(projected_record_kind(&[255, 0, 0, 0]).is_err());
    }
    #[test]
    fn native_atomic_split_records_and_pinned_scope() {
        let root = plybyte_index::create_scratch_dir(&std::env::temp_dir(), "unified-api").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let path = root.join("fixture.pbytetest");
        let db = UnifiedLab::open(&path, &root, Some([5; 16])).unwrap();
        let initial = db
            .read(|p, c| {
                assert_eq!(p.verify(c)?, 0);
                Ok(p.id())
            })
            .unwrap();
        let mut games = plybyte_conformance::fixtures::semantic_games().unwrap();
        let (sid, ids) = db
            .apply(
                initial,
                games.iter().cloned().map(Mutation::Insert).collect(),
                &Cancel::default(),
            )
            .unwrap();
        for (g, id) in games.iter_mut().zip(ids) {
            g.header.id = id;
        }
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(p.games(c)?, games);
            assert_eq!(p.verify(c)?, games.len());
            for q in plybyte_conformance::suite::standard_queries()
                .into_iter()
                .chain(
                    plybyte_conformance::workload::professional_opening_queries(
                        &games.iter().collect::<Vec<_>>(),
                    )
                    .into_iter()
                    .map(|(_, q)| q),
                )
            {
                let expected = plybyte_conformance::query(&games, &q, c)?;
                assert_eq!(p.query(&q, c)?, expected);
                if q.position.is_some() {
                    assert_eq!(
                        p.aggregate(&q, c)?,
                        plybyte_conformance::aggregate(&expected)
                    );
                }
            }
            // Native reader remains pinned for the entire query scope.
            assert_eq!(p.games(c)?, games);
            Ok(())
        })
        .unwrap();
        let mut changed = games[0].clone();
        changed.header.event.name = Some("edited Ω".into());
        changed.line.initial_comments.push("annotation edit".into());
        assert!(db
            .apply(
                sid,
                vec![
                    Mutation::Replace(changed.clone()),
                    Mutation::Delete(GameId(u64::MAX))
                ],
                &Cancel::default()
            )
            .is_err());
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(p.games(c)?, games);
            Ok(())
        })
        .unwrap();
        let (sid2, _) = db
            .apply(
                sid,
                vec![
                    Mutation::Replace(changed.clone()),
                    Mutation::Delete(games[1].header.id),
                ],
                &Cancel::default(),
            )
            .unwrap();
        assert!(db
            .apply(
                sid,
                vec![Mutation::Delete(changed.header.id)],
                &Cancel::default()
            )
            .is_err());
        games[0] = changed;
        games.remove(1);
        let copy = root.join("compacted.pbytetest");
        assert!(db.compact_copy(&copy).unwrap() > 0);
        assert!(db.compact_copy(&copy).is_err());
        let sealed = UnifiedLab::open_readonly(&copy, &root, MAP_BYTES).unwrap();
        sealed
            .read(|p, c| {
                assert_eq!(p.id(), sid2);
                assert_eq!(p.games(c)?, games);
                assert_eq!(p.verify(c)?, games.len());
                Ok(())
            })
            .unwrap();
        assert!(matches!(
            sealed.apply(
                sid2,
                vec![Mutation::Delete(games[0].header.id)],
                &Cancel::default()
            ),
            Err(Error::ReadOnly)
        ));
        sealed.close();
        let cancel = Cancel::default();
        cancel.cancel();
        assert!(matches!(
            db.apply(sid2, vec![Mutation::Delete(games[0].header.id)], &cancel),
            Err(Error::Cancelled)
        ));
        db.close();
        for _ in 0..3 {
            let db = UnifiedLab::open(&path, &root, None).unwrap();
            db.read(|p, c| {
                assert_eq!(p.id(), sid2);
                assert_eq!(p.games(c)?, games);
                assert_eq!(p.verify(c)?, games.len());
                Ok(())
            })
            .unwrap();
            db.close();
        }
    }

    #[test]
    fn native_header_identity_projection() {
        for g in plybyte_conformance::fixtures::semantic_games().unwrap() {
            let parts = split_game(&g).unwrap();
            assert_eq!(
                crate::header_identity(&parts[0]).unwrap(),
                (g.header.id, g.header.mainline_plies)
            );
            assert!(crate::header_identity(&parts[0][..parts[0].len() - 1]).is_err());
        }
    }
    #[test]
    fn shared_typed_metadata_native_facts() {
        use chessdb::query as q;
        use q::{MetadataAtom as M, RecordAtom};
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "shared-typed-facts").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([73; 16])).unwrap();
        let mut game = plybyte_conformance::sample_game();
        game.header.result = Fact::Missing;
        game.header.date = PartialDate {
            year: 2024,
            month: Some(2),
            day: None,
        };
        let mut attrs = LegacyAttributes::authored(&game).unwrap();
        attrs.annotator = Some("Kasparov, Garry".into());
        attrs.source = Some("Archive".into());
        attrs.score = crate::stored_metadata::StoredScore::BothLost;
        attrs.native_result_code = Some(7);
        attrs.time_control_flags = Some(0x40);
        game.header.result = attrs.result();
        let mut plain = game.clone();
        plain.header.result = Fact::Value(Score::Draw);
        plain.header.date = PartialDate {
            year: 2024,
            month: None,
            day: None,
        };
        let (_, ids, _) = db
            .apply_measured(
                db.read(|p, _| Ok(p.id())).unwrap(),
                vec![
                    Mutation::InsertRecord(PlayableRecord {
                        game,
                        attributes: attrs.into_logical().unwrap(),
                    }),
                    Mutation::Insert(plain),
                ],
                &Cancel::default(),
            )
            .unwrap();
        db.read(|p, c| {
            let page = |atom| {
                p.shared_query_page(
                    &q::Query::new(q::Expr::atom(RecordAtom::Metadata(atom))),
                    &q::PageRequest::new(10).unwrap().with_total(),
                    c,
                )
                .map(|page| {
                    page.ids
                        .into_iter()
                        .map(|id| GameId(id.0))
                        .collect::<Vec<_>>()
                })
            };
            assert_eq!(page(M::Score(q::Score::BothLost))?, vec![ids[0]]);
            assert_eq!(page(M::Score(q::Score::Draw))?, vec![ids[1]]);
            assert_eq!(
                page(M::Text {
                    field: q::TextField::Annotator,
                    mode: chessdb::text::TextMatch::Contains,
                    value: "kasparov".into()
                })?,
                vec![ids[0]]
            );
            assert_eq!(
                page(M::Text {
                    field: q::TextField::Source,
                    mode: chessdb::text::TextMatch::Exact,
                    value: "Archive".into()
                })?,
                vec![ids[0]]
            );
            assert_eq!(page(M::TimeControl(q::TimeControl::Rapid))?, vec![ids[0]]);
            assert_eq!(page(M::Missing(q::Field::TimeControl))?, vec![ids[1]]);
            let feb = q::DateRange {
                from: Some(q::PartialDate {
                    year: 2024,
                    month: Some(2),
                    day: Some(1),
                }),
                to: Some(q::PartialDate {
                    year: 2024,
                    month: Some(2),
                    day: Some(29),
                }),
            };
            assert_eq!(page(M::Date(feb))?, vec![ids[0]]);
            let negated = q::Query::new(q::Expr::atom(RecordAtom::Metadata(M::Date(feb))).negate());
            assert!(p
                .shared_query_page(&negated, &q::PageRequest::new(10).unwrap(), c)?
                .ids
                .is_empty());
            Ok(())
        })
        .unwrap();
        db.close();
    }
    #[test]
    fn canonical_query_accepts_borrowed_position() {
        use chessdb::{query as q, MoveNumbering};
        use gigachess::{Color, Role};
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "canonical-native").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([91; 16])).unwrap();
        let c = Cancel::default();
        let g = plybyte_conformance::sample_game();
        let (sid, ids) = db
            .apply(
                db.read(|p, _| Ok(p.id())).unwrap(),
                vec![Mutation::Insert(g)],
                &c,
            )
            .unwrap();
        let window = q::Window::new(
            1,
            40,
            1,
            MoveNumbering::Fen,
            q::VariationScope::AllVariations,
        )
        .unwrap();
        let atom = q::BoardAtom::Fragment(q::FragmentCondition::new(chessdb::Fragment {
            men: vec![(28, chessdb::Man::Piece(Color::White, Role::Pawn))],
        }));
        let query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(q::Expr::atom(atom), window).unwrap(),
        )));
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            let request = q::PageRequest::new(10).unwrap();
            assert_eq!(p.shared_query_page(&query, &request, c)?.ids, ids);
            let witnesses = p
                .shared_record_witnesses(
                    ids[0],
                    &query.clone().with_projection(q::Projection::AllWitnesses),
                    c,
                )?
                .unwrap();
            assert!(!witnesses.is_empty());
            let header = p.borrowed_header(ids[0])?;
            let (_, words) = p.borrowed_mainline(ids[0])?;
            let game = p.game(ids[0], c)?;
            assert_eq!(
                chessdb::VariationLine::from_le_bytes(words)
                    .map_err(shared_query_error)?
                    .moves()
                    .collect::<Vec<_>>(),
                game.line.moves.iter().map(|n| n.word).collect::<Vec<_>>()
            );
            assert_eq!(header.names[0], game.header.white.name.as_deref());
            let all = q::Query::new(q::Expr::True);
            assert_eq!(p.shared_query_page(&all, &request, c)?.ids, ids);
            let high = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
                side: q::PlayerSide::White,
                kind: q::RatingKind::ELO,
                min: Some(65535),
                max: None,
            }))
            .and(q::Expr::atom(q::RecordAtom::Metadata(
                q::MetadataAtom::Rating {
                    side: q::PlayerSide::Black,
                    kind: q::RatingKind::ELO,
                    min: Some(65535),
                    max: None,
                },
            )));
            assert!(p
                .shared_query_page(&q::Query::new(high), &request, c)?
                .ids
                .is_empty());
            Ok(())
        })
        .unwrap();
        db.close();
    }

    #[test]
    fn automatic_plans_preserve_occurrences() {
        use plybyte_index::advanced::{
            parse_fragment,
            records::{Criteria, Ending},
            FragmentQuery,
        };
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "auto-planner").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([99; 16])).unwrap();
        let c = Cancel::default();
        let games = plybyte_conformance::fixtures::semantic_games().unwrap();
        db.apply(
            db.read(|p, _| Ok(p.id())).unwrap(),
            games.into_iter().map(Mutation::Insert).collect(),
            &c,
        )
        .unwrap();
        db.read(|p, c| {
            for (look, last, endings, scope, direct) in [
                ("Pe2", 1, vec![], Scope::Mainline, true),
                ("Pe4 pe5 Nf3", 1, vec![], Scope::Mainline, true),
                ("Pe4 pe5 Nf3", 2, vec![], Scope::Mainline, true),
                ("Bh7", 40, vec![], Scope::Mainline, false),
                ("Pe2", 1, vec![Ending::Mate], Scope::Mainline, false),
                ("Pe2", 2, vec![], Scope::AllVariations, false),
            ] {
                let f = CompiledFragment::new(FragmentQuery {
                    look_for: parse_fragment(look)?,
                    last,
                    scope,
                    ..Default::default()
                })?;
                let m = CompiledMetadata::new(Criteria {
                    endings,
                    ..Default::default()
                })?;
                for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                    let mut expected = vec![];
                    p.fragment_visit_scoped(
                        &f,
                        &Filter::All,
                        &m,
                        occurrences,
                        false,
                        c,
                        |id, h| {
                            expected.push((id, h));
                            Ok(())
                        },
                    )?;
                    let mut actual = vec![];
                    let d = p.fragment_visit_auto(
                        &f,
                        &Filter::All,
                        &m,
                        occurrences,
                        None,
                        c,
                        true,
                        |id, h| {
                            actual.push((id, h));
                            Ok(())
                        },
                    )?;
                    assert_eq!(actual, expected);
                    assert_eq!(d.direct_ranges, u64::from(direct));
                    assert_eq!(d.summary_ranges, u64::from(!direct));
                }
            }
            Ok(())
        })
        .unwrap();
        db.close();
    }

    #[test]
    fn dictionary_reclaim_preserves_associations_and_snapshot() {
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "dict-reclaim").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([81; 16])).unwrap();
        let c = Cancel::default();
        let mut a = plybyte_conformance::sample_game();
        a.header.white.name = Some("Shared".into());
        a.header.white.id = Some(EntityId(42));
        let mut b = a.clone();
        b.header.black.name = Some("Other".into());
        let (mut sid, ids) = db
            .apply(
                db.read(|p, _| Ok(p.id())).unwrap(),
                vec![Mutation::Insert(a.clone()), Mutation::Insert(b.clone())],
                &c,
            )
            .unwrap();
        a.header.id = ids[0];
        b.header.id = ids[1];
        for i in 0..20 {
            a.header.white.name = Some(format!("Edited {i}"));
            (sid, _) = db
                .apply(sid, vec![Mutation::Replace(a.clone())], &c)
                .unwrap();
        }
        db.read(|p, c| {
            assert_eq!(p.game(ids[1], c)?, b);
            assert_eq!(p.verify(c)?, 2);
            Ok(())
        })
        .unwrap();
        let cancelled = Cancel::default();
        cancelled.cancel();
        assert!(db.reclaim_dictionary(sid, &cancelled).is_err());
        let (new, stats) = db.reclaim_dictionary(sid, &c).unwrap();
        assert!(stats.before >= stats.after + 19);
        assert!(stats.headers_rewritten > 0);
        assert_ne!(new, sid);
        db.read(|p, c| {
            assert_eq!(p.games(c)?, vec![a.clone(), b.clone()]);
            assert_eq!(p.verify(c)?, 2);
            Ok(())
        })
        .unwrap();
        // New names may be added after maintenance without ID collision.
        a.header.white.name = Some("New after GC".into());
        let (new, _) = db
            .apply(new, vec![Mutation::Replace(a.clone())], &c)
            .unwrap();
        db.read(|p, c| {
            assert_eq!(p.games(c)?, vec![a, b]);
            assert_eq!(p.id(), new);
            assert_eq!(p.verify(c)?, 2);
            Ok(())
        })
        .unwrap();
        db.close();
    }

    #[test]
    fn compact_columns_dictionary_and_sparse_text() {
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "compact-columns").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([67; 16])).unwrap();
        let c = Cancel::default();
        let mut g = plybyte_conformance::fixtures::semantic_games()
            .unwrap()
            .into_iter()
            .find(|g| {
                g.start == Start::Standard
                    && g.line.moves.iter().any(|n| !n.alternatives.is_empty())
            })
            .unwrap();
        for entity in [
            &mut g.header.white,
            &mut g.header.black,
            &mut g.header.event,
            &mut g.header.site,
        ] {
            entity.name = Some("Shared exact entity — Ω".into());
        }
        // Logical source identities remain separate from dictionary IDs.
        g.header.white.id = Some(EntityId(42));
        g.header.black.id = Some(EntityId(77));
        let mut plain = g.clone();
        plain.line = compact_record::line(&compact_record::moves(&plain).unwrap());
        let initial = db.read(|p, _| Ok(p.id())).unwrap();
        let (mut sid, ids, _) = db
            .apply_measured(
                initial,
                vec![Mutation::Insert(g.clone()), Mutation::Insert(plain.clone())],
                &c,
            )
            .unwrap();
        g.header.id = ids[0];
        plain.header.id = ids[1];
        db.read(|p, c| {
            assert_eq!(p.games(c)?, vec![g.clone(), plain.clone()]);
            assert_eq!(p.tables.dictionary.stat(p.tx).map_err(io)?.entries, 2);
            assert_eq!(
                p.tables
                    .moves
                    .get(p.tx, &key(ids[0]))
                    .map_err(io)?
                    .unwrap()
                    .len(),
                g.header.mainline_plies as usize * 2
            );
            assert!(p.tables.ann.get(p.tx, &key(ids[1])).map_err(io)?.is_none());
            assert!(p
                .tables
                .variations
                .get(p.tx, &key(ids[1]))
                .map_err(io)?
                .is_none());
            let stripped = p.tables.game_moves(p.tx, g.header.clone())?;
            assert_eq!(
                compact_record::variations(&stripped.line)?,
                compact_record::variations(&g.line)?
            );
            assert!(compact_record::annotations(&stripped.line)?.is_none());
            assert_eq!(p.verify(c)?, 2);
            Ok(())
        })
        .unwrap();
        let before = g.clone();
        let n = g
            .line
            .moves
            .iter_mut()
            .find(|n| !n.alternatives.is_empty())
            .unwrap();
        n.alternatives[0]
            .initial_comments
            .push("Text-only variation annotation".into());
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(g.clone())], &c)
            .unwrap();
        sid = next;
        assert_eq!(
            (
                stats.header_writes,
                stats.move_writes,
                stats.variation_writes,
                stats.summary_writes,
                stats.index.posting_writes,
                stats.annotation_writes
            ),
            (0, 0, 0, 0, 0, 1)
        );
        let mut renamed = g.clone();
        renamed.header.event.name = Some("New name".into());
        assert!(db
            .apply(
                sid,
                vec![
                    Mutation::Replace(renamed),
                    Mutation::Delete(GameId(u64::MAX))
                ],
                &c
            )
            .is_err());
        db.read(|p, c| {
            assert_eq!(p.game(ids[0], c)?, g);
            assert_eq!(p.tables.dictionary.stat(p.tx).map_err(io)?.entries, 2);
            assert_eq!(p.verify(c)?, 2);
            Ok(())
        })
        .unwrap();
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(before)], &c)
            .unwrap();
        sid = next;
        assert_eq!(stats.variation_writes, 0);
        assert_eq!(stats.annotation_writes, 1);
        let (_, _, stats) = db
            .apply_measured(
                sid,
                vec![Mutation::Replace(plain.clone()), Mutation::Delete(ids[0])],
                &c,
            )
            .unwrap();
        assert_eq!(stats.variation_writes, 1);
        db.read(|p, c| {
            assert_eq!(p.verify(c)?, 1);
            assert_eq!(p.game(ids[1], c)?, plain);
            Ok(())
        })
        .unwrap();
        db.close();
    }

    #[test]
    fn native_fragment_summary_transaction_and_direct_scan() {
        for mode in [
            SummaryMode::Full,
            SummaryMode::Compact,
            SummaryMode::Sparse,
            SummaryMode::Ever,
            SummaryMode::Early,
            SummaryMode::SparseEarly16,
            SummaryMode::SparseEarly32,
            SummaryMode::SparseEarly64,
            SummaryMode::SparseEarlyFull,
            SummaryMode::SparseEarlyTerminal,
        ] {
            native_fragment_summary_case(mode);
        }
    }
    fn native_fragment_summary_case(mode: SummaryMode) {
        use plybyte_index::advanced::{parse_fragment, FragmentQuery};
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "native-fragment").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::create_summary_profile(
            &root.join("data"),
            &root,
            [13; 16],
            MAP_BYTES,
            mode,
        )
        .unwrap();
        let c = Cancel::default();
        let mut g = plybyte_conformance::sample_game();
        let initial = db.read(|p, _| Ok(p.id())).unwrap();
        let (sid, ids, stats) = db
            .apply_measured(initial, vec![Mutation::Insert(g.clone())], &c)
            .unwrap();
        g.header.id = ids[0];
        assert_eq!(stats.summary_builds, 1);
        assert_eq!(stats.summary_writes, 1);
        let f = CompiledFragment::new(FragmentQuery {
            look_for: parse_fragment("Pe2").unwrap(),
            last: 1,
            scope: Scope::AllVariations,
            ..Default::default()
        })
        .unwrap();
        let read = |p: &Pinned<'_>, c: &Cancel, prune| -> Result<Vec<Hit>> {
            let mut hits = vec![];
            p.fragment_visit(&f, &Filter::All, &[], Occurrences::All, prune, c, |_, v| {
                hits.extend(v);
                Ok(())
            })?;
            Ok(hits)
        };
        let mut expected = vec![];
        f.visit_hits(&g, Occurrences::All, &c, &mut Work::default(), |h| {
            expected.push(h);
            Ok(())
        })
        .unwrap();
        assert!(!expected.is_empty());
        db.read(|p, c| {
            assert_eq!(read(p, c, false)?, expected);
            assert_eq!(read(p, c, true)?, expected);
            assert_eq!(p.summary_bytes()?, mode.encode_game(&g, c)?.len() as u64);
            let metadata = CompiledMetadata::new(Default::default())?;
            for depth in [0, 1, 4, 8] {
                let mut hits = vec![];
                p.fragment_visit_range_profiled(
                    &f,
                    &Filter::All,
                    &metadata,
                    Occurrences::FirstPerGame,
                    true,
                    None,
                    c,
                    true,
                    Some(depth),
                    |_, v| {
                        hits.extend(v);
                        Ok(())
                    },
                )?;
                assert_eq!(hits, expected[..1]);
            }

            Ok(())
        })
        .unwrap();
        let mut annotation = g.clone();
        annotation.line.initial_comments.push("unrelated".into());
        let (sid, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(annotation.clone())], &c)
            .unwrap();
        assert_eq!(
            (
                stats.summary_builds,
                stats.summary_writes,
                stats.move_writes
            ),
            (0, 0, 0)
        );
        annotation.header.event.name = Some("metadata only".into());
        let (sid, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(annotation.clone())], &c)
            .unwrap();
        assert_eq!(
            (
                stats.summary_builds,
                stats.summary_writes,
                stats.move_writes
            ),
            (0, 0, 0)
        );
        let mut changed = annotation.clone();
        changed.line.moves.clear();
        changed.header.mainline_plies = 0;
        assert!(db
            .apply(
                sid,
                vec![
                    Mutation::Replace(changed.clone()),
                    Mutation::Delete(GameId(u64::MAX))
                ],
                &c
            )
            .is_err());
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(read(p, c, true)?, expected);
            assert_eq!(p.verify(c)?, 1);
            Ok(())
        })
        .unwrap();
        // Keep a real old native read transaction alive while a writer commits.
        let old = db.env.read_txn().unwrap();
        let (next, _, stats) = std::thread::scope(|scope| {
            scope
                .spawn(|| db.apply_measured(sid, vec![Mutation::Replace(changed)], &c))
                .join()
                .unwrap()
        })
        .unwrap();
        assert_eq!(stats.summary_builds, 1);
        assert_eq!(stats.summary_writes, 1);
        let pin = Pinned {
            tables: db.tables,
            tx: &old,
            sid,
            next_id: db.tables.state(&old).unwrap().1,
            count_cache: std::sync::OnceLock::new(),
            native_domain_cache: std::sync::OnceLock::new(),
            coverage: db.tables.coverage(&old).unwrap().0,
            summaries: mode,
            extended: db.tables.extended(&old).unwrap(),
            uncertain_text: db.tables.uncertain_text(&old).unwrap(),
            narrow_rating_domain: db.tables.narrow_rating_domain(&old).unwrap(),
        };
        assert_eq!(read(&pin, &c, true).unwrap(), expected);
        drop(old);
        db.read(|p, c| {
            assert_eq!(p.id(), next);
            assert_eq!(read(p, c, true)?, read(p, c, false)?);
            assert_eq!(p.verify(c)?, 1);
            Ok(())
        })
        .unwrap();
        let compact = root.join("compact");
        db.compact_copy(&compact).unwrap();
        let ro = UnifiedLab::open_readonly(&compact, &root, MAP_BYTES).unwrap();
        ro.read(|p, c| {
            assert_eq!(p.verify(c)?, 1);
            assert_eq!(read(p, c, true)?, read(p, c, false)?);
            Ok(())
        })
        .unwrap();
        ro.close();
        let rich = plybyte_conformance::fixtures::semantic_games().unwrap();
        let mut promotion = rich[4].clone();
        promotion.header.id = g.header.id;
        let (next, _, stats) = db
            .apply_measured(next, vec![Mutation::Replace(promotion.clone())], &c)
            .unwrap();
        assert_eq!(stats.summary_builds, 1);
        let promotion_query = CompiledFragment::new(FragmentQuery {
            look_for: parse_fragment("Qa8").unwrap(),
            scope: Scope::AllVariations,
            ..Default::default()
        })
        .unwrap();
        let check_promotion = |p: &Pinned<'_>, c: &Cancel| -> Result<()> {
            let mut direct = vec![];
            let mut indexed = vec![];
            p.fragment_visit(
                &promotion_query,
                &Filter::All,
                &[],
                Occurrences::All,
                false,
                c,
                |_, h| {
                    direct.extend(h);
                    Ok(())
                },
            )?;
            p.fragment_visit(
                &promotion_query,
                &Filter::All,
                &[],
                Occurrences::All,
                true,
                c,
                |_, h| {
                    indexed.extend(h);
                    Ok(())
                },
            )?;
            assert_eq!(direct, indexed);
            assert_eq!(p.verify(c)?, 1);
            Ok(())
        };
        db.read(check_promotion).unwrap();
        promotion.line.moves[0].alternatives.clear();
        let (next, _, stats) = db
            .apply_measured(next, vec![Mutation::Replace(promotion.clone())], &c)
            .unwrap();
        assert_eq!(stats.summary_builds, 1);
        db.read(check_promotion).unwrap();
        let mut new_promotion = rich[4].clone();
        new_promotion.header.id = g.header.id;
        new_promotion.line.moves[0].word = new_promotion.line.moves[0]
            .alternatives
            .last()
            .unwrap()
            .moves[0]
            .word;
        new_promotion.line.moves[0].alternatives.clear();
        let (next, _, stats) = db
            .apply_measured(next, vec![Mutation::Replace(new_promotion)], &c)
            .unwrap();
        assert_eq!(stats.summary_builds, 1);
        db.read(check_promotion).unwrap();
        db.read(|p, _| {
            let cancelled = Cancel::default();
            cancelled.cancel();
            assert!(matches!(
                p.fragment_visit(
                    &f,
                    &Filter::All,
                    &[],
                    Occurrences::All,
                    true,
                    &cancelled,
                    |_, _| panic!("cancelled visitor")
                ),
                Err(Error::Cancelled)
            ));
            Ok(())
        })
        .unwrap();
        let (_, _, stats) = db
            .apply_measured(next, vec![Mutation::Delete(g.header.id)], &c)
            .unwrap();
        assert_eq!((stats.summary_builds, stats.summary_writes), (0, 1));
        db.read(|p, c| {
            assert_eq!(p.verify(c)?, 0);
            assert_eq!(p.summary_bytes()?, 0);
            Ok(())
        })
        .unwrap();
        db.close();
    }

    #[test]
    fn opening_empty_facts_fast_path_retains_scope_after_mutations() {
        use chessdb::query as q;
        use chessdb_exec::query::ExplorerOutput;
        let root = plybyte_index::create_scratch_dir(&std::env::temp_dir(), "opening-empty-facts")
            .unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([64; 16])).unwrap();
        let cancel = Cancel::default();
        let g = plybyte_conformance::sample_game();
        let sid = db.read(|p, _| Ok(p.id())).unwrap();
        let (sid, ids) = db
            .apply(sid, vec![Mutation::Insert(g.clone())], &cancel)
            .unwrap();
        let check = |games: &[GameId], analyses: &[GameId], facts: usize| {
            db.read(|p, c| {
                assert_eq!(p.tables.facts.stat(p.tx).map_err(io)?.entries, facts);
                let target = q::ExactPosition::from_board(&gigachess::Board::startpos());
                let request = q::PageRequest::new(10).unwrap().with_total();
                for (kind, expected) in [
                    (q::Eligibility::Games, games),
                    (q::Eligibility::Analysis, analyses),
                ] {
                    let q = q::Query::new(q::Expr::True).with_eligibility(kind);
                    let run = |optimized| {
                        p.shared_opening_output_profile(
                            &q,
                            &target,
                            &request,
                            c,
                            optimized,
                            ExplorerOutput::Rows,
                            optimized,
                            false,
                        )
                    };
                    let a = run(true)?.0;
                    let b = run(false)?.0;
                    assert_eq!(a.page.ids, expected);
                    assert_eq!(a.page, b.page);
                    assert_eq!(a.rows, b.rows);
                }
                Ok(())
            })
            .unwrap();
        };
        check(&ids, &[], 0);
        let mut analysis = g;
        analysis.header.result = Fact::Value(Score::Unfinished);
        let mut attributes = RecordAttributes::authored(&analysis).unwrap();
        attributes.kind = RecordKind::Analysis;
        let (sid, extra) = db
            .apply(
                sid,
                vec![Mutation::InsertRecord(PlayableRecord {
                    game: analysis,
                    attributes,
                })],
                &cancel,
            )
            .unwrap();
        check(&ids, &extra, 1);
        db.apply(sid, vec![Mutation::Delete(extra[0])], &cancel)
            .unwrap();
        check(&ids, &[], 0);
        db.close();
    }

    #[test]
    fn paired_name_contains_borrowed_exact_scope_and_corruption_parity() {
        use chessdb::query as q;
        use chessdb::query::TextField as F;
        let root = plybyte_index::create_scratch_dir(&std::env::temp_dir(), "paired-name-contains")
            .unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([43; 16])).unwrap();
        let c = Cancel::default();
        let game = |white: Option<&str>, black: Option<&str>| {
            let mut g = plybyte_conformance::sample_game();
            g.header.white.name = white.map(str::to_owned);
            g.header.black.name = black.map(str::to_owned);
            g.header.event.name = Some("González tournament, not a player".into());
            g
        };
        let mut rows = vec![
            Mutation::Insert(game(Some("González"), Some("Other"))),
            Mutation::Insert(game(None, Some("GONZA\u{301}LEZ"))),
            Mutation::Insert(game(Some("GONZALEZ"), Some("González"))),
            Mutation::Insert(game(Some("Other"), None)),
            Mutation::Insert(game(None, None)),
            Mutation::Insert(game(Some("Σίσυφος"), Some("Йван"))),
            Mutation::Insert(game(Some("Саша"), Some("Other"))),
            Mutation::Insert(game(Some("Straße"), Some("Other"))),
        ];
        let mut analysis = game(Some("Other"), Some("González"));
        analysis.header.result = Fact::Value(Score::Unfinished);
        let mut attrs = RecordAttributes::authored(&analysis).unwrap();
        attrs.kind = RecordKind::Analysis;
        rows.push(Mutation::InsertRecord(PlayableRecord {
            game: analysis,
            attributes: attrs,
        }));
        let sid = db.read(|p, _| Ok(p.id())).unwrap();
        let (sid, ids) = db.apply(sid, rows, &c).unwrap();
        let make = |value: &str, scope, reverse| {
            let leaf = |field| {
                q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                    field,
                    mode: chessdb::text::TextMatch::Contains,
                    value: value.to_owned(),
                }))
            };
            q::Query::new(if reverse {
                leaf(F::Black).or(leaf(F::White))
            } else {
                leaf(F::White).or(leaf(F::Black))
            })
            .with_eligibility(scope)
        };
        let check = |db: &UnifiedLab, want: &[GameId]| {
            db.read(|p, c| {
                for (scope, wanted) in [
                    (q::Eligibility::Games, &want[..want.len() - 1]),
                    (q::Eligibility::GamesAndAnalysis, want),
                    (q::Eligibility::Analysis, &want[want.len() - 1..]),
                ] {
                    for reversed in [false, true] {
                        let q = make("gonzalez", scope, reversed);
                        assert!(paired_name_contains(&q));
                        let mut req = q::PageRequest::new(1).unwrap().with_total();
                        let mut out = Vec::new();
                        loop {
                            let page = p.shared_query_page(&q, &req, c)?;
                            assert_eq!(page, p.shared_query_page_replay_control(&q, &req, c)?.page);
                            assert_eq!(page.exact_total, Some(wanted.len() as u64));
                            out.extend(page.ids);
                            if let Some(next) = page.next {
                                req = req.after(next);
                            } else {
                                break;
                            }
                        }
                        assert_eq!(out, wanted);
                        let count = q::PageRequest::count_only();
                        assert_eq!(
                            p.shared_query_page(&q, &count, c)?,
                            p.shared_query_page_replay_control(&q, &count, c)?.page
                        );
                        let free = q::PageRequest::new(1).unwrap();
                        assert_eq!(
                            p.shared_query_page(&q, &free, c)?,
                            p.shared_query_page_replay_control(&q, &free, c)?.page
                        );
                    }
                }
                for (needle, expected) in [
                    ("ΣΊΣΥΦΟΣ", vec![ids[5]]),
                    ("САША", vec![ids[6]]),
                    ("STRASSE", vec![ids[7]]),
                    ("absent", vec![]),
                ] {
                    let q = make(needle, q::Eligibility::Games, false);
                    let req = q::PageRequest::new(20).unwrap().with_total();
                    let p1 = p.shared_query_page(&q, &req, c)?;
                    assert_eq!(p1.ids, expected);
                    assert_eq!(p1, p.shared_query_page_replay_control(&q, &req, c)?.page);
                }
                let bad = make(" ", q::Eligibility::Games, false);
                assert!(p
                    .shared_query_page(&bad, &q::PageRequest::count_only(), c)
                    .is_err());
                let wrong = make("gonzalez", q::Eligibility::Games, false)
                    .with_sort(q::Sort::YearDescending);
                let req = q::PageRequest::new(10).unwrap().with_total();
                assert_eq!(
                    p.shared_query_page(&wrong, &req, c)?,
                    p.shared_query_page_replay_control(&wrong, &req, c)?.page
                );
                let stop = Cancel::default();
                stop.cancel();
                assert!(matches!(
                    p.shared_query_page(
                        &make("gonzalez", q::Eligibility::Games, false),
                        &req,
                        &stop
                    ),
                    Err(Error::Cancelled)
                ));
                Ok(())
            })
            .unwrap();
        };
        let wanted = vec![ids[0], ids[1], ids[2], ids[8]];
        check(&db, &wanted);
        // A query on another scope or needle cannot reuse a cursor.
        let first = make("gonzalez", q::Eligibility::GamesAndAnalysis, false);
        let req = q::PageRequest::new(1).unwrap().with_total();
        let cursor = db
            .read(|p, c| {
                let page = p.shared_query_page(&first, &req, c)?;
                let cur = page.next.unwrap();
                assert!(p
                    .shared_query_page(
                        &make("other", q::Eligibility::GamesAndAnalysis, false),
                        &req.clone().after(cur.clone()),
                        c
                    )
                    .is_err());
                Ok(cur)
            })
            .unwrap();
        let (sid, _) = db.apply(sid, vec![Mutation::Delete(ids[1])], &c).unwrap();
        db.read(|p, c| {
            assert!(p
                .shared_query_page(&first, &req.clone().after(cursor), c)
                .is_err());
            Ok(())
        })
        .unwrap();
        let wanted = vec![ids[0], ids[2], ids[8]];
        check(&db, &wanted);
        db.read(|p, c| {
            assert_eq!(p.verify(c)?, 8);
            Ok(())
        })
        .unwrap();
        db.close();
        let db = UnifiedLab::open(&root.join("db"), &root, None).unwrap();
        check(&db, &wanted);
        // Distinct terms, different modes, or a nested expression cannot use
        // this narrow path even when all its fields are otherwise supported.
        let leaf = |field, mode, value: &str| {
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                field,
                mode,
                value: value.into(),
            }))
        };
        let different = q::Query::new(
            leaf(F::White, chessdb::text::TextMatch::Contains, "gonzalez").or(leaf(
                F::Black,
                chessdb::text::TextMatch::Contains,
                "other",
            )),
        );
        let prefix = q::Query::new(
            leaf(F::White, chessdb::text::TextMatch::Prefix, "gonzalez").or(leaf(
                F::Black,
                chessdb::text::TextMatch::Prefix,
                "gonzalez",
            )),
        );
        db.read(|p, c| {
            for q in [different, prefix] {
                assert!(!paired_name_contains(&q));
                let req = q::PageRequest::new(20).unwrap().with_total();
                assert_eq!(
                    p.shared_query_page(&q, &req, c)?,
                    p.shared_query_page_replay_control(&q, &req, c)?.page
                );
            }
            Ok(())
        })
        .unwrap();
        // Supplemental uncertainty must preserve the original error instead of
        // silently treating the dictionary text as a known value.
        let g = game(Some("Other"), Some("González"));
        let mut attrs = RecordAttributes::authored(&g).unwrap();
        let mut details = chessdb::metadata::AdditionalMetadata::default();
        details.details_mut().undecodable_text.push(F::White);
        attrs.additional = Some(Box::new(details));
        let (_, uncertain) = db
            .apply(
                sid,
                vec![Mutation::InsertRecord(PlayableRecord {
                    game: g,
                    attributes: attrs,
                })],
                &c,
            )
            .unwrap();
        db.read(|p, c| {
            assert!(p.uncertain_text);
            let q = make("gonzalez", q::Eligibility::GamesAndAnalysis, false);
            let req = q::PageRequest::count_only();
            let a = p.shared_query_page(&q, &req, c);
            let b = p.shared_query_page_replay_control(&q, &req, c);
            assert!(a.is_err() && b.is_err());
            assert_eq!(format!("{:?}", a.err()), format!("{:?}", b.err()));
            let reversed = make("gonzalez", q::Eligibility::GamesAndAnalysis, true);
            assert_eq!(
                p.shared_query_page(&reversed, &req, c)?,
                p.shared_query_page_replay_control(&reversed, &req, c)?.page
            );
            Ok(())
        })
        .unwrap();
        // A fresh DB with no uncertain marker exercises malformed requested
        // dictionary reference on the borrowed lane itself, not fallback.
        let second = UnifiedLab::open(&root.join("corrupt"), &root, Some([44; 16])).unwrap();
        let sid = second.read(|p, _| Ok(p.id())).unwrap();
        let (_, ids) = second
            .apply(
                sid,
                vec![Mutation::Insert(game(Some("González"), Some("Other")))],
                &c,
            )
            .unwrap();
        let mut t = second.env.write_txn().unwrap();
        let header = second.tables.header.get(&t, &key(ids[0])).unwrap().unwrap();
        let name = u32::from_le_bytes(header[12..16].try_into().unwrap());
        let mut key = [0; 5];
        key[0] = b'i';
        key[1..].copy_from_slice(&name.to_be_bytes());
        second.tables.dictionary.delete(&mut t, &key).unwrap();
        t.commit().unwrap();
        second
            .read(|p, c| {
                let q = make("gonzalez", q::Eligibility::Games, false);
                let req = q::PageRequest::count_only();
                assert!(matches!(
                    p.shared_query_page(&q, &req, c),
                    Err(Error::Corrupt(_))
                ));
                assert!(matches!(
                    p.shared_query_page_replay_control(&q, &req, c),
                    Err(Error::Corrupt(_))
                ));
                Ok(())
            })
            .unwrap();
        // Restore the requested name, then corrupt the physical header identity.
        let mut tx = second.env.write_txn().unwrap();
        second
            .tables
            .dictionary
            .put(&mut tx, &key, "González".as_bytes())
            .unwrap();
        let mut bytes = second
            .tables
            .header
            .get(&tx, &super::key(ids[0]))
            .unwrap()
            .unwrap()
            .to_vec();
        bytes[..8].copy_from_slice(&999u64.to_le_bytes());
        second
            .tables
            .header
            .put(&mut tx, &super::key(ids[0]), &bytes)
            .unwrap();
        tx.commit().unwrap();
        second
            .read(|p, c| {
                let q = make("gonzalez", q::Eligibility::Games, false);
                let req = q::PageRequest::count_only();
                assert!(matches!(
                    p.shared_query_page(&q, &req, c),
                    Err(Error::Corrupt(_))
                ));
                assert!(matches!(
                    p.shared_query_page_replay_control(&q, &req, c),
                    Err(Error::Corrupt(_))
                ));
                Ok(())
            })
            .unwrap();
        assert_eq!(uncertain.len(), 1);
        second.close();
        db.close();
    }

    #[test]
    fn certified_union_counted_id_pages_match_canonical_after_mutations() {
        use chessdb::query as q;
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "union-counted-id").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([42; 16])).unwrap();
        let c = Cancel::default();
        let query = q::Query::new(q::Expr::True).with_eligibility(q::Eligibility::GamesAndAnalysis);
        let games = q::Query::new(q::Expr::True).with_eligibility(q::Eligibility::Games);
        let req = q::PageRequest::new(2).unwrap().with_total();
        let check = |want: &[GameId], accelerated: bool| {
            db.read(|p, cancel| {
                let counted = p.shared_query_page_measured(&query, &req, cancel)?;
                let control = p.shared_query_page_replay_control(&query, &req, cancel)?;
                assert_eq!(counted.page, control.page);
                assert_eq!(counted.page.exact_total, Some(want.len() as u64));
                let cnt =
                    p.shared_query_page_measured(&query, &q::PageRequest::count_only(), cancel)?;
                assert_eq!(cnt.page.exact_total, Some(want.len() as u64));
                assert!(cnt.page.ids.is_empty());
                if accelerated {
                    assert_eq!(cnt.diagnostics.eligible_headers, 0);
                }
                let mut ids = counted.page.ids;
                let mut next = counted.page.next;
                if let Some(cursor) = next.as_ref() {
                    assert!(p
                        .shared_query_page(&games, &req.clone().after(cursor.clone()), cancel)
                        .is_err());
                }
                while let Some(cursor) = next {
                    let page_req = req.clone().after(cursor);
                    let page = p.shared_query_page(&query, &page_req, cancel)?;
                    assert_eq!(
                        page,
                        p.shared_query_page_replay_control(&query, &page_req, cancel)?
                            .page
                    );
                    assert_eq!(page.exact_total, Some(want.len() as u64));
                    ids.extend(page.ids);
                    next = page.next;
                }
                assert_eq!(ids, want);
                let free = p.shared_query_page(&query, &q::PageRequest::new(2).unwrap(), cancel)?;
                assert_eq!(free.ids, &want[..want.len().min(2)]);
                assert_eq!(free.exact_total, None);
                Ok(())
            })
            .unwrap();
        };
        check(&[], true);
        let game = plybyte_conformance::sample_game();
        let attrs = RecordAttributes::authored(&game).unwrap();
        let mut changes = vec![Mutation::InsertRecord(PlayableRecord {
            game: game.clone(),
            attributes: attrs,
        })];
        changes.extend((0..6).map(|_| Mutation::Insert(game.clone())));
        let s0 = db.read(|p, _| Ok(p.id())).unwrap();
        let (s1, ids) = db.apply(s0, changes, &c).unwrap();
        check(&ids, true);
        let stale = db
            .read(|p, cancel| Ok(p.shared_query_page(&query, &req, cancel)?.next.unwrap()))
            .unwrap();
        let (s2, _) = db.apply(s1, vec![Mutation::Delete(ids[2])], &c).unwrap();
        let mut expected = ids.clone();
        expected.remove(2);
        check(&expected, true);
        db.read(|p, cancel| {
            assert!(p
                .shared_query_page(&query, &req.clone().after(stale), cancel)
                .is_err());
            let gone = Cancel::default();
            gone.cancel();
            assert!(matches!(
                p.shared_query_page(&query, &req, &gone),
                Err(Error::Cancelled)
            ));
            Ok(())
        })
        .unwrap();
        let mut analysis = game;
        analysis.header.result = Fact::Value(Score::Unfinished);
        let mut attrs = RecordAttributes::authored(&analysis).unwrap();
        attrs.kind = RecordKind::Analysis;
        let (s3, inserted) = db
            .apply(
                s2,
                vec![Mutation::InsertRecord(PlayableRecord {
                    game: analysis,
                    attributes: attrs,
                })],
                &c,
            )
            .unwrap();
        expected.push(inserted[0]);
        check(&expected, false);
        db.read(|p, cancel| {
            let count = p.shared_query_page(&games, &q::PageRequest::count_only(), cancel)?;
            assert_eq!(count.exact_total, Some((expected.len() - 1) as u64));
            assert_eq!(p.verify(cancel)?, expected.len());
            Ok(())
        })
        .unwrap();
        db.apply(s3, vec![Mutation::Delete(inserted[0])], &c)
            .unwrap();
        expected.pop();
        // A typed game still has facts, so the old conservative marker stays
        // uncertified. The ordinary evaluation must remain exact.
        check(&expected, false);
        db.close();
    }

    #[test]
    fn typed_analysis_scope_and_atomic_record_facts() {
        use plybyte_index::advanced::{
            parse_fragment,
            records::{Bounds, Criteria, EloMode, EloRange},
            FragmentQuery,
        };
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "native-analysis").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db = UnifiedLab::open(&root.join("db"), &root, Some([31; 16])).unwrap();
        let c = Cancel::default();
        let mut game = plybyte_conformance::sample_game();
        game.header.white_elo = Fact::Value(2600);
        game.header.black_elo = Fact::Value(2500);
        let mut analysis = game.clone();
        analysis.header.white_elo = Fact::Missing;
        analysis.header.black_elo = Fact::Missing;
        analysis.header.result = Fact::Value(Score::Unfinished);
        let mut a = RecordAttributes::authored(&analysis).unwrap();
        a.kind = RecordKind::Analysis;
        a.provenance = Some(
            chessdb::metadata::SourceProvenance::new(
                "io.github.itshak.cbvault",
                "record-facts",
                1,
                Some(GameId(17)),
                &[0; 13],
            )
            .unwrap(),
        );
        let mut record = PlayableRecord {
            game: analysis,
            attributes: a,
        };
        let initial = db.read(|p, _| Ok(p.id())).unwrap();
        let (sid, ids, stats) = db
            .apply_measured(
                initial,
                vec![
                    Mutation::Insert(game),
                    Mutation::InsertRecord(record.clone()),
                ],
                &c,
            )
            .unwrap();
        assert_eq!(stats.fact_writes, 1);
        record.game.header.id = ids[1];
        let f = CompiledFragment::new(FragmentQuery {
            look_for: parse_fragment("Pe2").unwrap(),
            last: 1,
            ..Default::default()
        })
        .unwrap();
        let read = |p: &Pinned<'_>,
                    c: &Cancel,
                    scope: Eligibility,
                    elo: bool,
                    prune: bool|
         -> Result<Vec<GameId>> {
            let criteria = Criteria {
                scope,
                elo: elo.then_some(EloRange {
                    range: Bounds {
                        min: Some(2000),
                        max: None,
                    },
                    mode: EloMode::One,
                }),
                ..Default::default()
            };
            let mut out = vec![];
            p.fragment_visit_scoped(
                &f,
                &Filter::All,
                &CompiledMetadata::new(criteria)?,
                Occurrences::All,
                prune,
                c,
                |id, hits| {
                    assert!(!hits.is_empty());
                    out.push(id);
                    Ok(())
                },
            )?;
            Ok(out)
        };
        db.read(|p, c| {
            assert_eq!(p.playable_record(ids[1], c)?, record);
            let analysis_only = CompiledMetadata::new(Criteria {
                scope: Eligibility::Analysis,
                ..Default::default()
            })?;
            assert!(!p.fragment_scope_empty(&analysis_only, c)?);
            for prune in [false, true] {
                assert_eq!(read(p, c, Eligibility::Games, false, prune)?, vec![ids[0]]);
                assert_eq!(
                    read(p, c, Eligibility::Analysis, false, prune)?,
                    vec![ids[1]]
                );
                assert_eq!(
                    read(p, c, Eligibility::GamesAndAnalysis, false, prune)?,
                    ids
                );
                assert_eq!(
                    read(p, c, Eligibility::GamesAndAnalysis, true, prune)?,
                    vec![ids[0]]
                );
                assert!(read(p, c, Eligibility::GuidingTexts, false, prune).is_err());
            }
            assert_eq!(p.verify(c)?, 2);
            Ok(())
        })
        .unwrap();
        assert!(db
            .apply(sid, vec![Mutation::Replace(record.game.clone())], &c)
            .is_err());
        let mut replacement = record.clone();
        replacement.attributes.annotator = Some("Annotated analysis".into());
        assert!(db
            .apply(
                sid,
                vec![
                    Mutation::ReplaceRecord(replacement.clone()),
                    Mutation::Delete(GameId(u64::MAX))
                ],
                &c
            )
            .is_err());
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(p.playable_record(ids[1], c)?, record);
            Ok(())
        })
        .unwrap();
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::ReplaceRecord(replacement.clone())], &c)
            .unwrap();
        assert_eq!(
            (
                stats.fact_writes,
                stats.summary_writes,
                stats.index.posting_writes
            ),
            (1, 0, 0)
        );
        let compact = root.join("compact");
        db.compact_copy(&compact).unwrap();
        let sealed = UnifiedLab::open_readonly(&compact, &root, MAP_BYTES).unwrap();
        sealed
            .read(|p, c| {
                assert_eq!(p.id(), next);
                assert_eq!(p.playable_record(ids[1], c)?, replacement);
                assert_eq!(
                    read(p, c, Eligibility::Analysis, false, true)?,
                    vec![ids[1]]
                );
                assert_eq!(p.verify(c)?, 2);
                Ok(())
            })
            .unwrap();
        sealed.close();
        let (_, _, stats) = db
            .apply_measured(next, vec![Mutation::Delete(ids[1])], &c)
            .unwrap();
        assert_eq!(stats.fact_writes, 1);
        db.read(|p, c| {
            assert_eq!(read(p, c, Eligibility::Analysis, false, true)?, vec![]);
            let analysis_only = CompiledMetadata::new(Criteria {
                scope: Eligibility::Analysis,
                ..Default::default()
            })?;
            assert!(p.fragment_scope_empty(&analysis_only, c)?);
            assert!(!p.fragment_scope_empty(&CompiledMetadata::new(Criteria::default())?, c)?);
            let cancelled = Cancel::default();
            cancelled.cancel();
            assert_eq!(
                p.fragment_scope_empty(&analysis_only, &cancelled),
                Err(Error::Cancelled)
            );
            assert_eq!(p.verify(c)?, 1);
            Ok(())
        })
        .unwrap();
        db.close();
    }

    #[test]
    fn incremental_mutations_and_common_position_transitions() {
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "mutable-native").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let path = root.join("db");
        let db = UnifiedLab::open(&path, &root, Some([9; 16])).unwrap();
        let c = Cancel::default();
        let mut base = plybyte_conformance::sample_game();
        base.header.white_elo = Fact::Value(2100);
        base.header.black_elo = Fact::Value(2200);
        let mut sid = db.read(|p, _| Ok(p.id())).unwrap();
        let mut games = Vec::new();
        let q = Query {
            filter: Filter::All,
            position: Some(PositionQuery {
                position: Position::Exact(base.start.clone()),
                scope: Scope::AllVariations,
                occurrences: Occurrences::All,
            }),
            sort: Sort::Id,
        };
        let check = |db: &UnifiedLab, games: &[Game], sid: Snapshot| {
            db.read(|p, c| {
                assert_eq!(p.id(), sid);
                let rows = plybyte_conformance::query(games, &q, c)?;
                assert_eq!(p.query(&q, c)?, rows);
                let mut actual = Vec::new();
                let mut after = None;
                loop {
                    let page = p.page(
                        &q,
                        &PageRequest {
                            limit: 17,
                            after,
                            exact_total: true,
                        },
                        c,
                    )?;
                    assert_eq!(page.exact_total, Some(rows.len() as u64));
                    actual.extend(page.rows);
                    after = page.next;
                    if after.is_none() {
                        break;
                    }
                }
                assert_eq!(actual, rows);

                assert_eq!(p.aggregate(&q, c)?, plybyte_conformance::aggregate(&rows));
                assert_eq!(p.verify(c)?, games.len());
                Ok(())
            })
            .unwrap();
        };
        for i in 0..145 {
            let (next, ids, stats) = db
                .apply_measured(sid, vec![Mutation::Insert(base.clone())], &c)
                .unwrap();
            sid = next;
            let mut g = base.clone();
            g.header.id = ids[0];
            games.push(g);
            if i == 8 {
                assert!(stats.index.promotions > 0);
            }
            if i == 0 || i == 7 || i == 8 || i == 127 || i == 144 {
                check(&db, &games, sid);
            }
        }
        let mut changed = games[0].clone();
        changed.header.event.name = Some("only text".into());
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(changed.clone())], &c)
            .unwrap();
        sid = next;
        assert_eq!(
            (
                stats.move_writes,
                stats.annotation_writes,
                stats.index.posting_writes,
                stats.index.aggregate_writes
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(stats.header_writes, 1);
        games[0] = changed.clone();
        changed.line.initial_comments.push("comment only".into());
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(changed.clone())], &c)
            .unwrap();
        sid = next;
        assert_eq!(
            (
                stats.header_writes,
                stats.move_writes,
                stats.index.posting_writes,
                stats.index.aggregate_writes
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(stats.annotation_writes, 1);
        games[0] = changed.clone();
        changed.header.white_elo = Fact::Value(2490);
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(changed.clone())], &c)
            .unwrap();
        sid = next;
        assert_eq!((stats.move_writes, stats.index.posting_writes), (0, 0));
        assert!(stats.index.aggregate_writes > 0);
        games[0] = changed.clone();
        check(&db, &games, sid);
        // Verify dedup candidate replay before and after annotation edit.
        db.read(|p, c| {
            assert_eq!(p.duplicates(&base, c)?.len(), 144);
            assert_eq!(p.duplicates(&changed, c)?, vec![changed.header.id]);
            Ok(())
        })
        .unwrap();
        // Actual old snapshot remains readable while another native writer commits.
        let old = sid;
        let mut changed = games[1].clone();
        changed.header.black_elo = Fact::Value(2345);
        let next = std::thread::scope(|scope| {
            db.read(|p, c| {
                let before = p.aggregate(&q, c)?;
                let (next, _, stats) = scope
                    .spawn(|| {
                        db.apply_measured(
                            old,
                            vec![Mutation::Replace(changed.clone())],
                            &Cancel::default(),
                        )
                    })
                    .join()
                    .unwrap()?;
                assert_eq!(stats.index.posting_writes, 0);
                assert_eq!(p.id(), old);
                assert_eq!(p.aggregate(&q, c)?, before);
                Ok(next)
            })
            .unwrap()
        });
        sid = next;
        games[1] = changed;
        check(&db, &games, sid);
        // Replace a mainline and its variation tree, then restore it.
        let mut alternate = plybyte_conformance::fixtures::semantic_games()
            .unwrap()
            .into_iter()
            .find(|g| g.line.moves != base.line.moves)
            .unwrap();
        alternate.header.id = games[0].header.id;
        let (next, _, stats) = db
            .apply_measured(sid, vec![Mutation::Replace(alternate.clone())], &c)
            .unwrap();
        sid = next;
        assert!(stats.index.posting_writes > 0);
        games[0] = alternate;
        check(&db, &games, sid);
        while let Some(g) = games.pop() {
            let (next, _, stats) = db
                .apply_measured(sid, vec![Mutation::Delete(g.header.id)], &c)
                .unwrap();
            sid = next;
            if games.len() == 8 {
                assert!(stats.index.demotions > 0);
            }
            if [128, 8, 1, 0].contains(&games.len()) {
                check(&db, &games, sid);
            }
        }
        db.close();
    }

    #[test]
    fn stale_production_seals_fall_back_safely_and_future_versions_fail_closed() {
        use chessdb::{query as q, MoveNumbering};
        let root =
            plybyte_index::create_scratch_dir(&std::env::temp_dir(), "stale-prod-seal").unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let db_path = root.join("db.pbyte");
        create_native_file(&db_path, 64 * 1024 * 1024).unwrap();
        let db = UnifiedLab::initialize_profile(
            &db_path,
            [91; 16],
            ProfileOptions::EXTENDED.with_material_bounds(true),
            64 * 1024 * 1024,
            Duration::from_secs(60),
        )
        .unwrap();
        let c = Cancel::default();
        let mut sid = db.read(|p, _| Ok(p.id())).unwrap();
        let sample = plybyte_conformance::sample_game();
        let batch = vec![Mutation::Insert(sample.clone()); 40];
        sid = db.apply(sid, batch, &c).unwrap().0;
        sid = db.rebuild_profile(sid, &c).unwrap();

        let e4_board = Start::Fen {
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
            chess960: false,
        }
        .board()
        .unwrap();
        let e4_target = q::ExactPosition::from_board(&e4_board);
        let q_exact = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Exact(e4_target.clone())),
                q::Window::new(
                    1,
                    u16::MAX,
                    1,
                    MoveNumbering::Relative,
                    q::VariationScope::AllVariations,
                )
                .unwrap(),
            )
            .unwrap(),
        )));
        let q_wit = q_exact.clone().with_projection(q::Projection::AllWitnesses);
        let req = q::PageRequest::new(10).unwrap().with_total();

        let (expected_page, expected_wit_count) = db
            .read(|p, c| {
                assert_eq!(
                    p.profile()?,
                    ProfileOptions::EXTENDED.with_material_bounds(true)
                );
                assert_eq!(p.verify(c)?, 40);
                let page = p.shared_query_page(&q_exact, &req, c)?;
                let mut count = 0usize;
                p.shared_visit_exact_witnesses(&q_wit, c, |_, ws| {
                    count += ws.len();
                    Ok(())
                })?;
                Ok((page, count))
            })
            .unwrap();
        assert_eq!(expected_page.exact_total, Some(40));
        assert!(expected_wit_count >= 40);

        // Stale every production seal generation by writing generation 0 into each seal.
        // Queries must fall back to exact replay without empty results or false exclusions.
        {
            let mut w = db.env.write_txn().unwrap();
            for key_bytes in [
                AccelLane::Prod.hybrid_seal(),
                AccelLane::Prod.meta_seal(),
                AccelLane::Prod.summary_seal(),
            ] {
                let mut raw = db.tables.meta.get(&w, key_bytes).unwrap().unwrap().to_vec();
                raw[..8].copy_from_slice(&0u64.to_le_bytes());
                db.tables.meta.put(&mut w, key_bytes, &raw).unwrap();
            }
            // Stale occurrence seal (generation at bytes 1..9)
            let mut occ_raw = db
                .tables
                .meta
                .get(&w, b"pbyte-occ-v1-state")
                .unwrap()
                .unwrap()
                .to_vec();
            occ_raw[1..9].copy_from_slice(&0u64.to_le_bytes());
            db.tables
                .meta
                .put(&mut w, b"pbyte-occ-v1-state", &occ_raw)
                .unwrap();
            // Stale profile descriptor (generation at bytes 9..17)
            let mut prof_raw = db
                .tables
                .meta
                .get(&w, PROFILE_DESCRIPTOR_KEY)
                .unwrap()
                .unwrap()
                .to_vec();
            prof_raw[9..17].copy_from_slice(&0u64.to_le_bytes());
            db.tables
                .meta
                .put(&mut w, PROFILE_DESCRIPTOR_KEY, &prof_raw)
                .unwrap();
            w.commit().unwrap();
        }

        db.read(|p, c| {
            // Stale profile falls back cleanly to Compact reporting and exact replay.
            assert_eq!(p.profile()?, ProfileOptions::COMPACT);
            assert_eq!(p.extended_occurrence_positions()?, 0);
            assert!(!p.extended_covers_position(&e4_target)?);
            let page = p.shared_query_page(&q_exact, &req, c)?;
            assert_eq!(page.exact_total, expected_page.exact_total);
            assert_eq!(page.ids, expected_page.ids);
            let mut count = 0usize;
            p.shared_visit_exact_witnesses(&q_wit, c, |_, ws| {
                count += ws.len();
                Ok(())
            })?;
            assert_eq!(count, expected_wit_count);
            Ok(())
        })
        .unwrap();

        // Explicit set_profile restores full Extended coverage & verification.
        let sid = db
            .set_profile(sid, ProfileOptions::EXTENDED.with_material_bounds(true), &c)
            .unwrap();
        db.read(|p, c| {
            assert_eq!(p.id(), sid);
            assert_eq!(p.verify(c)?, 40);
            Ok(())
        })
        .unwrap();

        // Future unsupported profile descriptor version fails closed on open.
        let saved_prof = {
            let mut w = db.env.write_txn().unwrap();
            let orig = db
                .tables
                .meta
                .get(&w, PROFILE_DESCRIPTOR_KEY)
                .unwrap()
                .unwrap()
                .to_vec();
            let mut future = orig.clone();
            future[0] = 99;
            db.tables
                .meta
                .put(&mut w, PROFILE_DESCRIPTOR_KEY, &future)
                .unwrap();
            w.commit().unwrap();
            orig
        };
        db.close();
        assert!(matches!(
            UnifiedLab::open_configured(
                &db_path,
                None,
                true,
                64 * 1024 * 1024,
                Duration::from_secs(60)
            ),
            Err(Error::Unsupported(_))
        ));

        // Restore profile descriptor and corrupt occurrence seal version -> also fails closed.
        {
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(64 * 1024 * 1024)
                    .max_dbs(10)
                    .flags(EnvFlags::NO_SUB_DIR)
                    .open(&db_path)
            }
            .unwrap();
            let mut w = env.write_txn().unwrap();
            let meta = env
                .open_database::<Bytes, Bytes>(&w, Some("meta"))
                .unwrap()
                .unwrap();
            meta.put(&mut w, PROFILE_DESCRIPTOR_KEY, &saved_prof)
                .unwrap();
            let mut occ = meta
                .get(&w, b"pbyte-occ-v1-state")
                .unwrap()
                .unwrap()
                .to_vec();
            occ[0] = 99;
            meta.put(&mut w, b"pbyte-occ-v1-state", &occ).unwrap();
            w.commit().unwrap();
        }
        assert!(matches!(
            UnifiedLab::open_configured(
                &db_path,
                None,
                true,
                64 * 1024 * 1024,
                Duration::from_secs(60)
            ),
            Err(Error::Unsupported(_))
        ));

        // Corrupt descriptor format_revision, index_version, profile code, flags, or delete descriptor -> fail closed.
        for mutate in [
            |b: &mut Vec<u8>| b[1..5].copy_from_slice(&99u32.to_le_bytes()),
            |b: &mut Vec<u8>| b[7..9].copy_from_slice(&99u16.to_le_bytes()),
            |b: &mut Vec<u8>| b[5] = 7,
            |b: &mut Vec<u8>| b[6] = 0x80,
        ] {
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(64 * 1024 * 1024)
                    .max_dbs(10)
                    .flags(EnvFlags::NO_SUB_DIR)
                    .open(&db_path)
            }
            .unwrap();
            let mut w = env.write_txn().unwrap();
            let meta = env
                .open_database::<Bytes, Bytes>(&w, Some("meta"))
                .unwrap()
                .unwrap();
            let mut bad_prof = saved_prof.clone();
            mutate(&mut bad_prof);
            meta.put(&mut w, PROFILE_DESCRIPTOR_KEY, &bad_prof).unwrap();
            w.commit().unwrap();
            drop(env);
            assert!(matches!(
                UnifiedLab::open_configured(
                    &db_path,
                    None,
                    true,
                    64 * 1024 * 1024,
                    Duration::from_secs(60)
                ),
                Err(Error::Unsupported(_))
            ));
        }

        // Delete profile descriptor completely -> fail closed.
        {
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(64 * 1024 * 1024)
                    .max_dbs(10)
                    .flags(EnvFlags::NO_SUB_DIR)
                    .open(&db_path)
            }
            .unwrap();
            let mut w = env.write_txn().unwrap();
            let meta = env
                .open_database::<Bytes, Bytes>(&w, Some("meta"))
                .unwrap()
                .unwrap();
            meta.delete(&mut w, PROFILE_DESCRIPTOR_KEY).unwrap();
            w.commit().unwrap();
        }
        assert!(matches!(
            UnifiedLab::open_configured(
                &db_path,
                None,
                true,
                64 * 1024 * 1024,
                Duration::from_secs(60)
            ),
            Err(Error::Unsupported(_))
        ));

        // Legacy unpublished experimental schemas P0LAB05..P0LAB09 fail closed with Error::Unsupported.
        for legacy_tag in [
            b"P0LAB05\x00checksum-off-4k-fp48-fragment1-compact1",
            b"P0LAB06\x00checksum-off-4k-fp48-fragment1-compact1",
            b"P0LAB07\x00checksum-off-4k-fp48-fragment1-compact1",
            b"P0LAB08\x00checksum-off-4k-fp48-fragment1-compact1",
            b"P0LAB09\x00checksum-off-4k-fp48-fragment1-compact1",
        ] {
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(64 * 1024 * 1024)
                    .max_dbs(10)
                    .flags(EnvFlags::NO_SUB_DIR)
                    .open(&db_path)
            }
            .unwrap();
            let mut w = env.write_txn().unwrap();
            let meta = env
                .open_database::<Bytes, Bytes>(&w, Some("meta"))
                .unwrap()
                .unwrap();
            let mut st = legacy_tag.to_vec();
            st.extend_from_slice(&[0u8; 96]);
            meta.put(&mut w, b"state", &st).unwrap();
            meta.put(&mut w, PROFILE_DESCRIPTOR_KEY, &saved_prof)
                .unwrap();
            w.commit().unwrap();
            drop(env);
            assert!(matches!(
                UnifiedLab::open_configured(
                    &db_path,
                    None,
                    true,
                    64 * 1024 * 1024,
                    Duration::from_secs(60)
                ),
                Err(Error::Unsupported(_))
            ));
        }
    }

    #[test]
    fn unexpected_runtime_version_fails_before_file_creation_or_mutation() {
        let dir = std::env::temp_dir().join(format!(
            "plybyte-bad-runtime-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("must-not-exist.pbyte");
        for bad_ver in [(0, 9, 70), (1, 0, 2), (1, 0, 4), (2, 0, 0)] {
            assert!(matches!(
                create_native_file_checked(&missing, 64 * 1024 * 1024, bad_ver),
                Err(Error::Unsupported(_))
            ));
            assert!(
                !missing.exists(),
                "file created for bad runtime {bad_ver:?}"
            );
        }
        // Existing valid database file must remain byte-unchanged when rejected.
        let existing = dir.join("existing.pbyte");
        create_native_file(&existing, 64 * 1024 * 1024).unwrap();
        let db = UnifiedLab::initialize_profile(
            &existing,
            [0x33; 16],
            ProfileOptions::BALANCED,
            64 * 1024 * 1024,
            Duration::from_secs(60),
        )
        .unwrap();
        db.close();
        let before = std::fs::read(&existing).unwrap();
        for bad_ver in [(0, 9, 70), (1, 0, 2)] {
            assert!(matches!(
                create_native_file_checked(&existing, 64 * 1024 * 1024, bad_ver),
                Err(Error::Unsupported(_))
            ));
            assert!(matches!(
                check_official_runtime(bad_ver),
                Err(Error::Unsupported(_))
            ));
            assert_eq!(std::fs::read(&existing).unwrap(), before);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
