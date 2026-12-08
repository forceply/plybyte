//! Generation update and reader throughput screen; excludes physical storage commit.
use plybyte_core::*;
use plybyte_index::*;
use std::{
    cell::Cell,
    collections::BTreeMap,
    hint::black_box,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};
struct Mem {
    id: Snapshot,
    games: BTreeMap<GameId, Game>,
}
impl Source for Mem {
    fn id(&self) -> Snapshot {
        self.id
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.games.get(&id).cloned().ok_or(Error::NotFound)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.games
            .get(&id)
            .map(|g| g.header.clone())
            .ok_or(Error::NotFound)
    }
}
fn sample(i: u64) -> Game {
    let mut g = plybyte_conformance::sample_game();
    g.header.id = GameId(i);
    g
}
fn timed<T>(n: usize, mut f: impl FnMut() -> T) -> Vec<u64> {
    (0..n)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed().as_nanos() as u64
        })
        .collect()
}
struct Interrupt<'a> {
    source: &'a Mem,
    reads: AtomicUsize,
    cancel: Cancel,
    signal: Cell<Option<Instant>>,
}
impl Source for Interrupt<'_> {
    fn id(&self) -> Snapshot {
        self.source.id()
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        self.source.game(id, c)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        if self.reads.fetch_add(1, Ordering::Relaxed) == 100 {
            self.signal.set(Some(Instant::now()));
            self.cancel.cancel();
        }
        self.source.header(id)
    }
}
fn main() {
    let n = std::env::args()
        .nth(1)
        .map(|v| v.parse::<u64>().unwrap())
        .unwrap_or(25000);
    assert!(n >= 1000);
    let id = Snapshot {
        source: [31; 16],
        generation: 1,
    };
    let c = Cancel::default();
    let old = Mem {
        id,
        games: (1..=n).map(|i| (GameId(i), sample(i))).collect(),
    };
    let query = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    let t = Instant::now();
    let base = GenerationIndex::build(id, old.games.values().cloned(), &c).unwrap();
    let base_ns = t.elapsed().as_nanos() as u64;
    let new_id = Snapshot {
        generation: 2,
        ..id
    };
    let mut edits = Vec::new();
    for i in 1..=20 {
        let mut g = sample(i);
        g.header.white_elo = Fact::Value(1900);
        g.header.result = Fact::Value(Score::BlackWin);
        edits.push(Change::Replace(g));
    }
    for i in 21..=40 {
        edits.push(Change::Delete(GameId(i)));
    }
    for i in n + 1..=n + 20 {
        edits.push(Change::Insert(sample(i)));
    }
    let update_ns = timed(30, || base.apply(new_id, edits.clone(), &c).unwrap());
    let next = base.apply(new_id, edits.clone(), &c).unwrap();
    let mut new = Mem {
        id: new_id,
        games: old.games.clone(),
    };
    for ch in edits {
        match ch {
            Change::Insert(g) | Change::Replace(g) => {
                new.games.insert(g.header.id, g);
            }
            Change::Delete(id) => {
                new.games.remove(&id);
            }
        }
    }
    let expected =
        plybyte_conformance::query(&new.games.values().cloned().collect::<Vec<_>>(), &query, &c)
            .unwrap();
    assert_eq!(next.query(&new, &query, &c).unwrap(), expected);
    assert_eq!(
        next.aggregate(&new, &query, &c).unwrap(),
        plybyte_conformance::aggregate(&expected)
    );
    let overlay_ns = timed(30, || next.query(&new, &query, &c).unwrap());
    let compact_ns = timed(5, || next.compact(&new, &c).unwrap());
    let compact = next.compact(&new, &c).unwrap();
    assert_eq!(compact.query(&new, &query, &c).unwrap(), expected);
    let compact_query_ns = timed(30, || compact.query(&new, &query, &c).unwrap());
    let idx = Index::build(new_id, new.games.values().cloned(), Mode::Adaptive, &c).unwrap();
    let page = PageRequest {
        limit: 25,
        after: None,
        exact_total: true,
    };
    let expected_page = idx.page(&new, &query, &page, &c).unwrap();
    let mut concurrent = vec![];
    for workers in [1, 2, 4] {
        let t = Instant::now();
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| {
                    for _ in 0..1000 {
                        assert_eq!(idx.page(&new, &query, &page, &c).unwrap(), expected_page);
                    }
                });
            }
        });
        concurrent.push(serde_json::json!({"workers":workers,"queries":workers*1000,"elapsed_ns":t.elapsed().as_nanos() as u64}));
    }
    let mut cancel_return_ns = Vec::new();
    let mut signal_return_ns = Vec::new();
    // Start a query, cancel from inside its 101st header fetch; count time from query start.
    for _ in 0..30 {
        let cancel = Cancel::default();
        let src = Interrupt {
            source: &new,
            reads: AtomicUsize::new(0),
            cancel: cancel.clone(),
            signal: Cell::new(None),
        };
        let t = Instant::now();
        assert_eq!(idx.query(&src, &query, &cancel), Err(Error::Cancelled));
        cancel_return_ns.push(t.elapsed().as_nanos() as u64);
        signal_return_ns.push(src.signal.get().unwrap().elapsed().as_nanos() as u64);
        assert_eq!(src.reads.load(Ordering::Relaxed), 101);
    }
    println!("{}",serde_json::to_string_pretty(&serde_json::json!({"games":n,"base_ns":base_ns,"update_60_changes_ns":update_ns,"overlay_query_ns":overlay_ns,"compaction_ns":compact_ns,"compacted_query_ns":compact_query_ns,"concurrent":concurrent,"query_start_to_cancel_return_ns":cancel_return_ns,"signal_to_cancel_return_ns":signal_return_ns,"notes":"repeated P0 game, in-memory overlay only; no physical commit; cancellation triggered at 101st header read, separate query-start and signal-to-return latencies"})).unwrap());
}
