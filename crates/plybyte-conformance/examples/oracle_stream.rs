//! Memory-bounded oracle: one record at a time, output rows for external sort.
use plybyte_conformance::{
    aggregate,
    canonical::read_records,
    query,
    workload::{cases, sample_indices},
};
use plybyte_core::*;
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{BufReader, BufWriter, Write},
    path::Path,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn emit(out: &mut impl Write, value: &serde_json::Value) -> Result<()> {
    serde_json::to_writer(&mut *out, value).map_err(|e| Error::Io(e.to_string()))?;
    out.write_all(b"\n").map_err(|e| Error::Io(e.to_string()))
}
fn read(path: &Path, c: &Cancel, visit: impl FnMut(Game) -> Result<()>) -> Result<u64> {
    read_records(
        BufReader::new(std::fs::File::open(path).map_err(|e| Error::Io(e.to_string()))?),
        c,
        visit,
    )
}
fn merge(dst: &mut OpeningStats, src: OpeningStats) {
    dst.count += src.count;
    dst.white_wins += src.white_wins;
    dst.black_wins += src.black_wins;
    dst.draws += src.draws;
    dst.unfinished += src.unfinished;
    dst.unknown += src.unknown;
    dst.rating_sum += src.rating_sum;
    dst.rating_count += src.rating_count;
}
fn main() -> R<()> {
    let mut a = std::env::args_os().skip(1);
    let path = a.next().ok_or("canonical JSONL path")?;
    let count: u64 = a
        .next()
        .ok_or("expected record count")?
        .to_str()
        .ok_or("invalid count")?
        .parse()?;
    let subset = a
        .next()
        .map(|v| v.into_string().map_err(|_| "invalid case names"))
        .transpose()?;
    if a.next().is_some() {
        return Err("unexpected oracle argument".into());
    }
    let mut requested = subset
        .as_deref()
        .map(|v| v.split(',').collect::<std::collections::BTreeSet<_>>());
    if requested
        .as_ref()
        .is_some_and(|s| s.is_empty() || s.contains(""))
    {
        return Err("empty oracle case selection".into());
    }
    if count == 0 {
        return Err("empty corpus".into());
    }
    let path = Path::new(&path);
    let c = Cancel::default();
    let indices = sample_indices(count);
    let mut sampled = Vec::with_capacity(indices.len());
    let mut ordinal = 0;
    let n = read(path, &c, |g| {
        if indices.contains(&ordinal) {
            sampled.push(g);
        }
        ordinal += 1;
        Ok(())
    })?;
    if n != count || sampled.len() != indices.len() {
        return Err("record count mismatch".into());
    }
    let mut out = BufWriter::new(std::io::stdout().lock());
    let ids = sampled.iter().map(|g| g.header.id).collect::<Vec<_>>();
    let headers = sampled.iter().map(|g| &g.header).collect::<Vec<_>>();
    emit(
        &mut out,
        &json!({"event":"retrieval","id":"header-random","kind":"retrieval","ids":ids,"result":headers}),
    )?;
    emit(
        &mut out,
        &json!({"event":"retrieval","id":"game-random","kind":"retrieval","ids":ids,"result":sampled}),
    )?;
    let refs = sampled.iter().collect::<Vec<_>>();
    let cases = cases(&refs)?;
    drop(refs);
    drop(sampled);
    for (id, q) in cases {
        if let Some(wanted) = requested.as_mut() {
            if !wanted.remove(id) {
                continue;
            }
        }
        emit(
            &mut out,
            &json!({"event":"begin","id":id,"kind":"query","query":q,"page_sizes":[50,200]}),
        )?;
        let mut total = 0u64;
        let mut stats = BTreeMap::<Option<MoveWord>, OpeningStats>::new();
        let n = read(path, &c, |g| {
            for row in query(std::slice::from_ref(&g), &q, &c)? {
                if q.position.is_some() {
                    for (key, s) in aggregate(std::slice::from_ref(&row)) {
                        merge(stats.entry(key).or_default(), s);
                    }
                }
                emit(&mut out, &json!({"event":"row","row":row}))?;
                total += 1;
            }
            Ok(())
        })?;
        if n != count {
            return Err("corpus count changed".into());
        }
        let opening = q
            .position
            .as_ref()
            .map(|_| stats.into_iter().collect::<Vec<_>>());
        emit(
            &mut out,
            &json!({"event":"end","exact_total":total,"opening":opening}),
        )?;
    }
    if requested.is_some_and(|s| !s.is_empty()) {
        return Err("requested oracle case absent".into());
    }
    out.flush()?;
    Ok(())
}
