//! Experimental segmented binary move store. Not a production format.
#![forbid(unsafe_code)]
use plybyte_core::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const FILES: [&str; 4] = ["offsets", "headers", "moves", "annotations"];
const WIDTH: u64 = 32;
const LEASE_VERSION: u32 = 2;
const COMPRESSED_VERSION: u32 = 3;
const LEASE_FILE: &str = "readers.lock";
const MAX_RECORD: u64 = 64 * 1024 * 1024;

fn io(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}
fn json(e: serde_json::Error) -> Error {
    Error::Corrupt(e.to_string())
}
fn bad(s: &str) -> Error {
    Error::Corrupt(s.into())
}
fn digest(p: &Path) -> Result<String> {
    let mut f = File::open(p).map_err(io)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
#[cfg(unix)]
fn sync_dir(p: &Path) -> Result<()> {
    File::open(p).map_err(io)?.sync_all().map_err(io)
}
#[cfg(not(unix))]
fn sync_dir(_: &Path) -> Result<()> {
    Err(Error::Unsupported("directory durability"))
}
fn ensure_publication_supported() -> Result<()> {
    if cfg!(unix) {
        Ok(())
    } else {
        Err(Error::Unsupported("directory durability"))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Segment {
    name: String,
    count: u64,
    first: u64,
    last: u64,
    lengths: [u64; 4],
    hashes: [String; 4],
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    snapshot: SnapshotId,
    high_water: u64,
    segments: Vec<Segment>,
}

#[derive(Serialize, Deserialize)]
struct Sidecar {
    initial: Vec<String>,
    nodes: Vec<(Annotation, Vec<Line>)>,
}

fn encode_annotation(version: u32, raw: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>> {
    if raw.len() as u64 > MAX_RECORD {
        return Err(Error::Invalid("annotation record too large".into()));
    }
    if version != COMPRESSED_VERSION {
        return Ok(std::borrow::Cow::Borrowed(raw));
    }
    #[cfg(feature = "compressed-annotations")]
    {
        let compressed = zstd::bulk::compress(raw, 3).map_err(io)?;
        let mut out = Vec::new();
        if compressed.len() + 5 < raw.len() {
            out.push(1);
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(&compressed);
        } else {
            out.push(0);
            out.extend_from_slice(raw);
        }
        Ok(std::borrow::Cow::Owned(out))
    }
    #[cfg(not(feature = "compressed-annotations"))]
    Err(Error::Unsupported("compressed annotations feature"))
}
fn decode_annotation(version: u32, bytes: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>> {
    if version != COMPRESSED_VERSION {
        return Ok(std::borrow::Cow::Borrowed(bytes));
    }
    #[cfg(feature = "compressed-annotations")]
    {
        match bytes.first() {
            Some(0) => Ok(std::borrow::Cow::Borrowed(&bytes[1..])),
            Some(1) => {
                let len = u32::from_le_bytes(
                    bytes
                        .get(1..5)
                        .ok_or_else(|| bad("annotation frame"))?
                        .try_into()
                        .unwrap(),
                ) as usize;
                if len == 0 || len as u64 > MAX_RECORD {
                    return Err(bad("annotation decoded length"));
                }
                let raw = zstd::bulk::decompress(&bytes[5..], len)
                    .map_err(|e| Error::Corrupt(e.to_string()))?;
                if raw.len() != len {
                    return Err(bad("annotation decoded length"));
                }
                Ok(std::borrow::Cow::Owned(raw))
            }
            _ => Err(bad("annotation encoding")),
        }
    }
    #[cfg(not(feature = "compressed-annotations"))]
    Err(Error::Unsupported("compressed annotations feature"))
}

// The lock inode is never removed; the OS releases its advisory lock on exit.
struct Lock {
    _file: File,
}
impl Lock {
    fn acquire(root: &Path) -> Result<Self> {
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("publisher.lock"))
            .map_err(io)?;
        fs4::FileExt::try_lock(&f).map_err(|e| match e {
            fs4::TryLockError::WouldBlock => Error::Conflict,
            other => Error::Io(other.to_string()),
        })?;
        Ok(Self { _file: f })
    }
}

// Version 2 is explicitly incompatible with old, unleased readers. All
// supported readers hold a shared lease before opening segment files, and
// reclamation needs an exclusive lease plus the publisher lock.
fn init_leases(root: &Path) -> Result<()> {
    let f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(LEASE_FILE))
        .map_err(io)?;
    f.sync_all().map_err(io)?;
    sync_dir(root)
}
fn lease(root: &Path, exclusive: bool) -> Result<File> {
    let f = if exclusive {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(root.join(LEASE_FILE))
            .map_err(io)?
    } else {
        File::open(root.join(LEASE_FILE)).map_err(io)?
    };
    let locked = if exclusive {
        fs4::FileExt::try_lock(&f)
    } else {
        fs4::FileExt::try_lock_shared(&f)
    };
    locked.map_err(|e| match e {
        fs4::TryLockError::WouldBlock => Error::Conflict,
        other => Error::Io(other.to_string()),
    })?;
    Ok(f)
}
fn load_manifest(root: &Path) -> Result<Manifest> {
    serde_json::from_reader(File::open(root.join("manifest.json")).map_err(io)?).map_err(json)
}
fn segment_name(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("seg-") else {
        return false;
    };
    let Some((generation, suffix)) = rest.split_once('-') else {
        return false;
    };
    let canonical = |n: &str| n.parse::<u64>().ok().is_some_and(|x| x.to_string() == n);
    canonical(generation) && canonical(suffix)
}

/// Identical on-disk format; legacy mode is retained solely for paired measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadStrategy {
    LegacySeek,
    Positioned,
    Buffered,
}
struct Reader {
    version: u32,
    desc: Segment,
    files: [File; 4],
    seek_guard: Mutex<()>,
    strategy: ReadStrategy,
}
impl Reader {
    fn open(root: &Path, desc: Segment, strategy: ReadStrategy, version: u32) -> Result<Self> {
        // Names generated by publisher, never arbitrary paths from a manifest.
        if !segment_name(&desc.name)
            || desc.count == 0
            || desc.first == 0
            || desc.last < desc.first
            || desc.count > desc.last - desc.first + 1
            || desc.lengths[0]
                != desc
                    .count
                    .checked_mul(WIDTH)
                    .ok_or_else(|| bad("index size"))?
        {
            return Err(bad("invalid segment descriptor"));
        }
        let mut files = Vec::new();
        for (i, name) in FILES.iter().enumerate() {
            let f = File::open(root.join(&desc.name).join(name)).map_err(io)?;
            if f.metadata().map_err(io)?.len() != desc.lengths[i] {
                return Err(bad("segment length"));
            }
            files.push(f);
        }
        let r = Self {
            version,
            desc,
            files: files.try_into().map_err(|_| bad("file count"))?,
            seek_guard: Mutex::new(()),
            strategy,
        };
        if r.index(0)?[0] != r.desc.first
            || r.index(r.desc.count - 1)?[0] != r.desc.last
            || r.index(r.desc.count - 1)?[1..] != r.desc.lengths[1..]
        {
            return Err(bad("index boundary"));
        }
        Ok(r)
    }
    fn read(&self, file: usize, offset: u64, out: &mut [u8]) -> Result<()> {
        if out.is_empty() {
            return Ok(());
        }
        #[cfg(unix)]
        if self.strategy != ReadStrategy::LegacySeek {
            use std::os::unix::fs::FileExt;
            return self.files[file].read_exact_at(out, offset).map_err(io);
        }
        // Windows/other platforms retain safe serialized seeks until native
        // positioned-read behavior is tested there.
        let _guard = self.seek_guard.lock().map_err(|_| bad("reader lock"))?;
        let mut f = &self.files[file];
        f.seek(SeekFrom::Start(offset)).map_err(io)?;
        f.read_exact(out).map_err(io)
    }
    fn index(&self, i: u64) -> Result<[u64; 4]> {
        if i >= self.desc.count {
            return Err(Error::NotFound);
        }
        let mut b = [0u8; 32];
        self.read(0, i * WIDTH, &mut b)?;
        Ok(std::array::from_fn(|j| {
            u64::from_le_bytes(b[j * 8..j * 8 + 8].try_into().unwrap())
        }))
    }
    fn find(&self, id: u64) -> Result<u64> {
        // Dense IDs dominate reference collections. Validate the candidate
        // record rather than assuming density or trusting manifest endpoints.
        if self.strategy != ReadStrategy::LegacySeek {
            if let Some(i) = id.checked_sub(self.desc.first) {
                if i < self.desc.count && self.index(i)?[0] == id {
                    return Ok(i);
                }
            }
        }
        let (mut lo, mut hi) = (0, self.desc.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.index(mid)?[0] < id {
                lo = mid + 1
            } else {
                hi = mid
            }
        }
        if lo == self.desc.count || self.index(lo)?[0] != id {
            return Err(Error::NotFound);
        }
        Ok(lo)
    }
    fn bounds(&self, i: u64) -> Result<([u64; 4], [u64; 4])> {
        if i >= self.desc.count {
            return Err(Error::NotFound);
        }
        if i == 0 {
            return Ok(([0; 4], self.index(i)?));
        }
        let mut bytes = [0u8; 64];
        self.read(0, (i - 1) * WIDTH, &mut bytes)?;
        let decode = |offset: usize| {
            std::array::from_fn(|j| {
                let start = offset + j * 8;
                u64::from_le_bytes(bytes[start..start + 8].try_into().unwrap())
            })
        };
        Ok((decode(0), decode(32)))
    }
    fn blob(&self, file: usize, start: u64, end: u64) -> Result<Vec<u8>> {
        let len = end
            .checked_sub(start)
            .filter(|n| *n <= MAX_RECORD && end <= self.desc.lengths[file])
            .ok_or_else(|| bad("record range"))?;
        let mut b = vec![0; len as usize];
        self.read(file, start, &mut b)?;
        Ok(b)
    }
    fn bytes(&self, i: u64, file: usize) -> Result<Vec<u8>> {
        if self.strategy != ReadStrategy::LegacySeek {
            let (start, end) = self.bounds(i)?;
            return self.blob(file, start[file], end[file]);
        }
        let end = self.index(i)?[file];
        let start = if i == 0 { 0 } else { self.index(i - 1)?[file] };
        self.blob(file, start, end)
    }
    fn decode_header(bytes: &[u8], id: u64) -> Result<(Header, Start)> {
        let result: (Header, Start) = serde_json::from_slice(bytes).map_err(json)?;
        if result.0.id.0 != id {
            return Err(bad("header id"));
        }
        Ok(result)
    }
    fn header_start(&self, i: u64) -> Result<(Header, Start)> {
        if self.strategy != ReadStrategy::LegacySeek {
            let (start, end) = self.bounds(i)?;
            return Self::decode_header(&self.blob(1, start[1], end[1])?, end[0]);
        }
        Self::decode_header(&self.bytes(i, 1)?, self.index(i)?[0])
    }
    fn game_at(&self, i: u64) -> Result<Game> {
        let ((header, start), raw, ann) = if self.strategy != ReadStrategy::LegacySeek {
            let (lo, hi) = self.bounds(i)?;
            (
                Self::decode_header(&self.blob(1, lo[1], hi[1])?, hi[0])?,
                self.blob(2, lo[2], hi[2])?,
                self.blob(3, lo[3], hi[3])?,
            )
        } else {
            (self.header_start(i)?, self.bytes(i, 2)?, self.bytes(i, 3)?)
        };
        Self::decode_game(header, start, &raw, &ann, self.version)
    }
    fn decode_game(
        header: Header,
        start: Start,
        raw: &[u8],
        ann: &[u8],
        version: u32,
    ) -> Result<Game> {
        if !raw.len().is_multiple_of(2) || raw.len() / 2 != header.mainline_plies as usize {
            return Err(bad("move length"));
        }
        let mut nodes: Vec<Node> = raw
            .chunks_exact(2)
            .map(|b| Node {
                word: u16::from_le_bytes([b[0], b[1]]),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            })
            .collect();
        let initial_comments = if ann.is_empty() {
            vec![]
        } else {
            let bytes = decode_annotation(version, ann)?;
            let side: Sidecar = serde_json::from_slice(&bytes).map_err(json)?;
            if side.nodes.len() != nodes.len() {
                return Err(bad("annotation count"));
            }
            for (node, (annotation, alternatives)) in nodes.iter_mut().zip(side.nodes) {
                node.annotation = annotation;
                node.alternatives = alternatives
            }
            side.initial
        };
        Ok(Game {
            header,
            start,
            line: Line {
                initial_comments,
                moves: nodes,
            },
        })
    }
    // Sequential reads use independent logical cursors over the pinned
    // file descriptors, never reopen a generation by pathname.
    fn visit(
        &self,
        full: bool,
        cancel: &Cancel,
        mut visitor: impl FnMut(Header, Start, &[u8], &[u8]) -> Result<()>,
    ) -> Result<()> {
        let mut readers: Vec<_> = (0..if full { 4 } else { 2 })
            .map(|file| {
                BufReader::with_capacity(
                    128 * 1024,
                    Sequential {
                        reader: self,
                        file,
                        offset: 0,
                    },
                )
            })
            .collect();
        let mut previous = [0u64; 4];
        let mut blobs: [Vec<u8>; 3] = std::array::from_fn(|_| Vec::new());
        for _ in 0..self.desc.count {
            cancel.check()?;
            let mut idx = [0u8; 32];
            readers[0].read_exact(&mut idx).map_err(io)?;
            let current: [u64; 4] = std::array::from_fn(|i| {
                u64::from_le_bytes(idx[i * 8..i * 8 + 8].try_into().unwrap())
            });
            if current[0] <= previous[0] {
                return Err(bad("nonmonotonic id"));
            }
            for file in 1..4 {
                let len = current[file]
                    .checked_sub(previous[file])
                    .filter(|n| *n <= MAX_RECORD && current[file] <= self.desc.lengths[file])
                    .ok_or_else(|| bad("record range"))?;
                if file < readers.len() {
                    let buf = &mut blobs[file - 1];
                    buf.resize(len as usize, 0);
                    readers[file].read_exact(buf).map_err(io)?;
                }
            }
            let (h, start) = Self::decode_header(&blobs[0], current[0])?;
            visitor(h, start, &blobs[1], &blobs[2])?;
            previous = current;
        }
        if previous[1..] != self.desc.lengths[1..] {
            return Err(bad("index boundary"));
        }
        Ok(())
    }
}

struct Sequential<'a> {
    reader: &'a Reader,
    file: usize,
    offset: u64,
}
impl Read for Sequential<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = out.len().min(
            (self.reader.desc.lengths[self.file] - self.offset).min(usize::MAX as u64) as usize,
        );
        self.reader
            .read(self.file, self.offset, &mut out[..n])
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        self.offset += n as u64;
        Ok(n)
    }
}

