//! Bounded external sort of an oversized compressed partition.
//! Sorted runs use length-delimited records; merging opens at most 16 readers and one writer.
use super::*;
use std::{cmp::Ordering, collections::BinaryHeap};
const FANIN: usize = 16;
const MAX_RUNS: usize = 4096;
struct Record {
    fp: u64,
    key: Key,
    hit: Hit,
}
impl Record {
    fn new(key: Key, hit: Hit, bits: u8) -> Self {
        Self {
            fp: key.fingerprint(bits),
            key,
            hit,
        }
    }
    fn cmp_key(&self, b: &Self) -> Ordering {
        self.fp
            .cmp(&b.fp)
            .then(self.key.cmp(&b.key))
            .then(self.hit.game.cmp(&b.hit.game))
            .then(self.hit.variation.cmp(&b.hit.variation))
            .then(self.hit.ply.cmp(&b.hit.ply))
    }
    fn encode(&self) -> Vec<u8> {
        let mut b = self.key.0.to_vec();
        b.extend(pack(std::slice::from_ref(&self.hit)));
        b
    }
}
struct Run {
    path: PathBuf,
    bytes: u64,
    count: usize,
}
struct RunReader {
    file: BufReader<File>,
    left: usize,
    bits: u8,
}
impl RunReader {
    fn open(run: &Run, bits: u8) -> Result<Self> {
        Ok(Self {
            file: BufReader::with_capacity(16 * 1024, File::open(&run.path).map_err(io)?),
            left: run.count,
            bits,
        })
    }
    fn next(&mut self, c: &Cancel) -> Result<Option<Record>> {
        c.check()?;
        if self.left == 0 {
            let mut b = [0];
            if self.file.read(&mut b).map_err(io)? != 0 {
                return Err(Error::Corrupt("trailing run bytes".into()));
            }
            return Ok(None);
        }
        let mut n = [0; 2];
        self.file.read_exact(&mut n).map_err(io)?;
        let n = u16::from_le_bytes(n) as usize;
        if !(44..=MAX_RECORD).contains(&n) {
            return Err(Error::Corrupt("external record length".into()));
        }
        let mut b = vec![0; n];
        self.file.read_exact(&mut b).map_err(io)?;
        let key = Key(b[..40].try_into().unwrap());
        let mut hits = unpack(&b[40..], c)?;
        if hits.len() != 1 {
            return Err(Error::Corrupt("external record hit count".into()));
        }
        self.left -= 1;
        Ok(Some(Record::new(key, hits.pop().unwrap(), self.bits)))
    }
}
struct Head {
    record: Record,
    run: usize,
}
impl PartialEq for Head {
    fn eq(&self, b: &Self) -> bool {
        self.cmp(b) == Ordering::Equal
    }
}
impl Eq for Head {}
impl PartialOrd for Head {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl Ord for Head {
    fn cmp(&self, b: &Self) -> Ordering {
        b.record.cmp_key(&self.record).then(b.run.cmp(&self.run))
    }
}
fn merge_runs(
    runs: &[Run],
    bits: u8,
    c: &Cancel,
    mut emit: impl FnMut(Record) -> Result<()>,
) -> Result<()> {
    let mut readers = runs
        .iter()
        .map(|r| RunReader::open(r, bits))
        .collect::<Result<Vec<_>>>()?;
    let mut heap = BinaryHeap::new();
    for (run, r) in readers.iter_mut().enumerate() {
        if let Some(record) = r.next(c)? {
            heap.push(Head { record, run });
        }
    }
    while let Some(Head { record, run }) = heap.pop() {
        c.check()?;
        emit(record)?;
        if let Some(record) = readers[run].next(c)? {
            heap.push(Head { record, run });
        }
    }
    Ok(())
}
struct Budget {
    live: u64,
    peak: u64,
    cap: u64,
    runs: u64,
    passes: u64,
}
impl Budget {
    fn write_run(
        &mut self,
        root: &Path,
        c: &Cancel,
        mut produce: impl FnMut(&mut dyn FnMut(Record) -> Result<()>) -> Result<()>,
    ) -> Result<Run> {
        let path = root.join(format!("merge-{}", self.runs));
        self.runs += 1;
        let mut file = std::io::BufWriter::with_capacity(
            64 * 1024,
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(io)?,
        );
        let mut bytes = 0u64;
        let mut count = 0usize;
        produce(&mut |r| {
            c.check()?;
            let data = r.encode();
            let len =
                u16::try_from(data.len()).map_err(|_| Error::Invalid("run record size".into()))?;
            let n = 2 + u64::from(len);
            let next = self
                .live
                .checked_add(n)
                .ok_or_else(|| Error::Invalid("merge scratch overflow".into()))?;
            if next > self.cap {
                return Err(Error::Invalid(
                    "external merge scratch limit exceeded".into(),
                ));
            }
            file.write_all(&len.to_le_bytes()).map_err(io)?;
            file.write_all(&data).map_err(io)?;
            self.live = next;
            self.peak = self.peak.max(next);
            bytes += n;
            count += 1;
            Ok(())
        })?;
        file.flush().map_err(io)?;
        Ok(Run { path, bytes, count })
    }
    fn remove(&mut self, r: &Run) -> Result<()> {
        fs::remove_file(&r.path).map_err(io)?;
        self.live -= r.bytes;
        Ok(())
    }
}
impl Spill {
    pub fn merge(
        &mut self,
        i: usize,
        c: &Cancel,
        mut emit: impl FnMut(Key, Hit) -> Result<()>,
    ) -> Result<()> {
        let original = self.path(i);
        // Sum currently resident partition files, including untouched later partitions.
        let live = (i..self.partitions()).try_fold(0u64, |n, j| {
            if self.parts[j].count == 0 {
                Ok(n)
            } else {
                Ok::<_, Error>(n + fs::metadata(self.path(j)).map_err(io)?.len())
            }
        })?;
        let mut budget = Budget {
            live,
            peak: self.stats.peak_scratch_bytes.max(self.stats.scratch_bytes),
            cap: self.limits.max_scratch_bytes,
            runs: self.stats.merge_runs,
            passes: 0,
        };
        let mut records = Vec::new();
        let mut runs = Vec::new();
        let mut peak = 0usize;
        let cap = self.limits.max_partition_records;
        let bits = self.bits;
        let root = &self.root.0;
        let flush =
            |records: &mut Vec<Record>, runs: &mut Vec<Run>, budget: &mut Budget| -> Result<()> {
                if records.is_empty() {
                    return Ok(());
                }
                if runs.len() >= MAX_RUNS {
                    return Err(Error::Invalid("external run count cap exceeded".into()));
                }
                c.check()?;
                records.sort_unstable_by(Record::cmp_key);
                c.check()?;
                let run = budget.write_run(root, c, |emit| {
                    for r in records.drain(..) {
                        emit(r)?;
                    }
                    Ok(())
                })?;
                runs.push(run);
                Ok(())
            };
        self.visit(i, c, |key, hit| {
            records.push(Record::new(key, hit, bits));
            peak = peak.max(records.len());
            if records.len() == cap {
                flush(&mut records, &mut runs, &mut budget)?;
            }
            Ok(())
        })?;
        flush(&mut records, &mut runs, &mut budget)?;
        drop(records);
        let old = fs::metadata(&original).map_err(io)?.len();
        fs::remove_file(original).map_err(io)?;
        budget.live -= old;
        while runs.len() > FANIN {
            c.check()?;
            let mut next = Vec::new();
            for batch in runs.chunks(FANIN) {
                let run = budget.write_run(root, c, |emit| merge_runs(batch, bits, c, emit))?;
                for r in batch {
                    budget.remove(r)?;
                }
                next.push(run);
            }
            runs = next;
            budget.passes += 1;
        }
        merge_runs(&runs, bits, c, |r| emit(r.key, r.hit))?;
        for r in &runs {
            budget.remove(r)?;
        }
        self.stats.merge_partitions += 1;
        self.stats.merge_runs = budget.runs;
        self.stats.merge_passes += budget.passes + 1;
        self.stats.peak_sort_records = self.stats.peak_sort_records.max(peak);
        self.stats.peak_scratch_bytes = budget.peak;
        Ok(())
    }
}
