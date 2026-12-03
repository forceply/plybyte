#![recursion_limit = "256"]
//! Physical posting-store experiment. LMDB read-only environment and redb logical read-only adapter.
use heed::{types::Bytes, Database as HDb, EnvFlags, EnvOpenOptions};
use plybyte_core::*;
use plybyte_index_lab::{disk::*, BuildLimits, Source};
use redb::Database;
#[cfg(test)]
use redb::TableDefinition;
use std::{
    collections::BTreeMap,
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    time::Instant,
};
type RecordWriter<'a> = dyn FnMut(&[u8], &[u8]) -> Result<()> + 'a;
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
use plybyte_index_lab::disk_readers::{Lmdb, Red, TABLE};
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
struct Scratch(PathBuf);
impl Scratch {
    fn new(root: &Path) -> Any<Self> {
        Ok(Self(plybyte_index_lab::create_scratch_dir(
            root, "p3-disk",
        )?))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Mem {
    id: SnapshotId,
    games: BTreeMap<GameId, Game>,
}
impl Source for Mem {
    fn id(&self) -> SnapshotId {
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
struct Counting<'a> {
    src: &'a Mem,
    bodies: std::cell::Cell<u64>,
    headers: std::cell::Cell<u64>,
}
impl<'a> Counting<'a> {
    fn new(src: &'a Mem) -> Self {
        Self {
            src,
            bodies: std::cell::Cell::new(0),
            headers: std::cell::Cell::new(0),
        }
    }
}
impl Source for Counting<'_> {
    fn id(&self) -> SnapshotId {
        self.src.id()
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        self.bodies.set(self.bodies.get() + 1);
        self.src.game(id, c)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.headers.set(self.headers.get() + 1);
        self.src.header(id)
    }
}
fn samples<T: PartialEq>(expected: &T, mut run: impl FnMut() -> Result<T>) -> Any<Vec<u64>> {
    let mut times = vec![];
    for _ in 0..30 {
        let t = Instant::now();
        let v = run()?;
        times.push(t.elapsed().as_nanos() as u64);
        assert!(v == *expected);
    }
    Ok(times)
}
fn verify(
    read: &impl DiskRead,
    src: &Mem,
    queries: &[Query],
    expected: &[Vec<Row>],
) -> Any<serde_json::Value> {
    let c = Cancel::default();
    let start = Instant::now();
    let idx = DiskIndex::open(read, src.id, &c)?;
    let projection_open_ns = start.elapsed().as_nanos() as u64;
    let start = Instant::now();
    let seal = idx.verify_seal(&c)?;
    let verify_seal_ns = start.elapsed().as_nanos() as u64;
    let mut metrics = vec![];
    for (q, rows) in queries.iter().zip(expected) {
        assert_eq!(idx.query(src, q, &c)?, *rows);
        let stats = plybyte_conformance::aggregate(rows);
        assert_eq!(idx.aggregate(src, q, &c)?, stats);
        let req = PageRequest {
            limit: 25,
            after: None,
            exact_total: true,
        };
        let p = idx.page(src, q, &req, &c)?;
        assert_eq!(p.rows, rows.iter().take(25).cloned().collect::<Vec<_>>());
        assert_eq!(p.exact_total, Some(rows.len() as u64));
        assert_eq!(p.next.is_some(), rows.len() > 25);
        if src.games.len() <= 1000 {
            let mut after = None;
            let mut all = vec![];
            loop {
                let page = idx.page(
                    src,
                    q,
                    &PageRequest {
                        limit: 17,
                        after,
                        exact_total: true,
                    },
                    &c,
                )?;
                assert_eq!(page.exact_total, Some(rows.len() as u64));
                all.extend(page.rows);
                after = page.next;
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(&all, rows);
        }
        let deep = if rows.len() > 100 {
            let first = idx.page(
                src,
                q,
                &PageRequest {
                    limit: (rows.len() / 2) as u32,
                    after: None,
                    exact_total: false,
                },
                &c,
            )?;
            let req = PageRequest {
                limit: 25,
                after: first.next,
                exact_total: false,
            };
            let p = idx.page(src, q, &req, &c)?;
            assert_eq!(
                p.rows,
                rows.iter()
                    .skip(rows.len() / 2)
                    .take(25)
                    .cloned()
                    .collect::<Vec<_>>()
            );
            Some(samples(&p, || idx.page(src, q, &req, &c))?)
        } else {
            None
        };
        let candidates = if let Some(PositionQuery {
            position: Position::Partial { masks, turn },
            ..
        }) = &q.position
        {
            Some(
                idx.pattern_candidates(
                    src,
                    &plybyte_index_lab::Pattern {
                        masks: masks.clone(),
                        turn: *turn,
                        ..Default::default()
                    },
                    &c,
                )?
                .len(),
            )
        } else {
            None
        };
        let counted = Counting::new(src);
        let no_count_req = PageRequest {
            limit: 25,
            after: None,
            exact_total: false,
        };
        let no_count = idx.page(&counted, q, &no_count_req, &c)?;
        assert_eq!(no_count.rows, p.rows);
        assert_eq!(no_count.next, p.next);
        assert_eq!(no_count.exact_total, None);
        let no_count_reads = [counted.bodies.get(), counted.headers.get()];
        let counted = Counting::new(src);
        assert_eq!(idx.page(&counted, q, &req, &c)?, p);
        let count_reads = [counted.bodies.get(), counted.headers.get()];
        let counted = Counting::new(src);
        assert_eq!(idx.aggregate(&counted, q, &c)?, stats);
        let aggregate_reads = [counted.bodies.get(), counted.headers.get()];
        if q.sort == Sort::Id
            && matches!(
                &q.position,
                Some(PositionQuery {
                    position: Position::Exact(_),
                    ..
                })
            )
        {
            let mut expected = rows.iter();
            let groups = idx.visit_exact_hits(src, q, &c, |id, hits| {
                let row = expected.next().expect("extra streamed occurrence group");
                assert_eq!(id, row.header.id);
                assert_eq!(hits, row.hits);
                Ok(())
            })?;
            assert_eq!(groups, rows.len() as u64);
            assert!(expected.next().is_none());
            let cancelled = Cancel::default();
            cancelled.cancel();
            assert!(matches!(
                idx.visit_exact_hits(src, q, &cancelled, |_, _| panic!("cancelled visitor")),
                Err(Error::Cancelled)
            ));
        }
        let full_ns = if matches!(
            &q.position,
            Some(PositionQuery {
                position: Position::Exact(_),
                ..
            })
        ) {
            Some(samples(rows, || idx.query(src, q, &c))?)
        } else {
            None
        };
        metrics.push(serde_json::json!({"count":rows.len(),"query":q,"full_ns":full_ns,"candidates":candidates,"first_no_count_ns":samples(&no_count,||idx.page(src,q,&no_count_req,&c))?,"no_count_reads":no_count_reads,"count_reads":count_reads,"aggregate_reads":aggregate_reads,"page_ns":samples(&p,||idx.page(src,q,&req,&c))?,"aggregate_ns":samples(&stats,||idx.aggregate(src,q,&c))?,"deep_ns":deep}));
    }
    let mut stale = src.id;
    stale.generation += 1;
    assert!(matches!(
        DiskIndex::open(read, stale, &c),
        Err(Error::Conflict)
    ));
    Ok(
        serde_json::json!({"workloads":metrics,"projection_open_ns":projection_open_ns,"verify_seal_ns":verify_seal_ns,"verified_records":seal.records}),
    )
}
#[cfg(target_os = "linux")]
fn read_bytes() -> Any<u64> {
    let io = fs::read_to_string("/proc/self/io")?;
    Ok(io
        .lines()
        .find_map(|l| l.strip_prefix("read_bytes: "))
        .ok_or("missing read_bytes")?
        .parse()?)
}
#[cfg(target_os = "linux")]
fn cold_probe(
    path: &Path,
    src: &Mem,
    queries: &[Query],
    expected: &[Vec<Row>],
) -> Any<serde_json::Value> {
    let c = Cancel::default();
    let mut metrics = vec![];
    let req = PageRequest {
        limit: 25,
        after: None,
        exact_total: true,
    };
    for i in [0usize, 1, 3] {
        let q = &queries[i];
        let rows = &expected[i];
        let mut trials = vec![];
        for _ in 0..5 {
            // The prior verified reader and every environment handle are closed.
            // Advise eviction ONLY of this experiment's own sealed data file.
            let status=std::process::Command::new("python3").args(["-c","import os,sys; f=os.open(sys.argv[1],os.O_RDONLY); os.posix_fadvise(f,0,0,os.POSIX_FADV_DONTNEED); os.close(f)"]).arg(path.join("data.mdb")).status()?;
            if !status.success() {
                return Err("file-local eviction advice failed".into());
            }
            let before = read_bytes()?;
            let t = Instant::now();
            // SAFETY: owned sealed immutable environment, all earlier handles closed.
            let env = unsafe {
                EnvOpenOptions::new()
                    .flags(EnvFlags::READ_ONLY)
                    .open(path)?
            };
            let tx = env.read_txn()?;
            let table = env.open_database(&tx, None)?.ok_or("missing table")?;
            let read = Lmdb { table, tx: &tx };
            let idx = DiskIndex::open(&read, src.id, &c)?;
            let open_ns = t.elapsed().as_nanos() as u64;
            let after_open = read_bytes()?;
            let t = Instant::now();
            let page = idx.page(src, q, &req, &c)?;
            let query_ns = t.elapsed().as_nanos() as u64;
            let after_query = read_bytes()?;
            assert_eq!(page.rows, rows.iter().take(25).cloned().collect::<Vec<_>>());
            assert_eq!(page.exact_total, Some(rows.len() as u64));
            assert_eq!(page.next.is_some(), rows.len() > 25);
            trials.push(serde_json::json!({"open_ns":open_ns,"query_ns":query_ns,"open_read_bytes":after_open.saturating_sub(before),"query_read_bytes":after_query.saturating_sub(after_open)}));
            drop(tx);
            env.prepare_for_closing().wait();
        }
        metrics.push(serde_json::json!({"query":q,"matching_games":rows.len(),"trials":trials}));
    }
    Ok(
        serde_json::json!({"method":"Linux POSIX_FADV_DONTNEED on private LMDB data file after closing all handles; previously verified immutable index, no seal scan during trials; game source remains in RAM; advisory only, actual process read_bytes recorded","workloads":metrics}),
    )
}
fn run(
    games: Vec<Game>,
    root: &Path,
    engine: &str,
    options: DiskBuildOptions,
    hybrid: bool,
    ordered_hot: bool,
    discover_hot: bool,
) -> Any<serde_json::Value> {
    let DiskBuildOptions {
        partitions,
        fingerprint_bits: bits,
        singleton_page_entries,
    } = options;
    let scratch = Scratch::new(root)?;
    let id = SnapshotId {
        source: [32; 16],
        generation: 1,
    };
    let c = Cancel::default();
    let mut queries = vec![];
    let query = |start, filter| Query {
        filter,
        position: Some(PositionQuery {
            position: Position::Exact(start),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    queries.push(query(Start::Standard, Filter::All));
    let g = games
        .iter()
        .max_by_key(|g| g.line.moves.len())
        .ok_or("empty games")?;
    let mut b = g.start.board()?;
    for n in &g.line.moves {
        b.play(gigachess::Move::from_word(n.word))?;
    }
    queries.push(query(Start::Board96(b.to_board96()?.to_vec()), Filter::All));
    queries.push(query(Start::Standard, Filter::Result(GameResult::Draw)));
    queries.push(query(
        Start::Fen {
            fen: "4k3/8/8/8/8/8/8/4K3 w - - 0 1".into(),
            chess960: false,
        },
        Filter::All,
    ));
    if games.len() <= 1000 && hybrid {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                for filter in [
                    Filter::All,
                    Filter::Not(Box::new(Filter::Result(GameResult::Draw))),
                    Filter::And(vec![
                        Filter::Year {
                            min: 1990,
                            max: 2026,
                        },
                        Filter::EloBoth {
                            min: 1000,
                            max: 3000,
                        },
                    ]),
                ] {
                    queries.push(Query {
                        filter,
                        position: Some(PositionQuery {
                            position: Position::Exact(Start::Standard),
                            scope,
                            occurrences,
                        }),
                        sort: Sort::Id,
                    });
                }
            }
        }
    }
    if hybrid {
        // Selective partial query: same piece placement, regardless of castling/EP/turn.
        let mut masks = vec![];
        for (color, c) in [gigachess::Color::White, gigachess::Color::Black]
            .into_iter()
            .enumerate()
        {
            for (role, r) in [
                gigachess::Role::Pawn,
                gigachess::Role::Knight,
                gigachess::Role::Bishop,
                gigachess::Role::Rook,
                gigachess::Role::Queen,
                gigachess::Role::King,
            ]
            .into_iter()
            .enumerate()
            {
                let bb = b.piece_bb(c, r);
                masks.push(PieceMask {
                    color: color as u8,
                    role: role as u8,
                    required: bb,
                    forbidden: !bb,
                });
            }
        }
        queries.push(Query {
            filter: Filter::All,
            position: Some(PositionQuery {
                position: Position::Partial { masks, turn: None },
                scope: Scope::AllVariations,
                occurrences: Occurrences::All,
            }),
            sort: Sort::Id,
        });
    }
    if hybrid && games.len() <= 1000 {
        for sort in [
            Sort::YearAscending,
            Sort::YearDescending,
            Sort::WhiteEloDescending,
        ] {
            for position in [
                Position::Exact(Start::Standard),
                Position::Partial {
                    masks: vec![],
                    turn: Some(0),
                },
            ] {
                queries.push(Query {
                    filter: Filter::All,
                    position: Some(PositionQuery {
                        position,
                        scope: Scope::AllVariations,
                        occurrences: Occurrences::All,
                    }),
                    sort,
                });
            }
        }
    }
    if hybrid {
        for (masks, turn, filter) in [
            (vec![], Some(0), Filter::All),
            (vec![], Some(0), Filter::Result(GameResult::Draw)),
            (
                vec![PieceMask {
                    color: 0,
                    role: 0,
                    required: 1u64 << 28,
                    forbidden: 0,
                }],
                None,
                Filter::All,
            ),
        ] {
            queries.push(Query {
                filter,
                position: Some(PositionQuery {
                    position: Position::Partial { masks, turn },
                    scope: Scope::AllVariations,
                    occurrences: Occurrences::FirstPerGame,
                }),
                sort: Sort::Id,
            });
        }
    }
    queries.push(Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    });
    let expected = queries
        .iter()
        .map(|q| plybyte_conformance::query(&games, q, &c))
        .collect::<Result<Vec<_>>>()?;
    let src = Mem {
        id,
        games: games.into_iter().map(|g| (g.header.id, g)).collect(),
    };
    let external_merge = std::env::var_os("P3_EXTERNAL_MERGE").is_some();
    let limits = BuildLimits {
        max_scratch_bytes: if src.games.len() > 25000 {
            480 * 1024 * 1024
        } else {
            160 * 1024 * 1024
        },
        max_partition_records: if external_merge {
            10000
        } else if src.games.len() > 25000 {
            320000
        } else {
            250000
        },
    };
    let map_size = 512 * 1024 * 1024;
    if src.games.len() > 100000 {
        return Err("scale screen capped at 100000 games".into());
    }
    fn plies(line: &Line) -> usize {
        line.moves.len()
            + line
                .moves
                .iter()
                .flat_map(|n| &n.alternatives)
                .map(plies)
                .sum::<usize>()
    }
    let mainline_plies = src
        .games
        .values()
        .map(|g| g.line.moves.len())
        .sum::<usize>();
    let all_plies = src.games.values().map(|g| plies(&g.line)).sum::<usize>();
    let discovery_start = Instant::now();
    let plan = if hybrid && discover_hot {
        Some(discover_hot_positions(
            id,
            src.games.values(),
            DiscoveryOptions::default(),
            &c,
        )?)
    } else {
        None
    };
    let discovery_ns = if plan.is_some() {
        discovery_start.elapsed().as_nanos() as u64
    } else {
        0
    };
    let t = Instant::now();
    let build_for = |put_record: &mut RecordWriter<'_>| {
        if hybrid && external_merge {
            build_disk_hybrid_external(
                id,
                src.games.values().cloned(),
                &scratch.0,
                limits,
                options,
                &c,
                put_record,
            )
        } else if let Some(plan) = &plan {
            build_disk_hybrid_discovered(
                id,
                src.games.values().cloned(),
                &scratch.0,
                limits,
                (options, plan),
                &c,
                put_record,
            )
        } else if hybrid && ordered_hot {
            build_disk_hybrid_ordered(
                id,
                src.games.values().cloned(),
                &scratch.0,
                limits,
                HotBuildOptions {
                    disk: options,
                    starts: standard_opening_hot_starts()?,
                },
                &c,
                put_record,
            )
        } else if hybrid {
            build_disk_hybrid_with_options(
                id,
                src.games.values().cloned(),
                &scratch.0,
                limits,
                DiskBuildOptions {
                    partitions,
                    fingerprint_bits: bits,
                    singleton_page_entries,
                },
                &c,
                put_record,
            )
        } else {
            build_disk(
                id,
                src.games.values().cloned(),
                &scratch.0,
                limits,
                bits,
                &c,
                put_record,
            )
        }
    };
    let (stats, build_ns, file_bytes, open_ns, metrics) = if engine == "redb" {
        let p = scratch.0.join("index.redb");
        let db = Database::create(&p)?;
        let tx = db.begin_write()?;
        let stats = {
            let mut tab = tx.open_table(TABLE)?;
            build_for(&mut |k, v| {
                tab.insert(k, v).map_err(io)?;
                Ok(())
            })?
        };
        tx.commit()?;
        drop(db);
        let build = t.elapsed().as_nanos() as u64;
        let bytes = fs::metadata(&p)?.len();
        let t = Instant::now();
        let db = Database::open(&p)?;
        let open = t.elapsed().as_nanos() as u64;
        let tx = db.begin_read()?;
        let read = Red(tx.open_table(TABLE)?);
        let metrics = verify(&read, &src, &queries, &expected)?;
        (stats, build, bytes, open, metrics)
    } else if engine == "lmdb" {
        let p = scratch.0.join("lmdb");
        fs::create_dir(&p)?;
        // SAFETY: private fresh scratch directory; no other environment, file mutation,
        // resize or external process access. Drop all handles before reopening.
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(map_size)
                .max_dbs(1)
                .open(&p)?
        };
        let mut tx = env.write_txn()?;
        let table: HDb<Bytes, Bytes> = env.create_database(&mut tx, None)?;
        let stats = build_for(&mut |k, v| table.put(&mut tx, k, v).map_err(io))?;
        tx.commit()?;
        env.force_sync()?;
        env.prepare_for_closing().wait();
        let build = t.elapsed().as_nanos() as u64;
        let bytes = fs::metadata(p.join("data.mdb"))?.len();
        let t = Instant::now();
        // SAFETY: same exclusively owned immutable directory; normal LMDB locks,
        // read-only data environment, no concurrent writer or map resize.
        let env = unsafe { EnvOpenOptions::new().flags(EnvFlags::READ_ONLY).open(&p)? };
        assert!(env.write_txn().is_err());
        let open = t.elapsed().as_nanos() as u64;
        let tx = env.read_txn()?;
        let table = env.open_database(&tx, None)?.ok_or("missing table")?;
        let metrics = verify(&Lmdb { table, tx: &tx }, &src, &queries, &expected)?;
        drop(tx);
        env.prepare_for_closing().wait();
        #[cfg(target_os = "linux")]
        let metrics = if std::env::var_os("P3_COLD_PROBE").is_some() {
            let mut metrics = metrics;
            metrics["cold_probe"] = cold_probe(&p, &src, &queries, &expected)?;
            metrics
        } else {
            metrics
        };
        (stats, build, bytes, open, metrics)
    } else {
        return Err("unknown engine".into());
    };
    Ok(
        serde_json::json!({"engine":engine,"hybrid":hybrid,"ordered_hot":ordered_hot,"discover_hot":discover_hot,"discovery_ns":discovery_ns,"discovery":plan.as_ref().map(|p|serde_json::json!({"observations":p.observations(),"error_bound":p.error_bound(),"unselected_upper_bound":p.unselected_upper_bound(),"peak_counters":p.peak_counters(),"selected_lower_bounds":p.selected().iter().map(|p|p.lower_bound).collect::<Vec<_>>()})),"streamed_hot_positions":stats.streamed_hot_positions,"streamed_hot_hits":stats.streamed_hot_hits,"peak_hot_buffer_hits":stats.peak_hot_buffer_hits,"sidecar_bytes":stats.sidecar_bytes,"reach_bytes":stats.reach_bytes,"games":src.games.len(),"mainline_plies":mainline_plies,"all_plies":all_plies,"positions":stats.positions,"singletons":stats.singletons,"singleton_pages":stats.singleton_pages,"scratch_raw_bytes":stats.scratch.raw_bytes,"scratch_compressed_blocks":stats.scratch.compressed_blocks,"configured_partitions":stats.scratch.configured_partitions,"buffer_block_bytes":stats.scratch.buffer_block_bytes,"fingerprint_bits":bits,"singleton_page_entries":singleton_page_entries,"blocks":stats.blocks,"logical_kv_bytes":stats.kv_bytes,"scratch_bytes":stats.scratch.scratch_bytes,"external_merge":external_merge,"merge_partitions":stats.scratch.merge_partitions,"merge_runs":stats.scratch.merge_runs,"merge_passes":stats.scratch.merge_passes,"peak_sort_records":stats.scratch.peak_sort_records,"peak_scratch_bytes":stats.scratch.peak_scratch_bytes,"max_partition_records":stats.scratch.max_partition_records,"file_bytes":file_bytes,"build_ns":build_ns,"reopen_ns":open_ns,"workloads":metrics["workloads"],"cold_probe":metrics["cold_probe"],"projection_open_ns":metrics["projection_open_ns"],"verify_seal_ns":metrics["verify_seal_ns"],"verified_records":metrics["verified_records"],"notes":"one pinned read txn; warm page, aggregation, deep page; full rows and opening oracle verified; redb logical read-only only; LMDB READ_ONLY data open uses lock file; hybrid persists numeric projection, hot bitmaps/cache; reach persisted; seal verified before timed reads"}),
    )
}
fn main() -> Any<()> {
    let mut a = std::env::args().skip(1);
    let engine = a.next().ok_or("engine")?;
    let root = PathBuf::from(a.next().ok_or("scratch dir")?);
    let args = a.collect::<Vec<_>>();
    let hybrid = args.iter().any(|v| v == "--hybrid");
    let ordered_hot = args.iter().any(|v| v == "--ordered-hot");
    let discover_hot = args.iter().any(|v| v == "--discover-hot");
    let bits = args
        .iter()
        .find_map(|v| v.strip_prefix("--bits="))
        .map(str::parse::<u8>)
        .transpose()?
        .unwrap_or(64);
    let partitions = args
        .iter()
        .find_map(|v| v.strip_prefix("--partitions="))
        .map(str::parse::<usize>)
        .transpose()?
        .unwrap_or(64);
    let singleton_page_entries = args
        .iter()
        .find_map(|v| v.strip_prefix("--singleton-page="))
        .map(str::parse::<usize>)
        .transpose()?
        .unwrap_or(128);
    let limit = args
        .iter()
        .find_map(|v| v.strip_prefix("--limit="))
        .map(str::parse::<usize>)
        .transpose()?;
    if limit.is_some_and(|n| n == 0 || n > 100000) {
        return Err("invalid prefix limit".into());
    }
    let mut games = vec![];
    let mut input = BufReader::new(std::io::stdin().lock());
    let result = plybyte_core::pgn::read_pgn(&mut input, &Cancel::default(), |g| {
        games.push(g);
        if limit == Some(games.len()) {
            return Err(Error::Unsupported("prefix complete"));
        }
        Ok(())
    });
    match result {
        Err(Error::Unsupported("prefix complete")) => {
            std::io::copy(&mut input, &mut std::io::sink())?;
        }
        Err(e) => return Err(e.into()),
        Ok(_) => {}
    }
    if limit.is_some_and(|n| games.len() != n) {
        return Err("short prefix".into());
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&run(
            games,
            &root,
            &engine,
            DiskBuildOptions {
                partitions,
                fingerprint_bits: bits,
                singleton_page_entries
            },
            hybrid,
            ordered_hot,
            discover_hot
        )?)?
    );
    Ok(())
}
#[test]
fn physical_reopen_and_forced_collisions() {
    for engine in ["redb", "lmdb"] {
        let games = plybyte_conformance::fixtures::semantic_games().unwrap();
        run(
            games,
            &std::env::temp_dir(),
            engine,
            DiskBuildOptions {
                fingerprint_bits: 0,
                ..Default::default()
            },
            false,
            false,
            false,
        )
        .unwrap();
    }
}