pub struct Sealed {
    root: PathBuf,
    manifest: Manifest,
    readers: Vec<Reader>,
    _lease: Option<File>,
}
impl Sealed {
    pub fn open(root: &Path) -> Result<Self> {
        Self::open_with(root, ReadStrategy::Positioned)
    }
    pub fn open_with(root: &Path, strategy: ReadStrategy) -> Result<Self> {
        let initial = load_manifest(root)?;
        let reader_lease = match initial.version {
            1 => None,
            LEASE_VERSION => Some(lease(root, false)?),
            COMPRESSED_VERSION if cfg!(feature = "compressed-annotations") => {
                Some(lease(root, false)?)
            }
            COMPRESSED_VERSION => return Err(Error::Unsupported("compressed annotations feature")),
            _ => return Err(bad("manifest version")),
        };
        // A publisher may have advanced between the first manifest read and
        // acquisition of the lease. Open the latest complete manifest.
        let manifest = load_manifest(root)?;
        if manifest.version != initial.version {
            return Err(Error::Conflict);
        }
        Self::open_manifest(root, manifest, strategy, reader_lease)
    }
    fn open_manifest(
        root: &Path,
        manifest: Manifest,
        strategy: ReadStrategy,
        reader_lease: Option<File>,
    ) -> Result<Self> {
        let mut last = 0;
        let mut readers = vec![];
        for s in &manifest.segments {
            if s.first <= last || s.last > manifest.high_water {
                return Err(bad("segment order"));
            }
            last = s.last;
            readers.push(Reader::open(root, s.clone(), strategy, manifest.version)?);
        }
        Ok(Self {
            root: root.into(),
            manifest,
            readers,
            _lease: reader_lease,
        })
    }
    fn locate(&self, id: GameId) -> Result<(&Reader, u64)> {
        let pos = self.readers.partition_point(|r| r.desc.last < id.0);
        let r = self.readers.get(pos).ok_or(Error::NotFound)?;
        Ok((r, r.find(id.0)?))
    }
    /// Reads only the hot move payload, without decoding header or annotation.
    pub fn move_bytes(&self, id: GameId) -> Result<Vec<u8>> {
        let (r, i) = self.locate(id)?;
        let b = r.bytes(i, 2)?;
        if !b.len().is_multiple_of(2) {
            return Err(bad("odd move payload"));
        }
        Ok(b)
    }
    pub fn game_id_at(&self, ordinal: u64) -> Result<GameId> {
        let mut i = ordinal;
        for r in &self.readers {
            if i < r.desc.count {
                return Ok(GameId(r.index(i)?[0]));
            }
            i -= r.desc.count;
        }
        Err(Error::NotFound)
    }
    pub fn high_water(&self) -> u64 {
        self.manifest.high_water
    }
    pub fn count(&self) -> u64 {
        self.readers.iter().map(|r| r.desc.count).sum()
    }
}

