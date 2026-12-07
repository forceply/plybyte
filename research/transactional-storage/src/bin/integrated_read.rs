//! Integration-only wrapper around existing P1, P2 and P3 implementations.
#[path = "integrated/disk.rs"]
mod disk_runner;
#[cfg(all(feature = "sqlite", feature = "lmdb"))]
#[path = "integrated/unified.rs"]
mod unified_runner;
use plybyte_conformance::canonical::read_records;
use plybyte_core::*;
use plybyte_index_lab::{Index, Mode, Source};
use plybyte_sealed_experiment::{create_from_producer, ReadStrategy, Sealed};
use plybyte_transactional_experiments as p1;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufReader, Read},
    path::Path,
    time::Instant,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn hash(path: &Path) -> R<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut b = [0; 65536];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
fn bytes(path: &Path) -> R<u64> {
    if path.is_file() {
        return Ok(path.metadata()?.len());
    }
    let mut total = 0;
    for e in fs::read_dir(path)? {
        total += bytes(&e?.path())?;
    }
    Ok(total)
}
enum Data {
    Packed(Sealed),
    Store(Box<dyn p1::Store>, SnapshotId),
}
impl Source for Data {
    fn id(&self) -> SnapshotId {
        match self {
            Self::Packed(s) => s.id(),
            Self::Store(_, sid) => *sid,
        }
    }
    fn header(&self, id: GameId) -> Result<Header> {
        match self {
            Self::Packed(s) => s.header(id),
            Self::Store(s, _) => {
                let b = s.get(id).map_err(io)?.ok_or(Error::NotFound)?;
                p1::decode_header(&b).map_err(io)
            }
        }
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        match self {
            Self::Packed(s) => s.game(id, c),
            Self::Store(s, _) => {
                let b = s.get(id).map_err(io)?.ok_or(Error::NotFound)?;
                p1::decode(&b).map_err(io)
            }
        }
    }
}
fn prepare(
    engine: &str,
    root: &Path,
    corpus: &Path,
    sid: SnapshotId,
    n: u64,
    c: &Cancel,
) -> R<Data> {
    let path = root.join("data");
    if !root.exists() {
        fs::create_dir(root)?;
        if engine == "packed-buffered" {
            create_from_producer(&path, sid, n, c, |emit| {
                let f = fs::File::open(corpus).map_err(io)?;
                read_records(BufReader::new(f), c, emit).map(|_| ())
            })?;
        } else {
            let mut w = p1::open(engine, &path)?;
            let mut changes = Vec::with_capacity(1000);
            read_records(BufReader::new(fs::File::open(corpus)?), c, |g| {
                changes.push(p1::put(&g).map_err(io)?);
                if changes.len() == 1000 {
                    w.import_fresh(&changes).map_err(io)?;
                    changes.clear();
                }
                Ok(())
            })?;
            if !changes.is_empty() {
                w.import_fresh(&changes)?;
            }
            w.finish_import()?;
            drop(w);
        }
        fs::write(root.join("identity"), format!("{engine}:{sid:?}:{n}"))?;
    }
    if fs::read_to_string(root.join("identity"))? != format!("{engine}:{sid:?}:{n}") {
        return Err("scratch identity mismatch".into());
    }
    if engine == "packed-buffered" {
        Ok(Data::Packed(Sealed::open_with(
            &path,
            ReadStrategy::Buffered,
        )?))
    } else {
        Ok(Data::Store(p1::open_readonly(engine, &path)?.0, sid))
    }
}

