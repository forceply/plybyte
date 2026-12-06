//! Qualification-only admission policy for one native environment.
//! This owns no transaction, pager or WAL. Native transactions are scoped by
//! the caller, which MUST drop the lease when dropping its native transaction.
use plybyte_core::{Cancel, SnapshotId};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionError {
    Busy,
    ReaderLimit,
    WriterQueueFull,
    GrowthPressure,
    Cancelled,
    InvalidLimits,
}
type Result<T> = std::result::Result<T, AdmissionError>;
#[derive(Clone, Copy)]
pub struct Limits {
    pub readers: usize,
    pub queued_writers: usize,
    pub max_read_age: Duration,
    pub max_retained_growth: u64,
}
#[derive(Clone)]
pub struct Gate(Arc<Inner>);
struct Inner {
    limits: Limits,
    state: Mutex<State>,
}
struct Reader {
    created: Instant,
    allocated: u64,
    cancel: Cancel,
}
#[derive(Default)]
struct State {
    next: u64,
    readers: BTreeMap<u64, Reader>,
    queue: VecDeque<u64>,
    writer: Option<(u64, u64)>,
    resizing: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pressure {
    pub active_readers: usize,
    pub expired_readers: usize,
    pub queued_writers: usize,
    pub retained_growth: u64,
}
pub struct ReadLease {
    gate: Gate,
    id: u64,
    pub snapshot: SnapshotId,
    cancel: Cancel,
}
pub struct WriteTicket {
    gate: Gate,
    id: u64,
}
pub struct ResizeLease(Gate);

impl Gate {
    pub fn new(limits: Limits) -> Result<Self> {
        if limits.readers == 0
            || limits.queued_writers == 0
            || limits.max_read_age.is_zero()
            || limits.max_retained_growth == 0
        {
            return Err(AdmissionError::InvalidLimits);
        }
        Ok(Self(Arc::new(Inner {
            limits,
            state: Mutex::new(State::default()),
        })))
    }
    pub fn read(&self, snapshot: SnapshotId, allocated: u64, now: Instant) -> Result<ReadLease> {
        let mut s = self.0.state.lock().unwrap();
        if s.resizing {
            return Err(AdmissionError::Busy);
        }
        if s.writer
            .is_some_and(|(_, reserve)| reserve > self.0.limits.max_retained_growth)
        {
            return Err(AdmissionError::GrowthPressure);
        }
        if s.readers.len() >= self.0.limits.readers {
            return Err(AdmissionError::ReaderLimit);
        }
        s.next = s.next.checked_add(1).expect("admission ID overflow");
        let id = s.next;
        let cancel = Cancel::with_deadline(
            now.checked_add(self.0.limits.max_read_age)
                .ok_or(AdmissionError::InvalidLimits)?,
        );
        s.readers.insert(
            id,
            Reader {
                created: now,
                allocated,
                cancel: cancel.clone(),
            },
        );
        Ok(ReadLease {
            gate: self.clone(),
            id,
            snapshot,
            cancel,
        })
    }
    pub fn enqueue(&self) -> Result<WriteTicket> {
        let mut s = self.0.state.lock().unwrap();
        if s.resizing {
            return Err(AdmissionError::Busy);
        }
        if s.queue.len() >= self.0.limits.queued_writers {
            return Err(AdmissionError::WriterQueueFull);
        }
        s.next = s.next.checked_add(1).expect("admission ID overflow");
        let id = s.next;
        s.queue.push_back(id);
        Ok(WriteTicket {
            gate: self.clone(),
            id,
        })
    }
    fn pressure_locked(&self, s: &State, allocated: u64, now: Instant) -> Pressure {
        let mut expired = 0;
        let mut growth = 0;
        for r in s.readers.values() {
            if now.saturating_duration_since(r.created) >= self.0.limits.max_read_age {
                expired += 1;
                r.cancel.cancel();
            }
            growth = growth.max(allocated.saturating_sub(r.allocated));
        }
        Pressure {
            active_readers: s.readers.len(),
            expired_readers: expired,
            queued_writers: s.queue.len(),
            retained_growth: growth,
        }
    }
    /// Configuration used by the shared native API in consolidation builds.
    #[cfg(all(feature = "lmdb", feature = "consolidation"))]
    pub(crate) fn limits(&self) -> Limits {
        self.0.limits
    }
    /// Poll while serving queries and before every write batch. Cancellation is
    /// cooperative; a native read transaction must actually be released.
    pub fn pressure(&self, allocated: u64, now: Instant) -> Pressure {
        self.pressure_locked(&self.0.state.lock().unwrap(), allocated, now)
    }
    /// Exclusive barrier: no native readers, writer, or pending write tickets
    /// can exist. Call the native map-resize operation while this lease lives.
    pub fn resize(&self) -> Result<ResizeLease> {
        let mut s = self.0.state.lock().unwrap();
        if s.resizing || s.writer.is_some() || !s.queue.is_empty() || !s.readers.is_empty() {
            return Err(AdmissionError::Busy);
        }
        s.resizing = true;
        Ok(ResizeLease(self.clone()))
    }
}
impl ReadLease {
    pub fn cancellation(&self) -> Cancel {
        self.cancel.clone()
    }
    pub fn check(&self, now: Instant) -> Result<()> {
        let s = self.gate.0.state.lock().unwrap();
        let r = s.readers.get(&self.id).expect("read lease missing");
        if now.saturating_duration_since(r.created) >= self.gate.0.limits.max_read_age {
            self.cancel.cancel();
        }
        self.cancel.check().map_err(|_| AdmissionError::Cancelled)
    }
}
impl Drop for ReadLease {
    fn drop(&mut self) {
        self.gate.0.state.lock().unwrap().readers.remove(&self.id);
    }
}
impl WriteTicket {
    /// FIFO nonblocking acquisition. The caller must bound the maximum
    /// incremental page allocation for this native batch. Exceeding the
    /// retained-growth budget refuses the write before opening a transaction.
    pub fn try_start(&self, allocated: u64, max_batch_growth: u64, now: Instant) -> Result<()> {
        let mut s = self.gate.0.state.lock().unwrap();
        if s.resizing || s.writer.is_some() || s.queue.front() != Some(&self.id) {
            return Err(AdmissionError::Busy);
        }
        let p = self.gate.pressure_locked(&s, allocated, now);
        if p.active_readers > 0
            && p.retained_growth.saturating_add(max_batch_growth)
                > self.gate.0.limits.max_retained_growth
        {
            // Even a fresh reader may pin excessive pages; never overrun a
            // known growth budget. Cancel expired reads, not unrelated ones.
            return Err(AdmissionError::GrowthPressure);
        }
        s.queue.pop_front();
        s.writer = Some((self.id, max_batch_growth));
        Ok(())
    }
}
impl Drop for WriteTicket {
    fn drop(&mut self) {
        let mut s = self.gate.0.state.lock().unwrap();
        if s.writer.is_some_and(|(id, _)| id == self.id) {
            s.writer = None;
        } else {
            s.queue.retain(|id| *id != self.id);
        }
    }
}
impl Drop for ResizeLease {
    fn drop(&mut self) {
        self.0 .0.state.lock().unwrap().resizing = false;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn gate() -> Gate {
        Gate::new(Limits {
            readers: 2,
            queued_writers: 2,
            max_read_age: Duration::from_millis(100),
            max_retained_growth: 1024,
        })
        .unwrap()
    }
    fn snapshot() -> SnapshotId {
        SnapshotId {
            source: [7; 16],
            generation: 1,
        }
    }
    #[test]
    fn large_writer_cannot_acquire_new_pin() {
        let g = gate();
        let now = Instant::now();
        let w = g.enqueue().unwrap();
        w.try_start(4096, 2048, now).unwrap();
        assert!(matches!(
            g.read(snapshot(), 4096, now),
            Err(AdmissionError::GrowthPressure)
        ));
        drop(w);
        assert!(g.read(snapshot(), 6144, now).is_ok());
    }
    #[test]
    fn admission_pressure_and_renewal() {
        let g = gate();
        let now = Instant::now();
        let r = g.read(snapshot(), 4096, now).unwrap();
        let r2 = g.read(snapshot(), 4200, now).unwrap();
        assert!(matches!(
            g.read(snapshot(), 4200, now),
            Err(AdmissionError::ReaderLimit)
        ));
        let a = g.enqueue().unwrap();
        let b = g.enqueue().unwrap();
        assert!(matches!(g.enqueue(), Err(AdmissionError::WriterQueueFull)));
        assert_eq!(b.try_start(4500, 1, now), Err(AdmissionError::Busy));
        assert_eq!(
            a.try_start(5000, 200, now),
            Err(AdmissionError::GrowthPressure)
        );
        let later = now + Duration::from_millis(101);
        assert_eq!(g.pressure(5000, later).expired_readers, 2);
        assert!(r.cancellation().check().is_err());
        assert_eq!(r2.check(later), Err(AdmissionError::Cancelled));
        assert!(matches!(g.resize(), Err(AdmissionError::Busy)));
        drop(r);
        drop(r2);
        a.try_start(5000, 200, later).unwrap();
        assert_eq!(b.try_start(5000, 200, later), Err(AdmissionError::Busy));
        drop(a);
        b.try_start(5000, 200, later).unwrap();
        drop(b);
        let resize = g.resize().unwrap();
        assert!(matches!(
            g.read(snapshot(), 5000, later),
            Err(AdmissionError::Busy)
        ));
        assert!(matches!(g.enqueue(), Err(AdmissionError::Busy)));
        drop(resize);
        let fresh = g
            .read(
                SnapshotId {
                    source: [7; 16],
                    generation: 2,
                },
                5000,
                later,
            )
            .unwrap();
        assert_eq!(fresh.snapshot.generation, 2);
        assert_eq!(fresh.check(later), Ok(()));
    }
    #[test]
    fn dropping_pending_writer_does_not_block_queue() {
        let g = gate();
        let a = g.enqueue().unwrap();
        let b = g.enqueue().unwrap();
        drop(a);
        b.try_start(0, 0, Instant::now()).unwrap();
    }
}