struct SegmentWriter {
    version: u32,
    dir: PathBuf,
    name: String,
    writers: Vec<BufWriter<File>>,
    lengths: [u64; 4],
    count: u64,
    first: u64,
    last: u64,
}
impl SegmentWriter {
    fn new(root: &Path, generation: u64, version: u32) -> Result<Self> {
        // Stale orphan paths are never reused or removed by a reader.
        let mut suffix = 0u64;
        let (dir, name) = loop {
            let name = format!("seg-{generation}-{suffix}");
            let dir = root.join(&name);
            match fs::create_dir(&dir) {
                Ok(()) => break (dir, name),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    suffix = suffix.checked_add(1).ok_or(Error::Conflict)?
                }
                Err(e) => return Err(io(e)),
            }
        };
        let mut writers = vec![];
        for f in FILES {
            writers.push(BufWriter::new(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(dir.join(f))
                    .map_err(io)?,
            ))
        }
        Ok(Self {
            version,
            dir,
            name,
            writers,
            lengths: [0; 4],
            count: 0,
            first: 0,
            last: 0,
        })
    }
    fn write(&mut self, file: usize, b: &[u8]) -> Result<()> {
        if b.len() as u64 > MAX_RECORD {
            return Err(Error::Invalid("record too large".into()));
        }
        self.writers[file].write_all(b).map_err(io)?;
        self.lengths[file] = self.lengths[file]
            .checked_add(b.len() as u64)
            .ok_or_else(|| bad("offset overflow"))?;
        Ok(())
    }
    fn add(&mut self, g: Game, cancel: &Cancel) -> Result<()> {
        let id = g.header.id.0;
        if id == 0 || id <= self.last || g.line.moves.len() != g.header.mainline_plies as usize {
            return Err(Error::Invalid("id order or move count".into()));
        }
        projection::validate_game(&g, cancel)?;
        let hdr = serde_json::to_vec(&(g.header, g.start)).map_err(json)?;
        let mut moves = Vec::with_capacity(g.line.moves.len() * 2);
        let mut annotated = !g.line.initial_comments.is_empty();
        let mut nodes = Vec::with_capacity(g.line.moves.len());
        for n in g.line.moves {
            moves.extend_from_slice(&n.word.to_le_bytes());
            annotated |= !n.annotation.before.is_empty()
                || !n.annotation.after.is_empty()
                || !n.annotation.nags.is_empty()
                || !n.alternatives.is_empty();
            nodes.push((n.annotation, n.alternatives));
        }
        self.write(1, &hdr)?;
        self.write(2, &moves)?;
        if annotated {
            let bytes = serde_json::to_vec(&Sidecar {
                initial: g.line.initial_comments,
                nodes,
            })
            .map_err(json)?;
            self.write(3, &encode_annotation(self.version, &bytes)?)?
        }
        let mut idx = [0u8; 32];
        for (j, n) in [id, self.lengths[1], self.lengths[2], self.lengths[3]]
            .iter()
            .enumerate()
        {
            idx[j * 8..j * 8 + 8].copy_from_slice(&n.to_le_bytes())
        }
        self.write(0, &idx)?;
        if self.count == 0 {
            self.first = id
        }
        self.last = id;
        self.count += 1;
        Ok(())
    }
    fn finish(mut self) -> Result<Option<Segment>> {
        if self.count == 0 {
            return Ok(None);
        }
        for w in &mut self.writers {
            w.flush().map_err(io)?;
            w.get_ref().sync_all().map_err(io)?
        }
        let mut hashes = vec![];
        for name in FILES {
            hashes.push(digest(&self.dir.join(name))?)
        }
        sync_dir(&self.dir)?;
        Ok(Some(Segment {
            name: self.name,
            count: self.count,
            first: self.first,
            last: self.last,
            lengths: self.lengths,
            hashes: hashes.try_into().map_err(|_| bad("hash count"))?,
        }))
    }
}
fn publish(root: &Path, m: &Manifest) -> Result<()> {
    let tmp = root.join("manifest.pending");
    // Under exclusive publisher lock: discard only the previous incomplete manifest.
    match fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io(e)),
    }
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(io)?;
    serde_json::to_writer(&mut f, m).map_err(json)?;
    f.sync_all().map_err(io)?;
    sync_dir(root)?;
    fs::rename(tmp, root.join("manifest.json")).map_err(io)?;
    sync_dir(root)
}
/// Seal a streaming snapshot; caller must supply source-local monotonic IDs.
/// Original source snapshot ID is preserved. No replacement of an existing target.
pub fn seal(root: &Path, source: &dyn Snapshot, high_water: u64, cancel: &Cancel) -> Result<()> {
    ensure_publication_supported()?;
    fs::create_dir_all(root).map_err(io)?;
    let _lock = Lock::acquire(root)?;
    if root.join("manifest.json").exists() {
        return Err(Error::Conflict);
    }
    init_leases(root)?;
    let mut w = SegmentWriter::new(root, source.id().generation, LEASE_VERSION)?;
    source.stream(cancel, &mut |g| {
        cancel.check()?;
        w.add(g, cancel)
    })?;
    if w.last > high_water {
        return Err(Error::Invalid("high water below existing ID".into()));
    }
    let segments = w.finish()?.into_iter().collect();
    cancel.check()?;
    publish(
        root,
        &Manifest {
            version: LEASE_VERSION,
            snapshot: source.id(),
            high_water,
            segments,
        },
    )
}
/// Stream initial records directly for fixture ingestion; same publication protocol.
pub fn create(
    root: &Path,
    snapshot: SnapshotId,
    high_water: u64,
    games: impl IntoIterator<Item = Result<Game>>,
    cancel: &Cancel,
) -> Result<()> {
    create_from_producer(root, snapshot, high_water, cancel, |emit| {
        for game in games {
            emit(game?)?;
        }
        Ok(())
    })
}
/// Stream from a push-based decoder without materializing the collection.
pub fn create_from_producer(
    root: &Path,
    snapshot: SnapshotId,
    high_water: u64,
    cancel: &Cancel,
    produce: impl FnOnce(&mut dyn FnMut(Game) -> Result<()>) -> Result<()>,
) -> Result<()> {
    create_encoded(root, snapshot, high_water, cancel, LEASE_VERSION, produce)
}
/// Opt-in experimental v3: per-record compressed annotation payloads.
#[cfg(feature = "compressed-annotations")]
pub fn create_compressed(
    root: &Path,
    snapshot: SnapshotId,
    high_water: u64,
    cancel: &Cancel,
    produce: impl FnOnce(&mut dyn FnMut(Game) -> Result<()>) -> Result<()>,
) -> Result<()> {
    create_encoded(
        root,
        snapshot,
        high_water,
        cancel,
        COMPRESSED_VERSION,
        produce,
    )
}
fn create_encoded(
    root: &Path,
    snapshot: SnapshotId,
    high_water: u64,
    cancel: &Cancel,
    version: u32,
    produce: impl FnOnce(&mut dyn FnMut(Game) -> Result<()>) -> Result<()>,
) -> Result<()> {
    ensure_publication_supported()?;
    fs::create_dir_all(root).map_err(io)?;
    let _lock = Lock::acquire(root)?;
    if root.join("manifest.json").exists() {
        return Err(Error::Conflict);
    }
    init_leases(root)?;
    let mut w = SegmentWriter::new(root, snapshot.generation, version)?;
    produce(&mut |game| {
        cancel.check()?;
        w.add(game, cancel)
    })?;
    if w.last > high_water {
        return Err(Error::Invalid("high water below existing ID".into()));
    }
    let segments = w.finish()?.into_iter().collect();
    cancel.check()?;
    publish(
        root,
        &Manifest {
            version,
            snapshot,
            high_water,
            segments,
        },
    )
}
/// Import the complete PGN tree, not a native mainline projection.
/// Caller supplies expected record count; malformed/cancelled input is never published.
pub fn create_pgn(
    root: &Path,
    snapshot: SnapshotId,
    expected_count: u64,
    input: impl std::io::BufRead,
    cancel: &Cancel,
) -> Result<()> {
    create_from_producer(root, snapshot, expected_count, cancel, |emit| {
        let count = pgn::read_pgn(input, cancel, emit)?;
        if count != expected_count {
            return Err(Error::Invalid("PGN record count differs".into()));
        }
        Ok(())
    })
}