fn metadata_page(data: &Data, q: &Query, p: &PageRequest, c: &Cancel) -> R<Page> {
    c.check()?;
    if q.position.is_some() || p.limit == 0 {
        return Err("metadata path requires nonzero page and no position".into());
    }
    let (store, sid) = match data {
        Data::Packed(s) => return Ok(s.query(q, p, c)?),
        Data::Store(store, sid) => (store, *sid),
    };
    fn key(h: &Header, sort: Sort) -> (bool, u64, u64) {
        match sort {
            Sort::Id => (false, 0, h.id.0),
            Sort::YearAscending => (
                h.date.year_opt().is_none(),
                u64::from(h.date.year_opt().unwrap_or_default()),
                h.id.0,
            ),
            Sort::YearDescending => (
                h.date.year_opt().is_none(),
                u64::from(u16::MAX - h.date.year_opt().unwrap_or_default()),
                h.id.0,
            ),
            Sort::WhiteEloDescending => (
                h.white_elo.is_none(),
                u64::from(u16::MAX - h.white_elo.unwrap_or_default()),
                h.id.0,
            ),
        }
    }
    let after = if let Some(cursor) = &p.after {
        if cursor.snapshot != sid {
            return Err(Error::StaleCursor.into());
        }
        let (saved, game): (Query, GameId) =
            serde_json::from_slice(&cursor.opaque).map_err(|_| Error::StaleCursor)?;
        if saved != *q {
            return Err(Error::StaleCursor.into());
        }
        let h = data.header(game)?;
        if !plybyte_conformance::filter(&h, &q.filter) {
            return Err(Error::StaleCursor.into());
        }
        Some(key(&h, q.sort))
    } else {
        None
    };
    let mut selected = std::collections::BTreeMap::new();
    let mut count = 0u64;
    let mut visit = |id, b: &[u8]| -> p1::Result<()> {
        c.check()?;
        let h = p1::decode_header(b)?;
        if h.id != id {
            return Err("physical key differs".into());
        }
        if plybyte_conformance::filter(&h, &q.filter) {
            count += 1;
            let k = key(&h, q.sort);
            if after.is_none_or(|a| k > a) {
                selected.insert(k, h);
                if selected.len() > p.limit as usize + 1 {
                    selected.pop_last();
                }
            }
        }
        Ok(())
    };
    if let Some(ids) = p1::metadata_index::candidates(store.as_ref(), &q.filter)? {
        for id in ids {
            let b = store.get(id)?.ok_or("stale metadata index")?;
            visit(id, &b)?;
        }
    } else {
        store.scan(&mut visit)?;
    }
    let more = selected.len() > p.limit as usize;
    if more {
        selected.pop_last();
    }
    let next = if more {
        Some(Cursor {
            snapshot: sid,
            opaque: serde_json::to_vec(&(q, selected.last_key_value().unwrap().1.id))?,
        })
    } else {
        None
    };
    Ok(Page {
        rows: selected
            .into_values()
            .map(|header| Row {
                header,
                hits: vec![],
            })
            .collect(),
        next,
        exact_total: p.exact_total.then_some(count),
    })
}
fn query_page(
    data: &Data,
    index: Option<&Index>,
    q: &Query,
    p: &PageRequest,
    c: &Cancel,
) -> R<Page> {
    match index {
        Some(ix) => Ok(ix.page(data, q, p, c)?),
        None => metadata_page(data, q, p, c),
    }
}
fn all_rows(data: &Data, index: Option<&Index>, q: &Query, n: u64, c: &Cancel) -> R<Vec<Row>> {
    if let Some(ix) = index {
        return Ok(ix.query(data, q, c)?);
    }
    let p = query_page(
        data,
        None,
        q,
        &PageRequest {
            limit: u32::try_from(n.max(1))?,
            after: None,
            exact_total: true,
        },
        c,
    )?;
    if p.next.is_some() || p.exact_total != Some(p.rows.len() as u64) {
        return Err("full metadata count mismatch".into());
    }
    Ok(p.rows)
}
fn full(source: &Data, index: Option<&Index>, q: &Query, n: u64, c: &Cancel) -> R<Value> {
    let rows = all_rows(source, index, q, n, c)?;
    let total = rows.len();
    let opening = if q.position.is_some() {
        Some(
            index
                .ok_or("index required")?
                .aggregate(source, q, c)?
                .into_iter()
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    Ok(json!({"rows":rows,"opening":opening,"exact_total":total}))
}
fn main() -> R<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["native-version"] {
        let v = heed::lmdb_version();
        println!("{}.{}.{}", v.major, v.minor, v.patch);
        return Ok(());
    }

    if args.first().is_some_and(|s| s == "seal-control") {
        if args.len() != 5 {
            return Err("seal-control corpus count sha root".into());
        }
        let corpus = Path::new(&args[1]);
        let count: u64 = args[2].parse()?;
        if hash(corpus)? != args[3] {
            return Err("control input mismatch".into());
        }
        let root = Path::new(&args[4]);
        let c = Cancel::default();
        let sid = SnapshotId {
            source: [42; 16],
            generation: 1,
        };
        create_from_producer(root, sid, count, &c, |emit| {
            let n = read_records(
                BufReader::new(fs::File::open(corpus).map_err(io)?),
                &c,
                emit,
            )?;
            if n != count {
                return Err(Error::Corrupt("control record count mismatch".into()));
            }
            Ok(())
        })?;
        return Ok(());
    }
    if args.len() != 10 {
        return Err(
            "engine index corpus plan case metric corpus_sha plan_sha scratch threads".into(),
        );
    }
    let (
        engine,
        index_mode,
        corpus,
        plan_path,
        case_id,
        metric,
        corpus_sha,
        plan_sha,
        scratch,
        threads,
    ) = (
        &args[0],
        &args[1],
        Path::new(&args[2]),
        Path::new(&args[3]),
        &args[4],
        &args[5],
        &args[6],
        &args[7],
        Path::new(&args[8]),
        &args[9],
    );
    if threads != "1" {
        return Err("only single-threaded comparison supported".into());
    }
    if hash(corpus)? != *corpus_sha || hash(plan_path)? != *plan_sha {
        return Err("input identity mismatch".into());
    }
    let plan: Value = serde_json::from_reader(fs::File::open(plan_path)?)?;
    if plan["canonical_sha256"] != *corpus_sha {
        return Err("plan corpus mismatch".into());
    }
    let case = plan["cases"]
        .as_array()
        .ok_or("cases")?
        .iter()
        .find(|v| v["id"] == *case_id)
        .ok_or("case")?;
    let n = plan["record_count"].as_u64().ok_or("count")?;
    let c = Cancel::default();
    let mut source = [0u8; 16];
    for (i, b) in source.iter_mut().enumerate() {
        *b = u8::from_str_radix(&corpus_sha[2 * i..2 * i + 2], 16)?;
    }
    let sid = SnapshotId {
        source,
        generation: 1,
    };
    #[cfg(all(feature = "sqlite", feature = "lmdb"))]
    if matches!(
        index_mode.as_str(),
        "unified-disk" | "unified-disk-baseline"
    ) {
        return unified_runner::run(
            engine, index_mode, scratch, corpus, sid, n, &c, case, metric, corpus_sha, plan_sha,
        );
    }
    let prep = Instant::now();
    let data = prepare(engine, scratch, corpus, sid, n, &c)?;
    let prepare_ns = ns(prep);
    if index_mode.starts_with("disk-") {
        return disk_runner::run(
            &data, scratch, index_mode, case, metric, corpus_sha, plan_sha, n, prepare_ns, &c,
        );
    }
    let index_start = Instant::now();
    let index = match index_mode.as_str() {
        "none" => None,
        "adaptive" | "adaptive-meta" | "sparse-sorted" | "hybrid" | "hybrid-spill" => {
            let mut games = Vec::new();
            // Index construction reads the actual stored games, not an oracle copy.
            for id in 1..=n {
                games.push(data.game(GameId(id), &c)?);
            }
            let mode = match index_mode.as_str() {
                "adaptive" => Mode::Adaptive,
                "adaptive-meta" => Mode::AdaptiveMeta,
                "sparse-sorted" => Mode::SparseSorted,
                _ => Mode::Hybrid,
            };
            if index_mode == "hybrid-spill" {
                let limits = plybyte_index_lab::BuildLimits {
                    max_scratch_bytes: 1024 * 1024 * 1024,
                    max_partition_records: 1_000_000,
                };
                Some(Index::build_partitioned(sid, games, mode, scratch, limits, &c)?.0)
            } else {
                Some(Index::build(sid, games, mode, &c)?)
            }
        }
        _ => return Err("unknown index mode".into()),
    };
    let index_build_ns = ns(index_start);
    let ids: Vec<GameId> = if case["kind"] == "retrieval" {
        serde_json::from_value(case["ids"].clone())?
    } else {
        vec![]
    };
    let q: Option<Query> = if case["kind"] == "query" {
        Some(serde_json::from_value(case["query"].clone())?)
    } else {
        None
    };
    let mut deep = None;
    if metric == "deep-page" {
        let q = q.as_ref().ok_or("query")?;
        let offset = case["deep_offset"].as_u64().ok_or("deep offset")?;
        if offset % 50 != 0 {
            return Err("unaligned deep offset".into());
        }
        for _ in 0..offset / 50 {
            let page = query_page(
                &data,
                index.as_ref(),
                q,
                &PageRequest {
                    limit: 50,
                    after: deep,
                    exact_total: false,
                },
                &c,
            )?;
            deep = Some(page.next.ok_or("missing continuation")?);
        }
    }
    // Time actual typed output construction, not JSON conversion or digest.
    enum Output {
        Headers(Vec<Header>),
        Games(Vec<Game>),
        Page(Page),
        Full(Vec<Row>, Option<Vec<(Option<MoveWord>, OpeningStats)>>),
        Aggregate(Vec<(Option<MoveWord>, OpeningStats)>),
    }
    impl Output {
        fn value(self, total: bool) -> Value {
            match self {
                Self::Headers(v) => json!(v),
                Self::Games(v) => json!(v),
                Self::Page(p) => {
                    if total {
                        json!({"rows":p.rows,"has_next":p.next.is_some(),"exact_total":p.exact_total})
                    } else {
                        json!({"rows":p.rows,"has_next":p.next.is_some()})
                    }
                }
                Self::Full(rows, opening) => {
                    json!({"exact_total":rows.len(),"rows":rows,"opening":opening})
                }
                Self::Aggregate(v) => json!(v),
            }
        }
    }
    let operation = || -> R<Output> {
        if metric == "retrieval" {
            if case_id == "header-random" {
                return Ok(Output::Headers(
                    ids.iter()
                        .map(|&id| data.header(id))
                        .collect::<Result<_>>()?,
                ));
            }
            return Ok(Output::Games(
                ids.iter()
                    .map(|&id| data.game(id, &c))
                    .collect::<Result<_>>()?,
            ));
        }
        let q = q.as_ref().ok_or("query")?;
        match metric.as_str() {
            "first-page" | "first-page-total" | "deep-page" => Ok(Output::Page(query_page(
                &data,
                index.as_ref(),
                q,
                &PageRequest {
                    limit: 50,
                    after: deep.clone(),
                    exact_total: metric == "first-page-total",
                },
                &c,
            )?)),
            "aggregate" => Ok(Output::Aggregate(
                index
                    .as_ref()
                    .ok_or("index required")?
                    .aggregate(&data, q, &c)?
                    .into_iter()
                    .collect(),
            )),
            "full-query" => Ok(Output::Full(
                all_rows(&data, index.as_ref(), q, n, &c)?,
                if q.position.is_some() {
                    Some(
                        index
                            .as_ref()
                            .ok_or("index required")?
                            .aggregate(&data, q, &c)?
                            .into_iter()
                            .collect(),
                    )
                } else {
                    None
                },
            )),
            _ => Err("unknown metric".into()),
        }
    };
    let warm = operation()?.value(metric == "first-page-total");
    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let t = Instant::now();
        let actual = std::hint::black_box(operation()?);
        samples.push(ns(t));
        if actual.value(metric == "first-page-total") != warm {
            return Err("timed result changed".into());
        }
    }
    let result = if let Some(q) = q.as_ref() {
        full(&data, index.as_ref(), q, n, &c)?
    } else {
        warm.clone()
    };
    let index_metrics=index.as_ref().map(|i|json!({"key_payload_bytes":i.key_payload_bytes(),"posting_payload_bytes":i.posting_payload_bytes(),"aggregate_payload_bytes":i.aggregate_payload_bytes(),"metadata_payload_bytes":i.metadata_payload_bytes(),"reach_payload_bytes":i.reach_payload_bytes()}));
    println!(
        "{}",
        json!({"samples_ns":samples,"result":result,"timed_result":warm,"identity":{"corpus_sha256":corpus_sha,"plan_sha256":plan_sha,"case_id":case_id,"metric":metric},"resources":{"prepare_open_ns":prepare_ns,"index_build_ns":index_build_ns,"scratch_bytes":bytes(scratch)?,"index_payload":index_metrics,"storage":engine,"index":index_mode,"read_only_mode":if engine.starts_with("redb"){"read-transactions-only"}else{"native-or-sealed"}}})
    );
    Ok(())
}
