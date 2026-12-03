//! Bounded block-compressed scratch. At most 64 raw buffers plus one decoded block.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const BUCKETS: usize = 64;
const BLOCK: usize = 64 * 1024;
const MAX_RECORD: usize = 40 + 10 + 5 + 5 + 3 + 256 * 5;
#[derive(Clone, Copy, Debug)]
pub struct BuildLimits {
    pub max_scratch_bytes: u64,
    pub max_partition_records: usize,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct SpillStats {
    /// Actual encoded scratch bytes, including block headers; excludes filesystem overhead.
    pub scratch_bytes: u64,
    pub max_partition_records: usize,
    pub partitions: usize,
    pub raw_bytes: u64,
    pub compressed_blocks: u64,
}
fn io(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Default)]
struct Partition {
    file: Option<File>,
    buffer: Vec<u8>,
    count: usize,
}
pub(super) struct Spill {
    parts: Vec<Partition>,
    limits: BuildLimits,
    stats: SpillStats,
    bits: u8,
    root: Scratch,
}
fn flush(part: &mut Partition, stats: &mut SpillStats, limits: BuildLimits) -> Result<()> {
    if part.buffer.is_empty() {
        return Ok(());
    }
    let raw_len = part.buffer.len();
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&part.buffer, 1);
    let (kind, data) = if compressed.len() < raw_len {
        (1, compressed.as_slice())
    } else {
        (0, part.buffer.as_slice())
    };
    let total = stats
        .scratch_bytes
        .checked_add((9 + data.len()) as u64)
        .ok_or_else(|| Error::Invalid("scratch size overflow".into()))?;
    if total > limits.max_scratch_bytes {
        return Err(Error::Invalid("compressed scratch limit exceeded".into()));
    }
    let f = part
        .file
        .as_mut()
        .ok_or_else(|| Error::Corrupt("scratch file missing".into()))?;
    f.write_all(&[kind]).map_err(io)?;
    f.write_all(&(raw_len as u32).to_le_bytes()).map_err(io)?;
    f.write_all(&(data.len() as u32).to_le_bytes())
        .map_err(io)?;
    f.write_all(data).map_err(io)?;
    stats.scratch_bytes = total;
    if kind == 1 {
        stats.compressed_blocks += 1;
    }
    part.buffer.clear();
    Ok(())
}
impl Spill {
    pub fn new(root: &Path, limits: BuildLimits) -> Result<Self> {
        Self::with_bits(root, limits, 64)
    }
    pub fn with_bits(root: &Path, limits: BuildLimits, bits: u8) -> Result<Self> {
        if limits.max_scratch_bytes == 0 || limits.max_partition_records == 0 || bits > 64 {
            return Err(Error::Invalid("invalid spill limits".into()));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| Error::Io(e.to_string()))?
            .as_nanos();
        let path = root.join(format!("plybyte-p3-{}-{now}", std::process::id()));
        fs::create_dir(&path).map_err(io)?;
        Ok(Self {
            parts: (0..BUCKETS).map(|_| Partition::default()).collect(),
            limits,
            stats: SpillStats::default(),
            bits,
            root: Scratch(path),
        })
    }
    fn path(&self, i: usize) -> PathBuf {
        self.root.0.join(format!("part-{i:02}"))
    }
    pub fn push(&mut self, key: Key, hit: Hit) -> Result<()> {
        // Identical routing fingerprints must enter the same partition, even in collision tests.
        let i = (key.fingerprint(self.bits) >> 58) as usize;
        if self.parts[i].count >= self.limits.max_partition_records {
            return Err(Error::Invalid(
                "partition observation limit exceeded".into(),
            ));
        }
        if hit.variation.len() > 256 || !hit.variation.len().is_multiple_of(2) {
            return Err(Error::Invalid("scratch variation length".into()));
        }
        if self.parts[i].file.is_none() {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(self.path(i))
                .map_err(io)?;
            self.parts[i].file = Some(file);
            self.parts[i].buffer = Vec::with_capacity(BLOCK + MAX_RECORD);
            self.stats.partitions += 1;
        }
        let part = &mut self.parts[i];
        let before = part.buffer.len();
        part.buffer.extend(key.0);
        put(hit.game.0, &mut part.buffer);
        put(hit.ply.into(), &mut part.buffer);
        put(hit.variation.len() as u64, &mut part.buffer);
        for p in hit.variation {
            put(p.into(), &mut part.buffer);
        }
        put(hit.next.map_or(0, |m| u64::from(m) + 1), &mut part.buffer);
        self.stats.raw_bytes = self
            .stats
            .raw_bytes
            .checked_add((part.buffer.len() - before) as u64)
            .ok_or_else(|| Error::Invalid("raw scratch size overflow".into()))?;
        part.count += 1;
        self.stats.max_partition_records = self.stats.max_partition_records.max(part.count);
        if part.buffer.len() >= BLOCK {
            flush(part, &mut self.stats, self.limits)?;
        }
        Ok(())
    }
    pub fn finish(&mut self) -> Result<()> {
        for part in &mut self.parts {
            flush(part, &mut self.stats, self.limits)?;
            part.file.take();
            part.buffer = Vec::new();
        }
        Ok(())
    }
    pub fn stats(&self) -> SpillStats {
        self.stats
    }
    pub fn read(&self, i: usize, cancel: &Cancel) -> Result<BTreeMap<Key, Vec<Hit>>> {
        let mut groups = BTreeMap::<Key, Vec<Hit>>::new();
        let count = self.parts[i].count;
        if count == 0 {
            return Ok(groups);
        }
        let path = self.path(i);
        let mut f = BufReader::with_capacity(BLOCK, File::open(&path).map_err(io)?);
        let mut seen = 0;
        while seen < count {
            cancel.check()?;
            let mut header = [0; 9];
            f.read_exact(&mut header).map_err(io)?;
            let raw_len = u32::from_le_bytes(header[1..5].try_into().unwrap()) as usize;
            let len = u32::from_le_bytes(header[5..9].try_into().unwrap()) as usize;
            if raw_len == 0
                || raw_len > BLOCK + MAX_RECORD
                || len == 0
                || len > raw_len
                || header[0] > 1
            {
                return Err(Error::Corrupt("scratch block size".into()));
            }
            let mut data = vec![0; len];
            f.read_exact(&mut data).map_err(io)?;
            let data = if header[0] == 1 {
                miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, raw_len)
                    .map_err(|_| Error::Corrupt("scratch compression".into()))?
            } else {
                data
            };
            if data.len() != raw_len {
                return Err(Error::Corrupt("scratch decompressed length".into()));
            }
            let mut at = 0;
            while at < data.len() {
                cancel.check()?;
                if seen >= count {
                    return Err(Error::Corrupt("extra scratch observation".into()));
                }
                let key = Key(data
                    .get(at..at + 40)
                    .ok_or_else(|| Error::Corrupt("short scratch key".into()))?
                    .try_into()
                    .unwrap());
                at += 40;
                let game = GameId(get(&data, &mut at)?);
                let ply = u32::try_from(get(&data, &mut at)?)
                    .map_err(|_| Error::Corrupt("scratch ply".into()))?;
                let n = get(&data, &mut at)?;
                if n > 256 || !n.is_multiple_of(2) {
                    return Err(Error::Corrupt("scratch variation length".into()));
                }
                let mut variation = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    variation.push(
                        u32::try_from(get(&data, &mut at)?)
                            .map_err(|_| Error::Corrupt("scratch variation".into()))?,
                    );
                }
                let m = get(&data, &mut at)?;
                let next = if m == 0 {
                    None
                } else {
                    Some(u16::try_from(m - 1).map_err(|_| Error::Corrupt("scratch move".into()))?)
                };
                groups.entry(key).or_default().push(Hit {
                    game,
                    ply,
                    variation,
                    next,
                });
                seen += 1;
            }
        }
        let mut extra = [0; 1];
        if f.read(&mut extra).map_err(io)? != 0 {
            return Err(Error::Corrupt("trailing scratch bytes".into()));
        }
        drop(f);
        fs::remove_file(path).map_err(io)?;
        Ok(groups)
    }
}
pub(super) const PARTITIONS: usize = BUCKETS;
