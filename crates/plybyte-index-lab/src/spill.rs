//! Bounded block-compressed scratch, configurable fanout and bounded open descriptors.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
const DEFAULT_BUCKETS: usize = 64;
const BUFFER_BUDGET: usize = 8 * 1024 * 1024;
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
    pub configured_partitions: usize,
    pub buffer_block_bytes: usize,
    pub merge_partitions: u64,
    pub merge_runs: u64,
    pub merge_passes: u64,
    pub peak_scratch_bytes: u64,
    pub peak_sort_records: usize,
}
fn io(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}
/// Create a uniquely owned scratch directory, even when clocks have coarse resolution.
pub fn create_scratch_dir(root: &Path, label: &str) -> std::io::Result<PathBuf> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    if label.is_empty()
        || !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid scratch label",
        ));
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_nanos();
    for _ in 0..64 {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let p = root.join(format!("{label}-{}-{now}-{sequence}", std::process::id()));
        match fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "scratch name retries exhausted",
    ))
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Default)]
struct Partition {
    created: bool,
    buffer: Vec<u8>,
    count: usize,
}
pub(super) struct Spill {
    parts: Vec<Partition>,
    limits: BuildLimits,
    stats: SpillStats,
    bits: u8,
    block_bytes: usize,
    partition_bits: u32,
    root: Scratch,
    allow_overflow: bool,
}
fn flush(
    part: &mut Partition,
    path: &Path,
    stats: &mut SpillStats,
    limits: BuildLimits,
) -> Result<()> {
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
    // One open descriptor at a time, even with high partition fanout.
    let mut opts = OpenOptions::new();
    opts.append(true);
    if !part.created {
        opts.create_new(true);
    }
    let mut f = opts.open(path).map_err(io)?;
    if !part.created {
        part.created = true;
        stats.partitions += 1;
    }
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
        Self::with_config(root, limits, 64, DEFAULT_BUCKETS)
    }
    pub fn with_config(
        root: &Path,
        limits: BuildLimits,
        bits: u8,
        partitions: usize,
    ) -> Result<Self> {
        if limits.max_scratch_bytes == 0
            || limits.max_partition_records == 0
            || (bits > 64 && !(cfg!(feature = "persistent") && bits == 128))
            || !(1..=1024).contains(&partitions)
            || !partitions.is_power_of_two()
        {
            return Err(Error::Invalid(
                "invalid spill limits or partition fanout".into(),
            ));
        }
        let block_bytes = BLOCK.min(BUFFER_BUDGET / partitions);
        let path = create_scratch_dir(root, "plybyte-p3").map_err(io)?;
        Ok(Self {
            parts: (0..partitions).map(|_| Partition::default()).collect(),
            limits,
            stats: SpillStats {
                configured_partitions: partitions,
                buffer_block_bytes: block_bytes,
                ..Default::default()
            },
            bits,
            block_bytes,
            partition_bits: partitions.trailing_zeros(),
            root: Scratch(path),
            allow_overflow: false,
        })
    }
    #[cfg(feature = "persistent")]
    pub fn enable_merge(&mut self) {
        self.allow_overflow = true;
    }
    #[cfg(feature = "persistent")]
    pub fn oversized(&self, i: usize) -> bool {
        self.parts[i].count > self.limits.max_partition_records
    }
    pub fn partitions(&self) -> usize {
        self.parts.len()
    }
    fn path(&self, i: usize) -> PathBuf {
        self.root.0.join(format!("part-{i:02}"))
    }
    pub fn push(&mut self, key: Key, hit: Hit) -> Result<()> {
        // Identical routing fingerprints must enter the same partition, even in collision tests.
        let fp = key.fingerprint(self.bits);
        // Reduced fingerprints are aligned to the high end before routing.
        // A partition owns a contiguous fingerprint range, so pages never overlap.
        let aligned = if self.bits == 0 {
            0
        } else {
            fp << (64 - self.bits.min(64))
        };
        let i = if self.partition_bits == 0 {
            0
        } else {
            (aligned >> (64 - self.partition_bits)) as usize
        };
        if !self.allow_overflow && self.parts[i].count >= self.limits.max_partition_records {
            return Err(Error::Invalid(
                "partition observation limit exceeded".into(),
            ));
        }
        if hit.variation.len() > 256 || !hit.variation.len().is_multiple_of(2) {
            return Err(Error::Invalid("scratch variation length".into()));
        }
        let path = self.path(i);
        if self.parts[i].buffer.capacity() == 0 {
            self.parts[i].buffer = Vec::with_capacity(self.block_bytes + MAX_RECORD);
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
        if part.buffer.len() >= self.block_bytes {
            flush(part, &path, &mut self.stats, self.limits)?;
        }
        Ok(())
    }
    pub fn finish(&mut self) -> Result<()> {
        for i in 0..self.parts.len() {
            let path = self.path(i);
            let part = &mut self.parts[i];
            flush(part, &path, &mut self.stats, self.limits)?;
            part.buffer = Vec::new();
        }
        Ok(())
    }
    pub fn stats(&self) -> SpillStats {
        let mut stats = self.stats;
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(stats.scratch_bytes);
        stats
    }
    pub fn read(&self, i: usize, cancel: &Cancel) -> Result<BTreeMap<Key, Vec<Hit>>> {
        let mut groups = BTreeMap::<Key, Vec<Hit>>::new();
        self.visit(i, cancel, |key, hit| {
            groups.entry(key).or_default().push(hit);
            Ok(())
        })?;
        if self.parts[i].count != 0 {
            fs::remove_file(self.path(i)).map_err(io)?;
        }
        Ok(groups)
    }
    fn visit(
        &self,
        i: usize,
        cancel: &Cancel,
        mut visit: impl FnMut(Key, Hit) -> Result<()>,
    ) -> Result<()> {
        let count = self.parts[i].count;
        if count == 0 {
            return Ok(());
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
                || raw_len > self.block_bytes + MAX_RECORD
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
                visit(
                    key,
                    Hit {
                        game,
                        ply,
                        variation,
                        next,
                    },
                )?;
                seen += 1;
            }
        }
        let mut extra = [0; 1];
        if f.read(&mut extra).map_err(io)? != 0 {
            return Err(Error::Corrupt("trailing scratch bytes".into()));
        }
        Ok(())
    }
}

#[cfg(feature = "persistent")]
mod external;