#[test]
fn aborted_build_preserves_committed_generation() {
    let c = Cancel::default();
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    let id = SnapshotId {
        source: [44; 16],
        generation: 1,
    };
    let src = Mem {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let limits = BuildLimits {
        max_scratch_bytes: 1024 * 1024,
        max_partition_records: 10000,
    };
    let q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    let expected = plybyte_conformance::query(&games, &q, &c).unwrap();
    let mut next = id;
    next.generation += 1;
    let p = scratch.0.join("old.redb");
    let db = Database::create(&p).unwrap();
    let tx = db.begin_write().unwrap();
    {
        let mut t = tx.open_table(TABLE).unwrap();
        build_disk(
            id,
            games.iter().cloned(),
            &scratch.0,
            limits,
            64,
            &c,
            |k, v| {
                t.insert(k, v).map_err(io)?;
                Ok(())
            },
        )
        .unwrap();
    }
    tx.commit().unwrap();
    // Fresh uncommitted target fails after actual writes, including a deterministic cancellation.
    let target = scratch.0.join("new.redb");
    let newdb = Database::create(&target).unwrap();
    let tx = newdb.begin_write().unwrap();
    {
        let mut tab = tx.open_table(TABLE).unwrap();
        let cancel = Cancel::default();
        let mut writes = 0;
        let e = build_disk(
            next,
            games.iter().cloned(),
            &scratch.0,
            limits,
            64,
            &cancel,
            |k, v| {
                tab.insert(k, v).map_err(io)?;
                writes += 1;
                if writes == 3 {
                    cancel.cancel();
                }
                Ok(())
            },
        );
        assert!(matches!(e, Err(Error::Cancelled)));
        assert_eq!(writes, 3);
    }
    tx.abort().unwrap();
    drop(newdb);
    let newdb = Database::open(&target).unwrap();
    let tx = newdb.begin_read().unwrap();
    assert!(tx.open_table(TABLE).is_err());
    drop(tx);
    drop(newdb);
    let tx = db.begin_read().unwrap();
    let rd = Red(tx.open_table(TABLE).unwrap());
    let idx = DiskIndex::open(&rd, id, &c).unwrap();
    assert_eq!(idx.query(&src, &q, &c).unwrap(), expected);
    drop(rd);
    drop(tx);
    drop(db);

    let p = scratch.0.join("old-lmdb");
    fs::create_dir(&p).unwrap();
    // SAFETY: exclusively owned scratch directory; normal locking, no external mutations.
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(8 * 1024 * 1024)
            .max_dbs(2)
            .open(&p)
            .unwrap()
    };
    let mut tx = env.write_txn().unwrap();
    let table: HDb<Bytes, Bytes> = env.create_database(&mut tx, Some("old")).unwrap();
    build_disk(
        id,
        games.iter().cloned(),
        &scratch.0,
        limits,
        64,
        &c,
        |k, v| table.put(&mut tx, k, v).map_err(io),
    )
    .unwrap();
    tx.commit().unwrap();
    let mut tx = env.write_txn().unwrap();
    let table_new: HDb<Bytes, Bytes> = env.create_database(&mut tx, Some("new")).unwrap();
    let mut writes = 0;
    let e = build_disk(
        next,
        games.iter().cloned(),
        &scratch.0,
        limits,
        64,
        &c,
        |k, v| {
            writes += 1;
            if writes == 3 {
                return Err(Error::Io("injected write failure".into()));
            }
            table_new.put(&mut tx, k, v).map_err(io)
        },
    );
    assert!(matches!(e, Err(Error::Io(_))));
    assert_eq!(writes, 3);
    tx.abort();
    env.prepare_for_closing().wait();
    // SAFETY: same immutable owned directory; all prior handles dropped.
    let env = unsafe {
        EnvOpenOptions::new()
            .max_dbs(2)
            .flags(EnvFlags::READ_ONLY)
            .open(&p)
            .unwrap()
    };
    let tx = env.read_txn().unwrap();
    assert!(env
        .open_database::<Bytes, Bytes>(&tx, Some("new"))
        .unwrap()
        .is_none());
    let table = env.open_database(&tx, Some("old")).unwrap().unwrap();
    let rd = Lmdb { table, tx: &tx };
    let idx = DiskIndex::open(&rd, id, &c).unwrap();
    assert_eq!(idx.query(&src, &q, &c).unwrap(), expected);
    drop(tx);
    env.prepare_for_closing().wait();
}

