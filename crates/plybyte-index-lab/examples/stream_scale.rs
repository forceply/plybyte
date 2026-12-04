#![recursion_limit = "256"]
//! Streaming construction and bounded oracle verification on large, immutable inputs.
use heed::{types::Bytes, Database, EnvFlags, EnvOpenOptions};
use plybyte_core::*;
use plybyte_index_lab::{disk::*, disk_readers::Lmdb, BuildLimits, Source};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::Instant,
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Stats = BTreeMap<Option<MoveWord>, OpeningStats>;
fn failure(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
struct Scratch(PathBuf);
impl Scratch {
    fn new(root: &Path) -> Any<Self> {
        Ok(Self(plybyte_index_lab::create_scratch_dir(
            root,
            "p3-stream",
        )?))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Clone, Copy)]
enum Format {
    PgnZstdPrefix,
    Jsonl,
}
struct Input {
    path: PathBuf,
    format: Format,
    expected: u64,
}
impl Input {
    fn visit(&self, c: &Cancel, mut visit: impl FnMut(Game) -> Result<()>) -> Result<u64> {
        let mut count = 0u64;
        let mut accept = |g| {
            c.check()?;
            if count >= self.expected {
                return Err(Error::Invalid("too many games".into()));
            }
            visit(g)?;
            count += 1;
            Ok(())
        };
        match self.format {
            Format::Jsonl => {
                let f = BufReader::new(fs::File::open(&self.path).map_err(failure)?);
                for line in f.lines() {
                    let line = line.map_err(failure)?;
                    accept(serde_json::from_str(&line).map_err(failure)?)?;
                }
            }
            Format::PgnZstdPrefix => {
                let mut child = Command::new("zstd")
                    .arg("-dc")
                    .arg(&self.path)
                    .stdout(Stdio::piped())
                    .spawn()
                    .map_err(failure)?;
                let mut f = BufReader::new(
                    child
                        .stdout
                        .take()
                        .ok_or_else(|| failure("missing decoder stdout"))?,
                );
                let mut n = 0u64;
                let parsed = plybyte_core::pgn::read_pgn(&mut f, c, |g| {
                    accept(g)?;
                    n += 1;
                    if n == self.expected {
                        return Err(Error::Unsupported("prefix complete"));
                    }
                    Ok(())
                });
                let result = match parsed {
                    Err(Error::Unsupported("prefix complete")) => io::copy(&mut f, &mut io::sink())
                        .map(|_| ())
                        .map_err(failure),
                    Err(e) => Err(e),
                    Ok(_) => Ok(()),
                };
                drop(f);
                if result.is_err() {
                    let _ = child.kill();
                }
                let status = child.wait().map_err(failure)?;
                result?;
                if !status.success() {
                    return Err(failure("zstd decoding failed"));
                }
            }
        }
        if count != self.expected {
            return Err(Error::Invalid(format!(
                "expected {} games, read {count}",
                self.expected
            )));
        }
        Ok(count)
    }
}
fn file_hash(path: &Path) -> Any<[u8; 32]> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
struct SampleSource {
    id: SnapshotId,
    games: BTreeMap<GameId, Game>,
    jsonl: Option<(PathBuf, Vec<u64>)>,
}
impl Source for SampleSource {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        if let Some(g) = self.games.get(&id) {
            return Ok(g.clone());
        }
        let Some((path, offsets)) = &self.jsonl else {
            return Err(Error::NotFound);
        };
        let at = *offsets
            .get(usize::try_from(id.0.checked_sub(1).ok_or(Error::NotFound)?).map_err(failure)?)
            .ok_or(Error::NotFound)?;
        let mut f = BufReader::new(fs::File::open(path).map_err(failure)?);
        f.seek(SeekFrom::Start(at)).map_err(failure)?;
        let mut line = String::new();
        f.read_line(&mut line).map_err(failure)?;
        let g: Game = serde_json::from_str(&line).map_err(failure)?;
        if g.header.id != id {
            return Err(Error::Conflict);
        }
        Ok(g)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        Ok(self.game(id, &Cancel::default())?.header)
    }
}
// Length-delimited canonical occurrence stream: stable ID, hit count, and every
// hit's game ID, absolute ply, variation path, and optional next move.
fn occurrence_digest(d: &mut Sha256, id: GameId, hits: &[Hit]) {
    d.update(id.0.to_le_bytes());
    d.update((hits.len() as u64).to_le_bytes());
    for h in hits {
        d.update(h.game.0.to_le_bytes());
        d.update(h.ply.to_le_bytes());
        d.update((h.variation.len() as u64).to_le_bytes());
        for &v in &h.variation {
            d.update(v.to_le_bytes());
        }
        d.update(h.next.map_or(0u32, |n| u32::from(n) + 1).to_le_bytes());
    }
}
struct Oracle {
    query: Query,
    count: u64,
    stats: Stats,
    first: Vec<Row>,
    occurrences: Sha256,
}
impl Oracle {
    fn new(query: Query) -> Self {
        Self {
            query,
            count: 0,
            stats: Stats::new(),
            first: vec![],
            occurrences: Sha256::new(),
        }
    }
    fn observe(&mut self, g: &Game, src: &mut SampleSource, c: &Cancel) -> Result<()> {
        let rows = plybyte_conformance::query(std::slice::from_ref(g), &self.query, c)?;
        for row in &rows {
            self.count += 1;
            occurrence_digest(&mut self.occurrences, row.header.id, &row.hits);
            if self.first.len() < 50 {
                self.first.push(row.clone());
                src.games.entry(g.header.id).or_insert_with(|| g.clone());
            }
        }
        for (k, v) in plybyte_conformance::aggregate(&rows) {
            let s = self.stats.entry(k).or_default();
            s.count += v.count;
            s.white_wins += v.white_wins;
            s.black_wins += v.black_wins;
            s.draws += v.draws;
            s.unfinished += v.unfinished;
            s.unknown += v.unknown;
            s.rating_count += v.rating_count;
            s.rating_sum += v.rating_sum;
        }
        Ok(())
    }
}
fn queries() -> Result<Vec<Query>> {
    let mut b = Start::Standard.board()?;
    // Canonical legal move chosen by UCI notation rather than another chess implementation.
    let m = b
        .legal_moves()
        .into_iter()
        .find(|m| m.to_string() == "e2e4");
    let e4 = if let Some(m) = m {
        b.play(m).map_err(failure)?;
        Start::Board96(b.to_board96().map_err(failure)?.to_vec())
    } else {
        return Err(Error::Invalid("missing e2e4".into()));
    };
    let q = |start, filter, scope, occurrences| Query {
        filter,
        position: Some(PositionQuery {
            position: Position::Exact(start),
            scope,
            occurrences,
        }),
        sort: Sort::Id,
    };
    Ok(vec![
        q(
            Start::Standard,
            Filter::All,
            Scope::AllVariations,
            Occurrences::All,
        ),
        q(
            Start::Standard,
            Filter::Result(GameResult::Draw),
            Scope::AllVariations,
            Occurrences::All,
        ),
        q(
            Start::Standard,
            Filter::All,
            Scope::Mainline,
            Occurrences::FirstPerGame,
        ),
        q(
            e4.clone(),
            Filter::All,
            Scope::AllVariations,
            Occurrences::All,
        ),
        q(
            e4,
            Filter::And(vec![
                Filter::Year {
                    min: 2015,
                    max: 2025,
                },
                Filter::EloBoth {
                    min: 2200,
                    max: 2800,
                },
                Filter::Result(GameResult::Draw),
            ]),
            Scope::Mainline,
            Occurrences::FirstPerGame,
        ),
    ])
}
fn build(
    input: &Input,
    scratch: &Path,
    id: SnapshotId,
    limits: BuildLimits,
    options: HotBuildOptions,
    c: &Cancel,
    write: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    std::thread::scope(|scope| {
        let (send, receive) = mpsc::sync_channel(16);
        let reader = scope.spawn(move || {
            let outcome = input.visit(c, |g| send.send(Ok(g)).map_err(failure));
            if let Err(e) = outcome {
                send.send(Err(e)).map_err(failure)?;
            }
            Ok::<(), Error>(())
        });
        let result = build_disk_hybrid_streamed(id, receive, scratch, limits, options, c, write);
        let reader_result = reader
            .join()
            .map_err(|_| failure("input reader panicked"))?;
        let stats = result?;
        reader_result?;
        Ok(stats)
    })
}
fn verify(
    idx: &DiskIndex<'_, impl DiskRead>,
    src: &SampleSource,
    oracles: &[Oracle],
    c: &Cancel,
) -> Any<serde_json::Value> {
    let mut workloads = vec![];
    for o in oracles {
        let request = PageRequest {
            limit: 25,
            after: None,
            exact_total: true,
        };
        let page = idx.page(src, &o.query, &request, c)?;
        assert_eq!(
            page.rows,
            o.first.iter().take(25).cloned().collect::<Vec<_>>()
        );
        assert_eq!(page.exact_total, Some(o.count));
        assert_eq!(page.next.is_some(), o.count > 25);
        if o.count > 25 {
            let p = idx.page(
                src,
                &o.query,
                &PageRequest {
                    after: page.next.clone(),
                    ..request.clone()
                },
                c,
            )?;
            assert_eq!(p.rows, o.first.iter().skip(25).cloned().collect::<Vec<_>>());
            assert_eq!(p.exact_total, Some(o.count));
        }
        assert_eq!(idx.aggregate(src, &o.query, c)?, o.stats);
        let t = Instant::now();
        let mut actual = Sha256::new();
        let streamed_count = idx.visit_exact_hits(src, &o.query, c, |id, hits| {
            occurrence_digest(&mut actual, id, hits);
            Ok(())
        })?;
        let stream_verify_ns = t.elapsed().as_nanos() as u64;
        let expected_occurrences = o.occurrences.clone().finalize();
        assert_eq!(streamed_count, o.count);
        assert_eq!(actual.finalize(), expected_occurrences);
        let mut page_ns = vec![];
        let mut aggregate_ns = vec![];
        let mut baseline_aggregate_ns = vec![];
        for iteration in 0..30 {
            let t = Instant::now();
            let got = idx.page(src, &o.query, &request, c)?;
            page_ns.push(t.elapsed().as_nanos() as u64);
            assert_eq!(got, page);
            // Alternating warm samples on the identical native index.
            for optimized in [iteration % 2 == 0, iteration % 2 != 0] {
                let t = Instant::now();
                let got = if optimized {
                    idx.aggregate(src, &o.query, c)?
                } else {
                    idx.aggregate_baseline(src, &o.query, c)?
                };
                let elapsed = t.elapsed().as_nanos() as u64;
                assert_eq!(got, o.stats);
                if optimized {
                    aggregate_ns.push(elapsed);
                } else {
                    baseline_aggregate_ns.push(elapsed);
                }
            }
        }
        let digest = Sha256::digest(serde_json::to_vec(&(
            o.count,
            &o.first,
            o.stats.iter().collect::<Vec<_>>(),
        ))?);
        workloads.push(serde_json::json!({"query":o.query,"count":o.count,"verified_sample_rows":o.first.len(),"oracle_digest":hex(&digest),"occurrence_digest":hex(&expected_occurrences),"streamed_occurrence_groups":streamed_count,"stream_verify_ns":stream_verify_ns,"page_ns":page_ns,"aggregate_ns":aggregate_ns,"baseline_aggregate_ns":baseline_aggregate_ns}));
    }
    Ok(serde_json::json!(workloads))
}
fn run(
    input: Input,
    root: &Path,
    limits: BuildLimits,
    map_size: usize,
    partitions: usize,
) -> Any<serde_json::Value> {
    let hash = file_hash(&input.path)?;
    let mut digest = Sha256::new();
    digest.update(hash);
    digest.update(input.expected.to_le_bytes());
    let id = SnapshotId {
        source: digest.finalize()[..16].try_into().unwrap(),
        generation: 1,
    };
    let c = Cancel::default();
    let t = Instant::now();
    let mut src = SampleSource {
        id,
        games: BTreeMap::new(),
        jsonl: None,
    };
    let mut qs = queries()?;
    if matches!(input.format, Format::Jsonl) {
        let mut file = BufReader::new(fs::File::open(&input.path)?);
        let mut offsets = Vec::with_capacity(input.expected as usize);
        let mut line = String::new();
        let mut at = 0u64;
        loop {
            line.clear();
            let n = file.read_line(&mut line)?;
            if n == 0 {
                break;
            }
            if offsets.is_empty() {
                let g: Game = serde_json::from_str(&line)?;
                let mut b = g.start.board()?;
                for node in g.line.moves.iter().take(32) {
                    b.play(gigachess::Move::from_word(node.word))
                        .map_err(failure)?;
                }
                qs.push(Query {
                    filter: Filter::All,
                    position: Some(PositionQuery {
                        position: Position::Exact(Start::Board96(
                            b.to_board96().map_err(failure)?.to_vec(),
                        )),
                        scope: Scope::Mainline,
                        occurrences: Occurrences::All,
                    }),
                    sort: Sort::Id,
                });
            }
            offsets.push(at);
            at += n as u64;
        }
        assert_eq!(offsets.len() as u64, input.expected);
        src.jsonl = Some((input.path.clone(), offsets));
    }
    let mut oracles = qs.into_iter().map(Oracle::new).collect::<Vec<_>>();
    let mut prior = None;
    let mut mainline = 0u64;
    input.visit(&c, |g| {
        if prior.is_some_and(|p| p >= g.header.id) {
            return Err(Error::Invalid("unordered input".into()));
        }
        if src.jsonl.is_some() && g.header.id.0 != prior.map_or(1, |p: GameId| p.0 + 1) {
            return Err(Error::Invalid(
                "JSONL fallback requires dense ascending IDs".into(),
            ));
        }
        prior = Some(g.header.id);
        mainline += g.line.moves.len() as u64;
        for o in &mut oracles {
            o.observe(&g, &mut src, &c)?;
        }
        Ok(())
    })?;
    let oracle_ns = t.elapsed().as_nanos() as u64;
    let scratch = Scratch::new(root)?;
    let path = scratch.0.join("lmdb");
    fs::create_dir(&path)?;
    let t = Instant::now();
    // SAFETY: exclusively owned fresh directory; no concurrent mapping or external writer.
    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(map_size)
            .max_dbs(1)
            .open(&path)?
    };
    let mut tx = env.write_txn()?;
    let table: Database<Bytes, Bytes> = env.create_database(&mut tx, None)?;
    let stats = build(
        &input,
        &scratch.0,
        id,
        limits,
        HotBuildOptions {
            disk: DiskBuildOptions {
                partitions,
                fingerprint_bits: std::env::var("PLYBYTE_FINGERPRINT_BITS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(48),
                singleton_page_entries: std::env::var("PLYBYTE_SINGLETON_PAGE")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(768),
            },
            starts: standard_opening_hot_starts()?,
        },
        &c,
        |k, v| table.put(&mut tx, k, v).map_err(failure),
    )?;
    // Do not commit if a source file changed between the oracle and the build.
    if file_hash(&input.path)? != hash {
        return Err(Error::Conflict.into());
    }
    tx.commit()?;
    env.force_sync()?;
    env.prepare_for_closing().wait();
    let build_ns = t.elapsed().as_nanos() as u64;
    let file_bytes = fs::metadata(path.join("data.mdb"))?.len();
    // SAFETY: same sealed private directory, all earlier handles closed.
    let env = unsafe {
        EnvOpenOptions::new()
            .flags(EnvFlags::READ_ONLY)
            .open(&path)?
    };
    let tx = env.read_txn()?;
    let table = env.open_database(&tx, None)?.ok_or("missing table")?;
    let adapter = Lmdb { table, tx: &tx };
    let t = Instant::now();
    let idx = DiskIndex::open_verified(&adapter, id, &c)?;
    let open_verified_ns = t.elapsed().as_nanos() as u64;
    let workloads = verify(&idx, &src, &oracles, &c)?;
    let page_stats = env.stat();
    let v = heed::lmdb_version();
    let native_version = format!("{}.{}.{}", v.major, v.minor, v.patch);
    drop(tx);
    env.prepare_for_closing().wait();
    assert_eq!(
        stats.frequency_positions.iter().flatten().sum::<u64>(),
        stats.positions
    );
    assert!(stats.frequency_positions.iter().map(|p| p[0]).sum::<u64>() >= stats.singletons);
    assert_eq!(
        stats.record_key_bytes.iter().sum::<u64>() + stats.record_value_bytes.iter().sum::<u64>(),
        stats.kv_bytes
    );
    Ok(
        serde_json::json!({"games":input.expected,"input_sha256":hex(&hash),"input_format":match input.format{Format::Jsonl=>"canonical-jsonl",Format::PgnZstdPrefix=>"annotated-pgn-zstd-prefix"},"mainline_plies":mainline,"oracle_ns":oracle_ns,"build_ns":build_ns,"open_verified_ns":open_verified_ns,"file_bytes":file_bytes,"positions":stats.positions,"singletons":stats.singletons,"frequency_bands":["1","2-4","5-16","17-127","128-1023","1024+"],"material_phase_bands":["18+","7-17","0-6"],"frequency_positions":stats.frequency_positions,"frequency_occurrences":stats.frequency_occurrences,"occurrences":stats.frequency_occurrences.iter().flatten().sum::<u64>(),"record_key_bytes":stats.record_key_bytes,"record_value_bytes":stats.record_value_bytes,"logical_page_slack_and_structural_bytes":file_bytes.saturating_sub(stats.kv_bytes),"fingerprint_bits":std::env::var("PLYBYTE_FINGERPRINT_BITS").unwrap_or("48".into()),"singleton_page_entries":std::env::var("PLYBYTE_SINGLETON_PAGE").unwrap_or("768".into()),"native_version":native_version,"page_size":page_stats.page_size,"branch_pages":page_stats.branch_pages,"leaf_pages":page_stats.leaf_pages,"overflow_pages":page_stats.overflow_pages,"logical_kv_bytes":stats.kv_bytes,"scratch_bytes":stats.scratch.scratch_bytes,"peak_scratch_bytes":stats.scratch.peak_scratch_bytes,"largest_partition":stats.scratch.max_partition_records,"merge_partitions":stats.scratch.merge_partitions,"merge_runs":stats.scratch.merge_runs,"peak_sort_records":stats.scratch.peak_sort_records,"streamed_hot_hits":stats.streamed_hot_hits,"peak_hot_buffer_hits":stats.peak_hot_buffer_hits,"retained_game_bodies":src.games.len(),"fallback_offset_bytes":src.jsonl.as_ref().map_or(0,|(_,v)|v.len()*8),"input_queue_capacity":16,"workloads":workloads,"qualification":"exact counts, aggregates and every matching occurrence group against independent oracle; first two pages verify complete headers; source retains sampled game bodies and a JSONL offset fallback for exact collision replay; not a production game store; includes input parse and input rehash in build time"}),
    )
}
fn main() -> Any<()> {
    let mut a = std::env::args().skip(1);
    let format = match a.next().as_deref() {
        Some("pgn-zstd-prefix") => Format::PgnZstdPrefix,
        Some("jsonl") => Format::Jsonl,
        _ => return Err("format: pgn-zstd-prefix or jsonl".into()),
    };
    let input = Input {
        path: a.next().ok_or("input file")?.into(),
        format,
        expected: a.next().ok_or("game count")?.parse()?,
    };
    let root = PathBuf::from(a.next().ok_or("scratch root")?);
    let scratch_mib: u64 = a.next().ok_or("scratch MiB")?.parse()?;
    let map_mib: usize = a.next().ok_or("LMDB map MiB")?.parse()?;
    let partitions: usize = a.next().ok_or("partitions")?.parse()?;
    let chunk: usize = a.next().ok_or("sort chunk")?.parse()?;
    if a.next().is_some() || input.expected == 0 || input.expected > 3_410_497 {
        return Err("invalid arguments".into());
    }
    let result = run(
        input,
        &root,
        BuildLimits {
            max_scratch_bytes: scratch_mib
                .checked_mul(1024 * 1024)
                .ok_or("scratch overflow")?,
            max_partition_records: chunk,
        },
        map_mib.checked_mul(1024 * 1024).ok_or("map overflow")?,
        partitions,
    )?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
#[test]
fn streamed_input_error_precedes_manifest() {
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let c = Cancel::default();
    let id = SnapshotId {
        source: [42; 16],
        generation: 1,
    };
    let mut manifest = false;
    let g = plybyte_conformance::sample_game();
    let result = build_disk_hybrid_streamed(
        id,
        [Ok(g), Err(Error::Invalid("source error".into()))],
        &scratch.0,
        BuildLimits {
            max_scratch_bytes: 1024 * 1024,
            max_partition_records: 1,
        },
        HotBuildOptions {
            disk: DiskBuildOptions::default(),
            starts: standard_opening_hot_starts().unwrap(),
        },
        &c,
        |k, _| {
            manifest |= k.starts_with(b"\x00plybyte-p3");
            Ok(())
        },
    );
    assert!(matches!(result,Err(Error::Invalid(ref s)) if s=="source error"));
    assert!(!manifest);
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);
}
#[test]
fn bounded_streamed_jsonl_and_oracle() {
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let file = scratch.0.join("games.jsonl");
    let mut f = fs::File::create(&file).unwrap();
    use std::io::Write;
    let fixtures = plybyte_conformance::fixtures::semantic_games().unwrap();
    for n in 0..300 {
        let mut g = fixtures[n % fixtures.len()].clone();
        g.header.id = GameId((n + 1) as u64);
        serde_json::to_writer(&mut f, &g).unwrap();
        writeln!(f).unwrap();
    }
    drop(f);
    let out = run(
        Input {
            path: file,
            format: Format::Jsonl,
            expected: 300,
        },
        &scratch.0,
        BuildLimits {
            max_scratch_bytes: 8 * 1024 * 1024,
            max_partition_records: 32,
        },
        32 * 1024 * 1024,
        4,
    )
    .unwrap();
    assert_eq!(out["games"], 300);
    assert!(out["retained_game_bodies"].as_u64().unwrap() <= 200);
}

#[test]
fn concurrent_scratch_creation_never_collides() {
    let parent = Scratch::new(&std::env::temp_dir()).unwrap();
    let root = &parent.0;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..32)
            .map(|_| scope.spawn(move || Scratch::new(root).unwrap()))
            .collect();
        let dirs: Vec<_> = handles.into_iter().map(|t| t.join().unwrap()).collect();
        let unique: std::collections::BTreeSet<_> = dirs.iter().map(|d| &d.0).collect();
        assert_eq!(unique.len(), 32);
        assert_eq!(fs::read_dir(root).unwrap().count(), 32);
    });
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}
