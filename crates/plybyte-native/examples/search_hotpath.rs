//! Matched P6 workload and practical fragment hotpath; same physical file.
use plybyte_core::{
    records::{Ending, RecordScope},
    *,
};
use plybyte_index_lab::advanced::{records::CompiledMetadata, CompiledFragment};
use plybyte_native::{advanced::*, NativeDatabase, NativeOptions};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::{Duration, Instant},
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Meter;
static ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
fn note(n: usize) {
    if ACTIVE.load(Relaxed) {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(n as u64, Relaxed);
    }
}
// SAFETY: all allocation/deallocation operations forward the unchanged
// pointer and layout to System. Instrumentation only counts requested sizes.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        note(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note(n);
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static ALLOCATOR: Meter = Meter;
fn opts() -> NativeOptions {
    NativeOptions {
        map_bytes: 32usize * 1024 * 1024 * 1024,
        max_read_age: Duration::from_secs(1800),
    }
}
fn meter<T>(f: impl FnOnce() -> T) -> (T, Value) {
    ALLOCS.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    ACTIVE.store(true, Relaxed);
    let result = f();
    ACTIVE.store(false, Relaxed);
    (
        result,
        json!({"allocation_calls_including_realloc":ALLOCS.load(Relaxed),"requested_bytes":BYTES.load(Relaxed)}),
    )
}
fn samples<T: PartialEq>(n: usize, mut f: impl FnMut() -> Result<T>) -> Result<(T, Vec<u64>)> {
    let expected = f()?;
    let mut ns = vec![];
    for _ in 0..n {
        let t = Instant::now();
        let v = f()?;
        ns.push(t.elapsed().as_nanos() as u64);
        assert!(v == expected);
    }
    Ok((expected, ns))
}
fn run(path: &Path, tier: &str, registry: &Path, variation_only: bool) -> Any<()> {
    let c = Cancel::default();
    let db = NativeDatabase::open_read_only(path, opts())?;
    let games = db.read(&c, |s| s.count())?;
    let selected = [
        "initial",
        "strict-last-1",
        "strict-last-2",
        "bounded-fen",
        "rare",
        "mirror-horizontal",
        "mirror-both-or-exclude-length",
        "joker-exclude",
        "variation",
        "metadata-selective",
        "ending-plus-position",
    ];
    let mut cases = vec![
        json!({"id":"p6-bb5","look":"Bb5","first":1,"last":40}),
        json!({"id":"initial-unrestricted","look":"Pe2"}),
    ];
    let all: Vec<Value> = serde_json::from_reader(std::fs::File::open(registry)?)?;
    cases.extend(
        all.into_iter()
            .filter(|q| selected.contains(&q["id"].as_str().unwrap_or(""))),
    );
    if variation_only {
        let all: Vec<Value> = serde_json::from_reader(std::fs::File::open(registry)?)?;
        cases = all
            .into_iter()
            .filter(|q| q["variations"] == true || q["id"] == "initial")
            .collect();
        cases.extend([
            json!({"id":"variation-mirrors","look":"Bc4","last":15,"variations":true,"mirror":"hv","length":3}),
            json!({"id":"variation-joker","look":"Xe4","exclude":"pd5","last":20,"variations":true}),
            json!({"id":"variation-root","look":"Pe2","last":40,"variations":true}),
        ]);
    }
    let n = if tier == "smoke" { 5 } else { 3 };
    let mut rows = vec![];
    for q in &cases {
        let (f, filter, m) = parse(q)?;
        for occ in [Occurrences::FirstPerGame, Occurrences::All] {
            let (total, full_ns) = samples(n, || {
                db.read(&c, |s| {
                    s.fragment(&f, &filter, &m, occ, |id, h| {
                        black_box((id, h));
                        Ok(())
                    })
                })
            })?;
            let identity=db.read(&c,|s|{
                let mut ids=Sha256::new();let mut hits=Sha256::new();let mut last=0;let mut count=0;
                let matched=s.fragment(&f,&filter,&m,occ,|id,v|{
                    assert!(id.0>last);last=id.0;ids.update(id.0.to_le_bytes());count+=v.len() as u64;digest_hits(&mut hits,id,&v);Ok(())
                })?;
                assert_eq!(matched,total);
                Ok(json!({"matches":total,"ids_sha256_u64le":format!("{:x}",ids.finalize()),"hits":count,"occurrence_sha256":format!("{:x}",hits.finalize())}))
            })?;
            let req = PageRequest {
                limit: 25,
                after: None,
                exact_total: true,
            };
            let (page, page_ns) = samples(n, || {
                db.read(&c, |s| s.fragment_page(&f, &filter, &m, occ, &req))
            })?;
            assert_eq!(page.exact_total, Some(total));
            let free = PageRequest {
                exact_total: false,
                ..req.clone()
            };
            let (first, first_ns) = samples(n, || {
                db.read(&c, |s| s.fragment_page(&f, &filter, &m, occ, &free))
            })?;
            assert_eq!(first.rows, page.rows);
            let (metered, alloc) = meter(|| {
                db.read(&c, |s| {
                    s.fragment(&f, &filter, &m, occ, |id, h| {
                        black_box((id, h));
                        Ok(())
                    })
                })
            });
            assert_eq!(metered?, total);
            rows.push(json!({"id":q["id"],"occurrences":format!("{occ:?}"),"identity":identity,"page":{"rows":page.rows,"total":page.exact_total,"more":page.next.is_some()},"count_free":{"rows":first.rows,"more":first.next.is_some()},"full_ns":full_ns,"page_ns":page_ns,"count_free_ns":first_ns,"allocations":alloc}));
        }
    }
    db.close();
    // Same authoritative native planner as the public API. The separate
    // instrumented pass is not used for uninstrumented latency claims.
    let lab = plybyte_native::unified_api::UnifiedLab::open_configured(
        path,
        None,
        true,
        opts().map_bytes,
        opts().max_read_age,
    )?;
    for row in &mut rows {
        let q = cases.iter().find(|q| q["id"] == row["id"]).unwrap();
        let (f, filter, m) = parse(q)?;
        let f = CompiledFragment::new(f)?;
        let m = CompiledMetadata::new(m)?;
        let occ = if row["occurrences"] == "All" {
            Occurrences::All
        } else {
            Occurrences::FirstPerGame
        };
        let d = lab.read_with_cancel(&c, |s, c| {
            s.fragment_visit_auto(&f, &filter, &m, occ, None, c, true, |id, h| {
                black_box((id, h));
                Ok(())
            })
        })?;
        assert_eq!(d.matches, row["identity"]["matches"].as_u64().unwrap());
        row["profile"] = json!({"candidates":d.candidates,"bodies":d.bodies,"headers":d.headers,"header_projections":d.header_projections,"summaries":d.summaries,"matches":d.matches,"planning_ns":d.planning_ns,"header_ns":d.header_ns,"summary_get_ns":d.summary_get_ns,"summary_filter_ns":d.summary_filter_ns,"body_ns":d.body_ns,"replay_ns":d.replay_ns,"result_ns":d.result_ns,"moves_replayed":d.work.moves_replayed,"positions_tested":d.work.positions_tested,"direct_ranges":d.direct_ranges,"summary_ranges":d.summary_ranges,"metadata_ranges":d.metadata_ranges});
        // P3_NEW_COUNTERS_START
        row["profile"]["predicate_checks"] = json!(d.work.predicate_checks);
        row["profile"]["moves_avoided"] = json!(d.work.moves_avoided);
        row["profile"]["touch_words_examined"] = json!(d.work.touch_words_examined);
        // P3_NEW_COUNTERS_END
        // P3_VARIATION_COUNTERS_START
        row["profile"]["branchless_replays"] = json!(d.branchless_replays);
        row["profile"]["branched_replays"] = json!(d.branched_replays);
        // P3_VARIATION_COUNTERS_END
    }
    lab.close();
    println!("{}", json!({"games":games,"rows":rows}));
    Ok(())
}
fn main() -> Any<()> {
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let a: Vec<_> = std::env::args().collect();
    assert!(a.len() == 4 || (a.len() == 5 && a[4] == "--variation-only"));
    run(Path::new(&a[1]), &a[2], Path::new(&a[3]), a.len() == 5)
}
fn parse(q: &Value) -> Any<(FragmentQuery, Filter, Criteria)> {
    let txt = |k: &str| q[k].as_str().unwrap_or("");
    let num = |k: &str, d: u16| -> Any<u16> {
        Ok(q[k].as_u64().map(u16::try_from).transpose()?.unwrap_or(d))
    };
    let f = FragmentQuery {
        look_for: parse_fragment(txt("look"))?,
        either: parse_fragment(txt("or"))?,
        exclude: parse_fragment(txt("exclude"))?,
        horizontal: txt("mirror").contains('h'),
        vertical: txt("mirror").contains('v'),
        first: num("first", 1)?,
        last: num("last", 40)?,
        length: num("length", 1)?,
        numbering: if txt("numbering") == "relative" {
            MoveNumbering::Relative
        } else {
            MoveNumbering::Fen
        },
        scope: if q["variations"] == true {
            Scope::AllVariations
        } else {
            Scope::Mainline
        },
    };
    let mut filters = vec![];
    if let Some(n) = q["elo_min"].as_u64() {
        filters.push(Filter::EloBoth {
            min: u16::try_from(n)?,
            max: u16::MAX,
        });
    }
    if q["result"] == "1/2" {
        filters.push(Filter::Result(GameResult::Draw));
    }
    let filter = if filters.is_empty() {
        Filter::All
    } else {
        Filter::And(filters)
    };
    let m = Criteria {
        scope: match txt("records") {
            "analysis" => RecordScope::Analysis,
            "all" => RecordScope::GamesAndAnalysis,
            _ => RecordScope::Games,
        },
        endings: if q["ending"] == "mate" {
            vec![Ending::Mate]
        } else {
            vec![]
        },
        ..Default::default()
    };
    Ok((f, filter, m))
}
fn digest_hits(h: &mut Sha256, id: GameId, hits: &[Hit]) {
    h.update(id.0.to_le_bytes());
    h.update((hits.len() as u64).to_le_bytes());
    for hit in hits {
        h.update(hit.ply.to_le_bytes());
        h.update((hit.variation.len() as u64).to_le_bytes());
        for p in &hit.variation {
            h.update(p.to_le_bytes());
        }
        h.update(hit.next.map_or(0u32, |n| u32::from(n) + 1).to_le_bytes());
    }
}