#[test]
fn physical_blocks_and_deep_cursors_match_oracle() {
    let base = plybyte_conformance::sample_game();
    let games: Vec<_> = (1..=330u64)
        .map(|id| {
            let mut g = base.clone();
            g.header.id = GameId(id * 3);
            g.header.date.year = (id % 7 != 0).then_some(1990 + (id % 30) as u16);
            g.header.white_elo = (id % 5 != 0).then_some(1800 + (id % 500) as u16);
            if id % 3 == 0 {
                g.header.result = GameResult::Draw;
            }
            g
        })
        .collect();
    for engine in ["redb", "lmdb"] {
        run(
            games.clone(),
            &std::env::temp_dir(),
            engine,
            DiskBuildOptions::default(),
            false,
            false,
            false,
        )
        .unwrap();
        run(
            games.clone(),
            &std::env::temp_dir(),
            engine,
            DiskBuildOptions {
                fingerprint_bits: 48,
                partitions: 256,
                singleton_page_entries: 384,
            },
            true,
            true,
            false,
        )
        .unwrap();
        run(
            games.clone(),
            &std::env::temp_dir(),
            engine,
            DiskBuildOptions {
                fingerprint_bits: 48,
                partitions: 256,
                singleton_page_entries: 384,
            },
            true,
            false,
            true,
        )
        .unwrap();
    }
}

