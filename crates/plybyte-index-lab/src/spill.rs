//! Scratch partition builder. Fixed limits on scratch payload and per-partition observations.
//! Final index remains resident; a heavily skewed partition can fail with a typed resource error.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const BUCKETS: usize = 64;
const HEADER: usize = 40 + 8 + 4 + 4 + 2;
#[derive(Clone, Copy, Debug)]
pub struct BuildLimits {
    pub max_scratch_bytes: u64,
    pub max_partition_records: usize,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct SpillStats {
    pub scratch_bytes: u64,
    pub max_partition_records: usize,
    pub partitions: usize,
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
pub(super) struct Spill {
    files: Vec<Option<BufWriter<File>>>,
    counts: [usize; BUCKETS],
    limits: BuildLimits,
    stats: SpillStats,
    root: Scratch,
}
impl Spill {
    pub fn new(root: &Path, limits: BuildLimits) -> Result<Self> {
        if limits.max_scratch_bytes == 0 || limits.max_partition_records == 0 {
            return Err(Error::Invalid("zero spill limit".into()));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| Error::Io(e.to_string()))?
            .as_nanos();
        let path = root.join(format!("plybyte-p3-{}-{now}", std::process::id()));
        fs::create_dir(&path).map_err(io)?;
        Ok(Self {
            root: Scratch(path),
            files: (0..BUCKETS).map(|_| None).collect(),
            counts: [0; BUCKETS],
            limits,
            stats: SpillStats::default(),
        })
    }
    fn path(&self, i: usize) -> PathBuf {
        self.root.0.join(format!("part-{i:02}"))
    }
    pub fn push(&mut self, key: Key, hit: Hit) -> Result<()> {
        let i = (key.fingerprint(64) >> 58) as usize;
        let len = HEADER + hit.variation.len() * 4;
        let total = self
            .stats
            .scratch_bytes
            .checked_add(len as u64)
            .ok_or_else(|| Error::Invalid("scratch size overflow".into()))?;
        if total > self.limits.max_scratch_bytes
            || self.counts[i] >= self.limits.max_partition_records
        {
            return Err(Error::Invalid(
                "partition build resource limit exceeded".into(),
            ));
        }
        if self.files[i].is_none() {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(self.path(i))
                .map_err(io)?;
            self.files[i] = Some(BufWriter::with_capacity(64 * 1024, file));
            self.stats.partitions += 1;
        }
        let f = self.files[i].as_mut().unwrap();
        f.write_all(&key.0).map_err(io)?;
        f.write_all(&hit.game.0.to_le_bytes()).map_err(io)?;
        f.write_all(&hit.ply.to_le_bytes()).map_err(io)?;
        f.write_all(&hit.next.map_or(0, |m| u32::from(m) + 1).to_le_bytes())
            .map_err(io)?;
        f.write_all(&(hit.variation.len() as u16).to_le_bytes())
            .map_err(io)?;
        for v in hit.variation {
            f.write_all(&v.to_le_bytes()).map_err(io)?;
        }
        self.counts[i] += 1;
        self.stats.scratch_bytes = total;
        self.stats.max_partition_records = self.stats.max_partition_records.max(self.counts[i]);
        Ok(())
    }
    pub fn finish(&mut self) -> Result<()> {
        for f in &mut self.files {
            if let Some(mut f) = f.take() {
                f.flush().map_err(io)?;
            }
        }
        Ok(())
    }
    pub fn stats(&self) -> SpillStats {
        self.stats
    }
    pub fn read(&self, i: usize, cancel: &Cancel) -> Result<BTreeMap<Key, Vec<Hit>>> {
        let mut groups = BTreeMap::<Key, Vec<Hit>>::new();
        if self.counts[i] == 0 {
            return Ok(groups);
        }
        let path = self.path(i);
        let mut f = BufReader::with_capacity(64 * 1024, File::open(&path).map_err(io)?);
        for _ in 0..self.counts[i] {
            cancel.check()?;
            let mut buf = [0; HEADER];
            f.read_exact(&mut buf).map_err(io)?;
            let key = Key(buf[..40].try_into().unwrap());
            let game = GameId(u64::from_le_bytes(buf[40..48].try_into().unwrap()));
            let ply = u32::from_le_bytes(buf[48..52].try_into().unwrap());
            let next = u32::from_le_bytes(buf[52..56].try_into().unwrap());
            let next = if next == 0 {
                None
            } else {
                Some(u16::try_from(next - 1).map_err(|_| Error::Corrupt("spill move".into()))?)
            };
            let n = u16::from_le_bytes(buf[56..58].try_into().unwrap()) as usize;
            if n > 256 || !n.is_multiple_of(2) {
                return Err(Error::Corrupt("spill path length".into()));
            }
            let mut variation = Vec::with_capacity(n);
            for _ in 0..n {
                let mut v = [0; 4];
                f.read_exact(&mut v).map_err(io)?;
                variation.push(u32::from_le_bytes(v));
            }
            groups.entry(key).or_default().push(Hit {
                game,
                ply,
                variation,
                next,
            });
        }
        let mut extra = [0; 1];
        if f.read(&mut extra).map_err(io)? != 0 {
            return Err(Error::Corrupt("trailing spill records".into()));
        }
        drop(f);
        fs::remove_file(path).map_err(io)?;
        Ok(groups)
    }
}
pub(super) const PARTITIONS: usize = BUCKETS;
