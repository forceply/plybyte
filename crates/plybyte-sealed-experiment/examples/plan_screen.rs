//! P0's oracle-gated read protocol; storage-only, no position index.
//! Build/verification is separate from timed retrieval and query operations.
use plybyte_conformance::canonical::read_records;
use plybyte_core::*;
use plybyte_sealed_experiment::{create_from_producer, ReadStrategy, Sealed};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    time::Instant,
};

type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn hash_file(p: &Path) -> R<String> {
    let mut h = Sha256::new();
    let mut f = fs::File::open(p)?;
    let mut b = [0u8; 65536];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn size(p: &Path) -> R<u64> {
    if p.is_file() {
        return Ok(p.metadata()?.len());
    }
    let mut n = 0;
    for e in fs::read_dir(p)? {
        n += size(&e?.path())?;
    }
    Ok(n)
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
enum Output {
    Headers(Vec<Header>),
    Games(Vec<Game>),
    Page(Page),
}
impl Output {
    fn normalized(self, metric: &str) -> Value {
        match self {
            Self::Headers(v) => json!(v),
            Self::Games(v) => json!(v),
            Self::Page(p) => match metric {
                "full-query" => json!({"rows":p.rows,"opening":null,"exact_total":p.exact_total}),
                "first-page-total" => {
                    json!({"rows":p.rows,"has_next":p.next.is_some(),"exact_total":p.exact_total})
                }
                _ => json!({"rows":p.rows,"has_next":p.next.is_some()}),
            },
        }
    }
}
fn main() -> R<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 9 {
        return Err(
            "usage: plan_screen CORPUS PLAN CASE METRIC SCRATCH CORPUS_SHA PLAN_SHA STRATEGY"
                .into(),
        );
    }
    let corpus = Path::new(&args[1]);
    let plan_path = Path::new(&args[2]);
    let case_id = &args[3];
    let metric = &args[4];
    let scratch = Path::new(&args[5]);
    let corpus_sha = &args[6];
    let plan_sha = &args[7];
    let strategy = match args[8].as_str() {
        "legacy" => ReadStrategy::LegacySeek,
        "positioned" => ReadStrategy::Positioned,
        "buffered" => ReadStrategy::Buffered,
        _ => return Err("unknown read strategy".into()),
    };
    let plan: Value = serde_json::from_reader(fs::File::open(plan_path)?)?;
    if hash_file(corpus)? != *corpus_sha
        || hash_file(plan_path)? != *plan_sha
        || plan["canonical_sha256"] != *corpus_sha
    {
        return Err("source identity mismatch".into());
    }
    let case = plan["cases"]
        .as_array()
        .ok_or("plan cases")?
        .iter()
        .find(|c| c["id"] == *case_id)
        .ok_or("missing case")?;
    let count = plan["record_count"].as_u64().ok_or("record count")?;
    let query: Option<Query> = if case["kind"] == "query" {
        Some(serde_json::from_value(case["query"].clone())?)
    } else {
        None
    };
    if query.as_ref().is_some_and(|q| q.position.is_some()) {
        println!(
            "{}",
            json!({"status":"unsupported","reason":"position index supplied by P3, not storage-only packed adapter"})
        );
        return Ok(());
    }
    if count == 0 || count > u32::MAX as u64 {
        return Err("unsupported record count".into());
    }
    let ids: Vec<GameId> = if query.is_none() {
        serde_json::from_value(case["ids"].clone())?
    } else {
        vec![]
    };
    if query.is_none()
        && (metric != "retrieval" || !matches!(case_id.as_str(), "header-random" | "game-random"))
    {
        return Err("invalid retrieval metric".into());
    }
    if query.is_some()
        && !matches!(
            metric.as_str(),
            "first-page" | "first-page-total" | "deep-page" | "full-query"
        )
    {
        return Err("invalid query metric".into());
    }
    let c = Cancel::default();
    fs::create_dir_all(scratch)?;
    let child = scratch.join(format!("packed-{}", std::process::id()));
    fs::create_dir(&child)?;
    let owned = Scratch(child);
    let source_hash = Sha256::digest(corpus_sha.as_bytes());
    let mut source = [0u8; 16];
    source.copy_from_slice(&source_hash[..16]);
    let t = Instant::now();
    create_from_producer(
        &owned.0,
        SnapshotId {
            source,
            generation: 1,
        },
        count,
        &c,
        |emit| {
            let n = read_records(
                BufReader::new(fs::File::open(corpus).map_err(|e| Error::Io(e.to_string()))?),
                &c,
                emit,
            )?;
            if n != count {
                return Err(Error::Corrupt("record count".into()));
            }
            Ok(())
        },
    )?;
    let build_ns = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    let r = Sealed::open_with(&owned.0, strategy)?;
    let open_ns = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    if r.verify(&c)?.games != count {
        return Err("verification count".into());
    }
    let verify_ns = t.elapsed().as_nanos() as u64;
    let full = PageRequest {
        limit: count as u32,
        after: None,
        exact_total: true,
    };
    let page = if let Some(q) = &query {
        if metric == "full-query" {
            full.clone()
        } else {
            let after = if metric == "deep-page" {
                let offset = case["deep_offset"].as_u64().ok_or("deep offset")?;
                let offset = u32::try_from(offset)?;
                if offset == 0 {
                    return Err("zero offset".into());
                }
                let p = r.query(
                    q,
                    &PageRequest {
                        limit: offset,
                        after: None,
                        exact_total: false,
                    },
                    &c,
                )?;
                if p.rows.len() != offset as usize {
                    return Err("cannot seek requested page".into());
                }
                Some(p.next.ok_or("deep page unavailable")?)
            } else {
                None
            };
            PageRequest {
                limit: 50,
                after,
                exact_total: metric == "first-page-total",
            }
        }
    } else {
        full.clone()
    };
    let retrieval = || -> Result<Output> {
        if case_id == "header-random" {
            Ok(Output::Headers(
                ids.iter()
                    .map(|&id| r.header(id))
                    .collect::<Result<Vec<_>>>()?,
            ))
        } else {
            Ok(Output::Games(
                ids.iter()
                    .map(|&id| r.game(id, &c))
                    .collect::<Result<Vec<_>>>()?,
            ))
        }
    };
    let run = || -> Result<Output> {
        if let Some(q) = &query {
            Ok(Output::Page(r.query(q, &page, &c)?))
        } else {
            retrieval()
        }
    };
    // Independent full result; the plan's expected digest is never returned as data.
    let actual = if let Some(q) = &query {
        Output::Page(r.query(q, &full, &c)?).normalized("full-query")
    } else {
        retrieval()?.normalized("retrieval")
    };
    let warm = run()?.normalized(metric);
    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let t = Instant::now();
        let v = run()?;
        samples.push(t.elapsed().as_nanos() as u64);
        assert_eq!(v.normalized(metric), warm, "unstable timed result");
    }
    println!(
        "{}",
        json!({"identity":{"corpus_sha256":corpus_sha,"plan_sha256":plan_sha,"case_id":case_id,"metric":metric},"samples_ns":samples,"result":actual,"timed_result":warm,"resources":{"build_ns":build_ns,"open_ns":open_ns,"verify_ns":verify_ns,"bytes":size(&owned.0)?,"read_strategy":args[8],"scope":"warm release; storage only; retrieval sample is complete fixed ID vector"}})
    );
    Ok(())
}