/// Append only IDs above the persisted high-water mark. Existing readers remain pinned.
pub fn append(
    root: &Path,
    expected: SnapshotId,
    games: impl IntoIterator<Item = Result<Game>>,
    cancel: &Cancel,
) -> Result<SnapshotId> {
    ensure_publication_supported()?;
    let _lock = Lock::acquire(root)?;
    let mut m = Sealed::open(root)?.manifest.clone();
    if m.snapshot != expected {
        return Err(Error::Conflict);
    }
    let generation = m
        .snapshot
        .generation
        .checked_add(1)
        .ok_or(Error::Conflict)?;
    let mut w = SegmentWriter::new(root, generation, m.version)?;
    for g in games {
        cancel.check()?;
        let g = g?;
        if g.header.id.0 <= m.high_water {
            return Err(Error::Conflict);
        }
        w.add(g, cancel)?
    }
    let high_water = w.last;
    if let Some(s) = w.finish()? {
        m.segments.push(s);
        m.high_water = high_water;
        m.snapshot.generation = generation;
        cancel.check()?;
        publish(root, &m)?
    }
    Ok(m.snapshot)
}
/// Rewrites active records in ID order without changing identities. Retains old
/// segments for pinned readers; explicit lease-protected reclaim is separate.
pub fn compact(root: &Path, expected: SnapshotId, cancel: &Cancel) -> Result<SnapshotId> {
    ensure_publication_supported()?;
    let _lock = Lock::acquire(root)?;
    let old = Sealed::open(root)?;
    if old.id() != expected {
        return Err(Error::Conflict);
    }
    let generation = expected.generation.checked_add(1).ok_or(Error::Conflict)?;
    let mut w = SegmentWriter::new(root, generation, old.manifest.version)?;
    old.stream(cancel, &mut |g| w.add(g, cancel))?;
    let mut m = old.manifest.clone();
    m.segments = w.finish()?.into_iter().collect();
    m.snapshot.generation = generation;
    cancel.check()?;
    publish(root, &m)?;
    Ok(m.snapshot)
}
/// Explicit maintenance only, never run on open. Returns exact names/bytes
/// that are safe to reclaim, and deletes them only with execute=true.
/// Old-format roots lack lease enforcement and are therefore not eligible.
/// A caller holding a snapshot cannot reclaim until that snapshot is dropped.
/// No external process may modify a database directory behind the protocol.
#[derive(Debug, PartialEq, Eq)]
pub struct ReclaimReport {
    pub segments: Vec<String>,
    pub bytes: u64,
    pub executed: bool,
}
pub fn reclaim(
    root: &Path,
    expected: SnapshotId,
    execute: bool,
    cancel: &Cancel,
) -> Result<ReclaimReport> {
    #[cfg(not(unix))]
    {
        let _ = (root, expected, execute, cancel);
        return Err(Error::Unsupported("directory durability"));
    }
    #[cfg(unix)]
    {
        cancel.check()?;
        let _publisher = Lock::acquire(root)?;
        let manifest = load_manifest(root)?;
        if manifest.version != LEASE_VERSION
            && !(manifest.version == COMPRESSED_VERSION && cfg!(feature = "compressed-annotations"))
        {
            return Err(Error::Unsupported(
                "unleased manifest; reseal into a new root",
            ));
        }
        if manifest.snapshot != expected {
            return Err(Error::Conflict);
        }
        let _exclusive = lease(root, true)?;
        let live = Sealed::open_manifest(root, manifest, ReadStrategy::Buffered, None)?;
        // Do not remove recovery candidates unless the active generation is
        // complete and its manifest is durable.
        live.verify(cancel)?;
        File::open(root.join("manifest.json"))
            .map_err(io)?
            .sync_all()
            .map_err(io)?;
        sync_dir(root)?;
        let active: std::collections::BTreeSet<_> = live
            .manifest
            .segments
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        let mut candidates = Vec::new();
        let mut bytes = 0u64;
        for e in fs::read_dir(root).map_err(io)? {
            cancel.check()?;
            let e = e.map_err(io)?;
            let name = e.file_name().to_string_lossy().into_owned();
            if !segment_name(&name)
                || active.contains(name.as_str())
                || !e.file_type().map_err(io)?.is_dir()
            {
                continue;
            }
            let mut files = Vec::new();
            let mut total = 0u64;
            let mut safe = true;
            for member in fs::read_dir(e.path()).map_err(io)? {
                let member = member.map_err(io)?;
                if !member.file_type().map_err(io)?.is_file()
                    || !FILES.iter().any(|f| member.file_name() == *f)
                {
                    safe = false;
                    break;
                }
                total = total
                    .checked_add(member.metadata().map_err(io)?.len())
                    .ok_or_else(|| bad("reclaim size"))?;
                files.push(member.path());
            }
            if safe {
                bytes = bytes
                    .checked_add(total)
                    .ok_or_else(|| bad("reclaim size"))?;
                candidates.push((name, e.path(), files));
            }
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0));
        cancel.check()?;
        if execute {
            // A crash or cancellation can leave a partially removed retired
            // directory. A later pass safely reclaims the remaining members.
            for (_, dir, files) in &candidates {
                cancel.check()?;
                for p in files {
                    fs::remove_file(p).map_err(io)?;
                }
                fs::remove_dir(dir).map_err(io)?;
            }
            sync_dir(root)?;
        }
        Ok(ReclaimReport {
            segments: candidates.into_iter().map(|x| x.0).collect(),
            bytes,
            executed: execute,
        })
    }
}

