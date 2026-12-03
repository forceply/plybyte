//! P0 integrated protocol v1 adapter: identical owned memory storage for all index arms.
use plybyte_conformance::canonical::read_records;
use plybyte_core::*;
use plybyte_index_lab::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    hint::black_box,
    io::{BufReader, Read},
    time::Instant,
};

type AnyResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Memory {
    id: SnapshotId,
    games: Vec<Game>,
}
impl Memory {
    fn get(&self, id: GameId) -> Result<&Game> {
        self.games
            .binary_search_by_key(&id, |g| g.header.id)
            .map(|i| &self.games[i])
            .map_err(|_| Error::NotFound)
    }
}
impl Source for Memory {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        Ok(self.get(id)?.clone())
    }
    fn header(&self, id: GameId) -> Result<Header> {
        Ok(self.get(id)?.header.clone())
    }
}
fn hash(path: &str) -> AnyResult<[u8; 32]> {
    let mut f = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    Ok(digest.finalize().into())
}
fn hex(hash: &[u8]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}
type FullResult = (Vec<Row>, Option<Vec<(Option<MoveWord>, OpeningStats)>>);
fn full(idx: &Index, src: &Memory, q: &Query, c: &Cancel) -> Result<FullResult> {
    let rows = idx.query(src, q, c)?;
    let opening = if q.position.is_some() {
        Some(idx.aggregate(src, q, c)?.into_iter().collect())
    } else {
        None
    };
    Ok((rows, opening))
}
fn full_value(result: FullResult) -> Value {
    json!({"exact_total":result.0.len(),"rows":result.0,"opening":result.1})
}
fn timed<T>(mut run: impl FnMut() -> Result<T>) -> Result<(Vec<u64>, T)> {
    let _ = black_box(run()?);
    let mut samples = Vec::with_capacity(30);
    let mut last = None;
    for _ in 0..30 {
        let t = Instant::now();
        let v = black_box(run()?);
        samples.push(t.elapsed().as_nanos() as u64);
        last = Some(v);
    }
    Ok((samples, last.unwrap()))
}
fn run() -> AnyResult<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--emit-fixture"] {
        let out = std::io::stdout().lock();
        let mut out = std::io::BufWriter::new(out);
        for game in plybyte_conformance::fixtures::semantic_games()? {
            plybyte_conformance::canonical::write_record(&mut out, &game)?;
        }
        std::io::Write::flush(&mut out)?;
        return Ok(());
    }
    if args.len() != 7 {
        return Err("usage: MODE CORPUS PLAN CASE METRIC CORPUS_SHA256 PLAN_SHA256".into());
    }
    let [mode, corpus, plan, case_id, metric, corpus_sha, plan_sha] = args.as_slice() else {
        unreachable!()
    };
    let mode = match mode.as_str() {
        "Adaptive" => Mode::Adaptive,
        "AdaptiveMeta" => Mode::AdaptiveMeta,
        "Hybrid" => Mode::Hybrid,
        "SparseSorted" => Mode::SparseSorted,
        _ => return Err("unsupported index mode".into()),
    };
    let ch = hash(corpus)?;
    let ph = hash(plan)?;
    if hex(&ch) != *corpus_sha || hex(&ph) != *plan_sha {
        return Err("corpus or plan digest mismatch".into());
    }
    let plan: Value = serde_json::from_reader(BufReader::new(File::open(plan)?))?;
    if plan["version"] != 1 || plan["canonical_sha256"] != *corpus_sha {
        return Err("plan identity".into());
    }
    let case = plan["cases"]
        .as_array()
        .ok_or("missing cases")?
        .iter()
        .find(|v| v["id"] == *case_id)
        .ok_or("unknown case")?;
    let c = Cancel::default();
    let mut games = Vec::new();
    read_records(BufReader::new(File::open(corpus)?), &c, |g| {
        games.push(g);
        Ok(())
    })?;
    if plan["record_count"].as_u64() != Some(games.len() as u64) {
        return Err("record count".into());
    }
    let src = Memory {
        id: SnapshotId {
            source: ch[..16].try_into().unwrap(),
            generation: 1,
        },
        games,
    };
    let t = Instant::now();
    let idx = Index::build(src.id(), src.games.iter().cloned(), mode, &c)?;
    let build_ns = t.elapsed().as_nanos() as u64;
    let (samples, result, timed_result) = if case["kind"] == "retrieval" {
        if metric != "retrieval" {
            return Err("metric mismatch".into());
        }
        let ids: Vec<GameId> = serde_json::from_value(case["ids"].clone())?;
        if case_id == "header-random" {
            let (samples, v) = timed(|| {
                ids.iter()
                    .map(|&id| src.header(id))
                    .collect::<Result<Vec<_>>>()
            })?;
            let value = json!(v);
            (samples, value.clone(), value)
        } else if case_id == "game-random" {
            let (samples, v) = timed(|| {
                ids.iter()
                    .map(|&id| src.game(id, &c))
                    .collect::<Result<Vec<_>>>()
            })?;
            let value = json!(v);
            (samples, value.clone(), value)
        } else {
            return Err("unknown retrieval case".into());
        }
    } else {
        let q: Query = serde_json::from_value(case["query"].clone())?;
        let result = full_value(full(&idx, &src, &q, &c)?);
        let (samples, timed_result) = match metric.as_str() {
            "full-query" => {
                let (samples, v) = timed(|| full(&idx, &src, &q, &c))?;
                (samples, full_value(v))
            }
            "aggregate" => {
                if q.position.is_none() {
                    return Err("no position".into());
                }
                let (samples, v) = timed(|| idx.aggregate(&src, &q, &c))?;
                (samples, json!(v.into_iter().collect::<Vec<_>>()))
            }
            "first-page" | "first-page-total" | "deep-page" => {
                let mut req = PageRequest {
                    limit: 50,
                    after: None,
                    exact_total: metric == "first-page-total",
                };
                if metric == "deep-page" {
                    let offset = case["deep_offset"].as_u64().ok_or("no deep offset")?;
                    if offset % 50 != 0 || offset == 0 {
                        return Err("invalid plan deep offset".into());
                    }
                    for _ in 0..offset / 50 {
                        req.after = idx.page(&src, &q, &req, &c)?.next;
                        if req.after.is_none() {
                            return Err("premature end while seeking".into());
                        }
                    }
                }
                let (samples, p) = timed(|| idx.page(&src, &q, &req, &c))?;
                let mut v = json!({"rows":p.rows,"has_next":p.next.is_some()});
                if req.exact_total {
                    v["exact_total"] = json!(p.exact_total.ok_or("missing count")?);
                }
                (samples, v)
            }
            _ => return Err("unsupported metric".into()),
        };
        (samples, result, timed_result)
    };
    println!(
        "{}",
        json!({"samples_ns":samples,"result":result,"timed_result":timed_result,"identity":{"corpus_sha256":corpus_sha,"plan_sha256":plan_sha,"case_id":case_id,"metric":metric},"resources":{"build_ns":build_ns,"positions":idx.position_count(),"key_payload_bytes":idx.key_payload_bytes(),"posting_payload_bytes":idx.posting_payload_bytes(),"metadata_payload_bytes":idx.metadata_payload_bytes(),"aggregate_payload_bytes":idx.aggregate_payload_bytes(),"reach_payload_bytes":idx.reach_payload_bytes()},"notes":"warm in-memory source, actual index query/page/aggregate; independent digest validation by P0 runner; JSON parsing, build and serialization not timed"})
    );
    Ok(())
}
fn main() -> AnyResult<()> {
    run()
}