#[test]
fn crash_worker() {
    let Ok(root) = std::env::var("P3_CRASH_WORKER") else {
        return;
    };
    let root = PathBuf::from(root);
    let engine = std::env::var("P3_CRASH_ENGINE").unwrap();
    let c = Cancel::default();
    let id = SnapshotId {
        source: [52; 16],
        generation: 2,
    };
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    let limits = BuildLimits {
        max_scratch_bytes: 1024 * 1024,
        max_partition_records: 10000,
    };
    // Signal only after real writes and a manifest have reached an UNCOMMITTED transaction.
    // Parent kills this exact subprocess, never any external process.
    let pause = || -> ! {
        fs::write(root.join("ready"), b"uncommitted transaction").unwrap();
        loop {
            std::thread::park();
        }
    };
    if engine == "redb" {
        let db = Database::open(root.join("crash.redb")).unwrap();
        let tx = db.begin_write().unwrap();
        let mut tab = tx
            .open_table(TableDefinition::<&[u8], &[u8]>::new("new"))
            .unwrap();
        build_disk(id, games, &root, limits, 64, &c, |k, v| {
            tab.insert(k, v).map_err(io)?;
            Ok(())
        })
        .unwrap();
        pause();
    } else {
        // SAFETY: parent closed all environment handles; child is the sole owner
        // of this private test directory, with normal LMDB locking.
        let env = unsafe {
            EnvOpenOptions::new()
                .max_dbs(2)
                .map_size(8 * 1024 * 1024)
                .open(root.join("crash-lmdb"))
                .unwrap()
        };
        let mut tx = env.write_txn().unwrap();
        let tab: HDb<Bytes, Bytes> = env.create_database(&mut tx, Some("new")).unwrap();
        build_disk(id, games, &root, limits, 64, &c, |k, v| {
            tab.put(&mut tx, k, v).map_err(io)
        })
        .unwrap();
        pause();
    }
}
#[test]
fn process_kill_before_commit_preserves_old_index() {
    let c = Cancel::default();
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    let id = SnapshotId {
        source: [52; 16],
        generation: 1,
    };
    let src = Mem {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    let q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    let expected = plybyte_conformance::query(&games, &q, &c).unwrap();
    let limits = BuildLimits {
        max_scratch_bytes: 1024 * 1024,
        max_partition_records: 10000,
    };
    for engine in ["redb", "lmdb"] {
        let s = Scratch::new(&std::env::temp_dir()).unwrap();
        let redpath = s.0.join("crash.redb");
        let lmpath = s.0.join("crash-lmdb");
        if engine == "redb" {
            let db = Database::create(&redpath).unwrap();
            let tx = db.begin_write().unwrap();
            {
                let mut tab = tx.open_table(TABLE).unwrap();
                build_disk(id, games.iter().cloned(), &s.0, limits, 64, &c, |k, v| {
                    tab.insert(k, v).map_err(io)?;
                    Ok(())
                })
                .unwrap();
            }
            tx.commit().unwrap();
            drop(db);
        } else {
            fs::create_dir(&lmpath).unwrap();
            // SAFETY: private fresh directory, no other handles.
            let env = unsafe {
                EnvOpenOptions::new()
                    .max_dbs(2)
                    .map_size(8 * 1024 * 1024)
                    .open(&lmpath)
                    .unwrap()
            };
            let mut tx = env.write_txn().unwrap();
            let tab: HDb<Bytes, Bytes> = env.create_database(&mut tx, Some("old")).unwrap();
            build_disk(id, games.iter().cloned(), &s.0, limits, 64, &c, |k, v| {
                tab.put(&mut tx, k, v).map_err(io)
            })
            .unwrap();
            tx.commit().unwrap();
            env.force_sync().unwrap();
            env.prepare_for_closing().wait();
        }
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("crash_worker")
            .env("P3_CRASH_WORKER", &s.0)
            .env("P3_CRASH_ENGINE", engine)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + std::time::Duration::from_secs(15);
        while !s.0.join("ready").exists() && Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let ready = s.0.join("ready").exists();
        // Always reap child, including on timeout or unexpected failure.
        let _ = child.kill();
        let status = child.wait().unwrap();
        assert!(ready, "{engine} worker never signalled");
        assert!(!status.success());
        if engine == "redb" {
            let db = Database::open(&redpath).unwrap();
            let tx = db.begin_read().unwrap();
            assert!(tx
                .open_table(TableDefinition::<&[u8], &[u8]>::new("new"))
                .is_err());
            let read = Red(tx.open_table(TABLE).unwrap());
            let idx = DiskIndex::open(&read, id, &c).unwrap();
            assert_eq!(idx.query(&src, &q, &c).unwrap(), expected);
        } else {
            // SAFETY: child is reaped, no writer or external mutation.
            let env = unsafe {
                EnvOpenOptions::new()
                    .max_dbs(2)
                    .flags(EnvFlags::READ_ONLY)
                    .open(&lmpath)
                    .unwrap()
            };
            let tx = env.read_txn().unwrap();
            assert!(env
                .open_database::<Bytes, Bytes>(&tx, Some("new"))
                .unwrap()
                .is_none());
            let read = Lmdb {
                table: env.open_database(&tx, Some("old")).unwrap().unwrap(),
                tx: &tx,
            };
            let idx = DiskIndex::open(&read, id, &c).unwrap();
            assert_eq!(idx.query(&src, &q, &c).unwrap(), expected);
            drop(tx);
            env.prepare_for_closing().wait();
        }
    }
}

#[test]
fn lmdb_map_full_preserves_committed_sealed_index() {
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let c = Cancel::default();
    let id = SnapshotId {
        source: [53; 16],
        generation: 1,
    };
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    let limits = BuildLimits {
        max_scratch_bytes: 1024 * 1024,
        max_partition_records: 10000,
    };
    let p = scratch.0.join("capacity");
    fs::create_dir(&p).unwrap();
    // SAFETY: private fresh test directory, no concurrent or external mutations.
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(1024 * 1024)
            .max_dbs(2)
            .open(&p)
            .unwrap()
    };
    let mut tx = env.write_txn().unwrap();
    let table: HDb<Bytes, Bytes> = env.create_database(&mut tx, Some("old")).unwrap();
    build_disk_hybrid(id, games.iter().cloned(), &scratch.0, limits, &c, |k, v| {
        table.put(&mut tx, k, v).map_err(io)
    })
    .unwrap();
    tx.commit().unwrap();
    let mut tx = env.write_txn().unwrap();
    let table_new: HDb<Bytes, Bytes> = env.create_database(&mut tx, Some("new")).unwrap();
    let data = vec![7u8; 2 * 1024 * 1024];
    assert!(matches!(
        table_new.put(&mut tx, b"capacity-probe", &data),
        Err(heed::Error::Mdb(heed::MdbError::MapFull))
    ));
    tx.abort();
    env.prepare_for_closing().wait();
    // SAFETY: same exclusively owned immutable directory, prior environment closed.
    let env = unsafe {
        EnvOpenOptions::new()
            .max_dbs(2)
            .flags(EnvFlags::READ_ONLY)
            .open(&p)
            .unwrap()
    };
    let tx = env.read_txn().unwrap();
    assert!(env
        .open_database::<Bytes, Bytes>(&tx, Some("new"))
        .unwrap()
        .is_none());
    let read = Lmdb {
        table: env.open_database(&tx, Some("old")).unwrap().unwrap(),
        tx: &tx,
    };
    let idx = DiskIndex::open_verified(&read, id, &c).unwrap();
    let src = Mem {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    let q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    assert_eq!(
        idx.query(&src, &q, &c).unwrap(),
        plybyte_conformance::query(&games, &q, &c).unwrap()
    );
    drop(tx);
    env.prepare_for_closing().wait();
}

#[test]
fn ordered_hot_bypasses_partition_cap_and_rejects_unsorted_inputs() {
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let c = Cancel::default();
    let id = SnapshotId {
        source: [93; 16],
        generation: 1,
    };
    let mut game = plybyte_conformance::sample_game();
    game.line.moves.clear();
    game.header.mainline_plies = 0;
    let games: Vec<_> = (1..=4097)
        .map(|i| {
            let mut g = game.clone();
            g.header.id = GameId(i * 3);
            g
        })
        .collect();
    let limits = BuildLimits {
        max_scratch_bytes: 1,
        max_partition_records: 1,
    };
    let options = HotBuildOptions {
        disk: DiskBuildOptions::default(),
        starts: vec![Start::Standard],
    };
    let db = Database::create(scratch.0.join("hot.redb")).unwrap();
    let tx = db.begin_write().unwrap();
    {
        let mut tab = tx.open_table(TABLE).unwrap();
        let stats = build_disk_hybrid_ordered(
            id,
            games.iter().cloned(),
            &scratch.0,
            limits,
            options.clone(),
            &c,
            |k, v| {
                tab.insert(k, v).map_err(io)?;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(stats.streamed_hot_hits, 4097);
        assert_eq!(stats.peak_hot_buffer_hits, 128);
        assert_eq!(stats.scratch.scratch_bytes, 0);
        assert_eq!(stats.blocks, 33);
        assert_eq!(stats.positions, 1);
    }
    tx.commit().unwrap();
    let read = db.begin_read().unwrap();
    let adapter = Red(read.open_table(TABLE).unwrap());
    let idx = DiskIndex::open_verified(&adapter, id, &c).unwrap();
    let src = Mem {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    let q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    let expected = plybyte_conformance::query(&games, &q, &c).unwrap();
    assert_eq!(idx.query(&src, &q, &c).unwrap(), expected);
    assert_eq!(
        idx.aggregate(&src, &q, &c).unwrap(),
        plybyte_conformance::aggregate(&expected)
    );
    let page = idx
        .page(
            &src,
            &q,
            &PageRequest {
                limit: 25,
                after: None,
                exact_total: true,
            },
            &c,
        )
        .unwrap();
    assert_eq!(page.exact_total, Some(4097));
    assert_eq!(page.rows, expected[..25]);
    assert!(matches!(
        build_disk_hybrid_ordered(
            id,
            games.iter().rev().cloned(),
            &scratch.0,
            limits,
            options,
            &c,
            |_, _| Ok(())
        ),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        build_disk_hybrid(
            id,
            games.iter().cloned(),
            &scratch.0,
            limits,
            &c,
            |_, _| Ok(())
        ),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn broad_pattern_seek_filter_and_external_cancellation() {
    let c = Cancel::default();
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let id = SnapshotId {
        source: [94; 16],
        generation: 1,
    };
    let games: Vec<_> = (1..=700)
        .map(|i| {
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId(i * 3);
            g.header.result = if i % 7 == 0 {
                GameResult::Draw
            } else {
                GameResult::WhiteWin
            };
            g
        })
        .collect();
    let src = Mem {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    let db = Database::create(scratch.0.join("broad.redb")).unwrap();
    let tx = db.begin_write().unwrap();
    {
        let mut t = tx.open_table(TABLE).unwrap();
        build_disk_hybrid(
            id,
            games.iter().cloned(),
            &scratch.0,
            BuildLimits {
                max_scratch_bytes: 4 * 1024 * 1024,
                max_partition_records: 10000,
            },
            &c,
            |k, v| {
                t.insert(k, v).map_err(io)?;
                Ok(())
            },
        )
        .unwrap();
    }
    tx.commit().unwrap();
    let tx = db.begin_read().unwrap();
    let read = Red(tx.open_table(TABLE).unwrap());
    let idx = DiskIndex::open_verified(&read, id, &c).unwrap();
    let mut q = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Partial {
                masks: vec![],
                turn: Some(0),
            },
            scope: Scope::AllVariations,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    };
    for filter in [Filter::All, Filter::Result(GameResult::Draw)] {
        q.filter = filter;
        let oracle = plybyte_conformance::query(&games, &q, &c).unwrap();
        let count = Counting::new(&src);
        let mut req = PageRequest {
            limit: 25,
            after: None,
            exact_total: false,
        };
        let first = idx.page(&count, &q, &req, &c).unwrap();
        assert_eq!(first.rows, oracle[..25]);
        assert_eq!(count.bodies.get(), 26);
        assert_eq!(count.headers.get(), 25);
        req.after = first.next;
        let count = Counting::new(&src);
        let second = idx.page(&count, &q, &req, &c).unwrap();
        assert_eq!(second.rows, oracle[25..50]);
        assert_eq!(count.bodies.get(), 27);
        let count = Counting::new(&src);
        req.exact_total = true;
        let full = idx.page(&count, &q, &req, &c).unwrap();
        assert_eq!(full.rows, oracle[25..50]);
        assert_eq!(full.exact_total, Some(oracle.len() as u64));
        assert_eq!(count.bodies.get(), oracle.len() as u64);
        let count = Counting::new(&src);
        assert_eq!(
            idx.aggregate(&count, &q, &c).unwrap(),
            plybyte_conformance::aggregate(&oracle)
        );
        assert_eq!(count.headers.get(), 0);
        let mut forged = req.after.clone().unwrap();
        forged.opaque[1..9].copy_from_slice(&1u64.to_le_bytes());
        req.after = Some(forged);
        assert!(matches!(
            idx.page(&src, &q, &req, &c),
            Err(Error::StaleCursor)
        ));
    }
    // A separate thread signals cancellation after the query reaches its 100th body read.
    struct Interrupt<'a> {
        src: &'a Mem,
        n: std::cell::Cell<usize>,
        trigger: std::sync::mpsc::Sender<()>,
        ack: std::sync::mpsc::Receiver<()>,
    }
    impl Source for Interrupt<'_> {
        fn id(&self) -> SnapshotId {
            self.src.id
        }
        fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
            self.n.set(self.n.get() + 1);
            if self.n.get() == 100 {
                self.trigger.send(()).unwrap();
                self.ack
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
            }
            self.src.game(id, c)
        }
        fn header(&self, id: GameId) -> Result<Header> {
            self.src.header(id)
        }
    }
    q.filter = Filter::All;
    let (trigger, signal) = std::sync::mpsc::channel();
    let (done, ack) = std::sync::mpsc::channel();
    let cancel = Cancel::default();
    std::thread::scope(|scope| {
        let token = cancel.clone();
        let worker = scope.spawn(move || {
            signal
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            token.cancel();
            done.send(()).unwrap();
        });
        let source = Interrupt {
            src: &src,
            n: std::cell::Cell::new(0),
            trigger,
            ack,
        };
        assert!(matches!(
            idx.aggregate(&source, &q, &cancel),
            Err(Error::Cancelled)
        ));
        worker.join().unwrap();
        assert_eq!(source.n.get(), 100);
    });
}

#[test]
fn external_merge_unordered_hot_key_preserves_oracle_and_aborts() {
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let c = Cancel::default();
    let id = SnapshotId {
        source: [96; 16],
        generation: 1,
    };
    let fixtures = plybyte_conformance::fixtures::semantic_games().unwrap();
    let games: Vec<_> = (1..=600)
        .rev()
        .map(|i| {
            let mut g = fixtures[i % fixtures.len()].clone();
            g.header.id = GameId((i * 3) as u64);
            g
        })
        .collect();
    let options = DiskBuildOptions {
        partitions: 1,
        fingerprint_bits: 0,
        singleton_page_entries: 32,
    };
    let limits = BuildLimits {
        max_scratch_bytes: 8 * 1024 * 1024,
        max_partition_records: 32,
    };
    let db = Database::create(scratch.0.join("merge.redb")).unwrap();
    let tx = db.begin_write().unwrap();
    let stats;
    {
        let mut tab = tx.open_table(TABLE).unwrap();
        stats = build_disk_hybrid_external(
            id,
            games.iter().cloned(),
            &scratch.0,
            limits,
            options,
            &c,
            |k, v| {
                assert!(tab.insert(k, v).map_err(io)?.is_none());
                Ok(())
            },
        )
        .unwrap();
    }
    tx.commit().unwrap();
    assert_eq!(stats.scratch.merge_partitions, 1);
    assert!(stats.scratch.merge_passes >= 2);
    assert_eq!(stats.scratch.peak_sort_records, 32);
    assert!(stats.scratch.peak_scratch_bytes <= limits.max_scratch_bytes);
    assert!(stats.scratch.peak_scratch_bytes > stats.scratch.scratch_bytes);
    let src = Mem {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    let queries = plybyte_conformance::fixtures::semantic_queries(&fixtures);
    let expected = queries
        .iter()
        .map(|q| plybyte_conformance::query(&games, q, &c).unwrap())
        .collect::<Vec<_>>();
    // Full oracle checks; exact and partial queries only, metadata-only uses storage fallback.
    {
        let tx = db.begin_read().unwrap();
        let read = Red(tx.open_table(TABLE).unwrap());
        let idx = DiskIndex::open_verified(&read, id, &c).unwrap();
        for (q, rows) in queries.iter().zip(&expected) {
            if q.position.is_none() {
                continue;
            }
            assert_eq!(&idx.query(&src, q, &c).unwrap(), rows);
            assert_eq!(
                idx.aggregate(&src, q, &c).unwrap(),
                plybyte_conformance::aggregate(rows)
            );
            let page = idx
                .page(
                    &src,
                    q,
                    &PageRequest {
                        limit: 25,
                        after: None,
                        exact_total: true,
                    },
                    &c,
                )
                .unwrap();
            assert_eq!(page.rows, rows.iter().take(25).cloned().collect::<Vec<_>>());
            assert_eq!(page.exact_total, Some(rows.len() as u64));
        }
    }
    // Scratch allowance sufficient for original compressed files, insufficient for merge runs.
    let small = BuildLimits {
        max_scratch_bytes: stats.scratch.scratch_bytes,
        ..limits
    };
    let mut manifest = false;
    let result = build_disk_hybrid_external(
        id,
        games.iter().cloned(),
        &scratch.0,
        small,
        options,
        &c,
        |k, _| {
            manifest |= k.starts_with(b"\x00plybyte-p3");
            Ok(())
        },
    );
    assert!(matches!(result, Err(Error::Invalid(_))));
    assert!(!manifest);
    // Cancel after a posting record is emitted by the merge.
    let cancel = Cancel::default();
    let mut manifest = false;
    let mut wrote = false;
    let tx = db.begin_write().unwrap();
    {
        let mut tab = tx
            .open_table(TableDefinition::<&[u8], &[u8]>::new("failed-merge"))
            .unwrap();
        let result = build_disk_hybrid_external(
            id,
            games.iter().cloned(),
            &scratch.0,
            limits,
            options,
            &cancel,
            |k, v| {
                manifest |= k.starts_with(b"\x00plybyte-p3");
                tab.insert(k, v).map_err(io)?;
                if k[0] == 1 || k[0] == 2 {
                    wrote = true;
                    cancel.cancel();
                }
                Ok(())
            },
        );
        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(wrote);
        assert!(!manifest);
    }
    tx.abort().unwrap();
    let tx = db.begin_read().unwrap();
    assert!(tx
        .open_table(TableDefinition::<&[u8], &[u8]>::new("failed-merge"))
        .is_err());
    let read = Red(tx.open_table(TABLE).unwrap());
    DiskIndex::open_verified(&read, id, &c).unwrap();
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
}
