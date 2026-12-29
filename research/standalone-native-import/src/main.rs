// SPDX-License-Identifier: MIT
//! Same binary, published old graph. External converter uses the same typed source and sink.
use core::alloc::{GlobalAlloc, Layout};
use plybyte::*;
use sha2::{Digest, Sha256};
use std::{
    alloc::System,
    io,
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Instant,
};

struct Meter;
static ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static ALLOCATED: AtomicU64 = AtomicU64::new(0);
static REALLOCATIONS: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() && ACTIVE.load(Relaxed) {
            ALLOCATIONS.fetch_add(1, Relaxed);
            ALLOCATED.fetch_add(l.size() as u64, Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() && ACTIVE.load(Relaxed) {
            ALLOCATIONS.fetch_add(1, Relaxed);
            ALLOCATED.fetch_add(l.size() as u64, Relaxed);
        }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, n) };
        if !q.is_null() && ACTIVE.load(Relaxed) {
            REALLOCATIONS.fetch_add(1, Relaxed);
            ALLOCATED.fetch_add(n as u64, Relaxed);
        }
        q
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Meter = Meter;
struct HashWrite(Sha256);
impl io::Write for HashWrite {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        self.0.update(input);
        Ok(input.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(
        a.len(),
        6,
        "old|external source.cbh dest.pbyte count timing|alloc"
    );
    let scope = records::Eligibility::GamesAndAnalysis;
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::create(
        Path::new(&a[3]),
        ProfileOptions::BALANCED,
        NativeOptions::default(),
    )
    .unwrap();
    let create_ns = t.elapsed().as_nanos();
    let count = a[4].parse::<u64>().unwrap();
    let source = Path::new(&a[2]);
    let t = Instant::now();
    ACTIVE.store(a[5] == "alloc", Relaxed);
    let (committed, generation, coverage, catalogue) = match a[1].as_str() {
        "old" => {
            let r = plybyte::native_import::import_chessbase(&db, source, scope, 256, &c).unwrap();
            (r.committed, r.snapshot.generation, r.coverage, r.catalogue)
        }
        "external" => {
            let r =
                standalone_native_import_evaluation::import_chessbase(&db, source, scope, 256, &c)
                    .unwrap();
            (r.committed, r.snapshot.generation, r.coverage, r.catalogue)
        }
        _ => panic!("invalid arm"),
    };
    ACTIVE.store(false, Relaxed);
    let import_ns = t.elapsed().as_nanos();
    assert_eq!(committed, count);
    let t = Instant::now();
    let digest = db
        .read(&c, |s| {
            assert_eq!(s.verify()? as u64, count);
            let mut w = HashWrite(Sha256::new());
            s.export_records(&mut w)?;
            Ok(format!("{:x}", w.0.finalize()))
        })
        .unwrap();
    let verify_export_ns = t.elapsed().as_nanos();
    let size = db.allocated_bytes();
    db.close();
    let reopened =
        NativeDatabase::open_read_only(Path::new(&a[3]), NativeOptions::default()).unwrap();
    let reopened_digest = reopened
        .read(&c, |s| {
            assert_eq!(s.verify()? as u64, count);
            let mut w = HashWrite(Sha256::new());
            s.export_records(&mut w)?;
            Ok(format!("{:x}", w.0.finalize()))
        })
        .unwrap();
    assert_eq!(digest, reopened_digest);
    reopened.close();
    println!(
        "{}",
        serde_json::json!({"arm":a[1],"mode":a[5],"committed":committed,"generation":generation,"coverage":coverage,"catalogue":catalogue,"ordered_full_record_sha256":digest,"allocated_storage_bytes":size,"create_ns":create_ns,"import_ns":import_ns,"verify_export_ns":verify_export_ns,"allocations":ALLOCATIONS.load(Relaxed),"reallocations":REALLOCATIONS.load(Relaxed),"allocated_request_bytes":ALLOCATED.load(Relaxed)})
    );
}