fn matches(h: &Header, f: &Filter) -> bool {
    match f {
        Filter::All => true,
        Filter::Text { field, mode, value } => {
            let v = value.to_lowercase();
            let test = |s: Option<&str>| {
                s.is_some_and(|s| {
                    let s = s.to_lowercase();
                    match mode {
                        TextMatch::Exact => s == v,
                        TextMatch::Prefix => s.starts_with(&v),
                        TextMatch::Contains => s.contains(&v),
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
        Filter::Year { min, max } => h.date.year.is_some_and(|n| (*min..=*max).contains(&n)),
        Filter::EloBoth { min, max } => [h.white_elo, h.black_elo]
            .iter()
            .all(|n| n.is_some_and(|n| (*min..=*max).contains(&n))),
        Filter::Result(r) => h.result == *r,
        Filter::And(fs) => fs.iter().all(|f| matches(h, f)),
        Filter::Or(fs) => fs.iter().any(|f| matches(h, f)),
        Filter::Not(f) => !matches(h, f),
    }
}
fn sort_key(h: &Header, s: Sort) -> (bool, u64, u64) {
    match s {
        Sort::Id => (false, 0, h.id.0),
        Sort::YearAscending => (
            h.date.year.is_none(),
            h.date.year.unwrap_or_default() as u64,
            h.id.0,
        ),
        Sort::YearDescending => (
            h.date.year.is_none(),
            u16::MAX.saturating_sub(h.date.year.unwrap_or_default()) as u64,
            h.id.0,
        ),
        Sort::WhiteEloDescending => (
            h.white_elo.is_none(),
            u16::MAX.saturating_sub(h.white_elo.unwrap_or_default()) as u64,
            h.id.0,
        ),
    }
}
impl Snapshot for Sealed {
    fn id(&self) -> SnapshotId {
        self.manifest.snapshot
    }
    fn header(&self, id: GameId) -> Result<Header> {
        let (r, i) = self.locate(id)?;
        Ok(r.header_start(i)?.0)
    }
    fn game(&self, id: GameId, cancel: &Cancel) -> Result<Game> {
        cancel.check()?;
        let (r, i) = self.locate(id)?;
        r.game_at(i)
    }
    fn stream(&self, cancel: &Cancel, visitor: &mut dyn FnMut(Game) -> Result<()>) -> Result<()> {
        for r in &self.readers {
            if r.strategy == ReadStrategy::Buffered {
                r.visit(true, cancel, |h, start, moves, ann| {
                    visitor(Reader::decode_game(h, start, moves, ann, r.version)?)
                })?;
            } else {
                for i in 0..r.desc.count {
                    cancel.check()?;
                    visitor(r.game_at(i)?)?
                }
            }
        }
        Ok(())
    }
    fn query(&self, q: &Query, p: &PageRequest, cancel: &Cancel) -> Result<Page> {
        if q.position.is_some() {
            return Err(Error::Unsupported("position index"));
        }
        if p.limit == 0 {
            return Err(Error::Invalid("zero limit".into()));
        }
        let fingerprint = format!("{:x}", Sha256::digest(serde_json::to_vec(q).map_err(json)?));
        let after = if let Some(c) = &p.after {
            if c.snapshot != self.id() {
                return Err(Error::StaleCursor);
            }
            let (fp, id): (String, u64) =
                serde_json::from_slice(&c.opaque).map_err(|_| Error::StaleCursor)?;
            if fp != fingerprint {
                return Err(Error::StaleCursor);
            }
            let h = self.header(GameId(id)).map_err(|_| Error::StaleCursor)?;
            if !matches(&h, &q.filter) {
                return Err(Error::StaleCursor);
            }
            Some(sort_key(&h, q.sort))
        } else {
            None
        };
        // Bounded top-K: no materialization of all matches, even for broad filters.
        let limit = p.limit as usize;
        let mut selected = std::collections::BTreeMap::new();
        let mut count = 0u64;
        let mut consider = |h: Header| {
            if matches(&h, &q.filter) {
                count += 1;
                let key = sort_key(&h, q.sort);
                if after.is_none_or(|a| key > a) {
                    selected.insert(key, h);
                    if selected.len() > limit + 1 {
                        selected.pop_last();
                    }
                }
            }
        };
        for r in &self.readers {
            if r.strategy == ReadStrategy::Buffered {
                r.visit(false, cancel, |h, _, _, _| {
                    consider(h);
                    Ok(())
                })?;
            } else {
                for i in 0..r.desc.count {
                    cancel.check()?;
                    consider(r.header_start(i)?.0);
                }
            }
        }
        let more = selected.len() > limit;
        if more {
            selected.pop_last();
        }
        let next = if more {
            let h = selected.last_key_value().unwrap().1;
            Some(Cursor {
                snapshot: self.id(),
                opaque: serde_json::to_vec(&(fingerprint, h.id.0)).map_err(json)?,
            })
        } else {
            None
        };
        Ok(Page {
            rows: selected
                .into_values()
                .map(|header| Row {
                    header,
                    hits: vec![],
                })
                .collect(),
            next,
            exact_total: p.exact_total.then_some(count),
        })
    }
    fn aggregate(
        &self,
        _: &Query,
        _: &Cancel,
    ) -> Result<std::collections::BTreeMap<Option<MoveWord>, OpeningStats>> {
        Err(Error::Unsupported("opening aggregate"))
    }
    fn export(&self, format: ExchangeFormat, out: &mut dyn Write, cancel: &Cancel) -> Result<()> {
        match format {
            ExchangeFormat::Pgn => {
                self.stream(cancel, &mut |g| pgn::write_pgn(&g, &mut *out, cancel))
            }
            ExchangeFormat::CanonicalV1 => Err(Error::Unsupported("canonical exchange not frozen")),
        }
    }
    fn verify(&self, cancel: &Cancel) -> Result<VerifyReport> {
        let mut games = 0;
        let mut previous = 0;
        for r in &self.readers {
            for (i, name) in FILES.iter().enumerate() {
                cancel.check()?;
                if digest(&self.root.join(&r.desc.name).join(name))? != r.desc.hashes[i] {
                    return Err(bad("segment checksum"));
                }
            }
            for i in 0..r.desc.count {
                cancel.check()?;
                let g = r.game_at(i)?;
                projection::validate_game(&g, cancel)?;
                if g.header.id.0 <= previous {
                    return Err(bad("nonmonotonic id"));
                }
                previous = g.header.id.0;
                games += 1;
            }
        }
        Ok(VerifyReport {
            games,
            issues: vec![],
        })
    }
}

#[cfg(all(test, feature = "compressed-annotations"))]
mod annotation_codec_tests {
    use super::*;
    #[test]
    fn length_and_frame_checks() {
        let raw = b"hello".repeat(1000);
        let packed = encode_annotation(COMPRESSED_VERSION, &raw).unwrap();
        assert_eq!(packed[0], 1);
        assert_eq!(
            decode_annotation(COMPRESSED_VERSION, &packed)
                .unwrap()
                .as_ref(),
            raw
        );
        assert!(decode_annotation(COMPRESSED_VERSION, &packed[..4]).is_err());
        let mut wrong = packed.to_vec();
        wrong[1..5].copy_from_slice(&1u32.to_le_bytes());
        assert!(decode_annotation(COMPRESSED_VERSION, &wrong).is_err());
        assert!(decode_annotation(COMPRESSED_VERSION, &[9]).is_err());
        let raw = b"{}";
        let stored = encode_annotation(COMPRESSED_VERSION, raw).unwrap();
        assert_eq!(stored[0], 0);
        assert_eq!(
            decode_annotation(COMPRESSED_VERSION, &stored)
                .unwrap()
                .as_ref(),
            raw
        );
        assert_eq!(encode_annotation(LEASE_VERSION, raw).unwrap().as_ref(), raw);
    }
}
