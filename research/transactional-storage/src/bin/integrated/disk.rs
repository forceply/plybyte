//! Persistent position-index protocol adapter. Uses P3's codec and native KV readers.
use super::*;
use heed::{types::Bytes, Database as HDb, EnvFlags, EnvOpenOptions};
use plybyte_index_lab::disk_readers::{Lmdb, Red, TABLE};
use plybyte_index_lab::{
    disk::{
        build_disk_hybrid_streamed, standard_opening_hot_starts, DiskBuildOptions, DiskBuildStats,
        DiskIndex, DiskRead, HotBuildOptions,
    },
    BuildLimits,
};

pub(super) struct Run<'a, S: Source> {
    pub(super) data: &'a S,
    pub(super) scratch: &'a Path,
    pub(super) mode: &'a str,
    pub(super) storage: &'a str,
    pub(super) case: &'a Value,
    pub(super) metric: &'a str,
    pub(super) corpus_sha: &'a str,
    pub(super) plan_sha: &'a str,
    pub(super) n: u64,
    pub(super) prepare_ns: u64,
    pub(super) c: &'a Cancel,
}
// Canonical ASCII JSON compatible with the independently produced Python oracle.
fn canonical(v: &Value) -> String {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(m) => {
                let mut keys: Vec<_> = m.keys().collect();
                keys.sort_unstable();
                Value::Object(
                    keys.into_iter()
                        .map(|k| (k.clone(), sorted(&m[k])))
                        .collect(),
                )
            }
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            v => v.clone(),
        }
    }
    let raw = sorted(v).to_string();
    let mut out = String::with_capacity(raw.len());
    use std::fmt::Write;
    for ch in raw.chars() {
        if ch.is_ascii() && ch != '\x7f' {
            out.push(ch);
        } else {
            for u in ch.encode_utf16(&mut [0; 2]) {
                write!(&mut out, "\\u{:04x}", u).unwrap();
            }
        }
    }
    out
}
pub(super) fn evaluate<S: Source>(
    read: &impl DiskRead,
    r: &Run<'_, S>,
    build_ns: u64,
    open_ns: u64,
    stats: &Value,
) -> R<()> {
    let start = Instant::now();
    let ix = DiskIndex::open(read, r.data.id(), r.c)?;
    let projection_open_ns = ns(start);
    let q: Query = serde_json::from_value(r.case["query"].clone())?;
    let mut deep = None;
    if r.metric == "deep-page" {
        let offset = r.case["deep_offset"].as_u64().ok_or("offset")?;
        if offset == 0 || offset % 50 != 0 {
            return Err("invalid deep offset".into());
        }
        // Cursor preparation excluded from timing: traverse the actual requested prefix.
        for _ in 0..offset / 50 {
            deep = ix
                .page(
                    r.data,
                    &q,
                    &PageRequest {
                        limit: 50,
                        after: deep,
                        exact_total: false,
                    },
                    r.c,
                )?
                .next;
            if deep.is_none() {
                return Err("missing deep cursor".into());
            }
        }
    }
    enum Output {
        Page(Page),
        Aggregate(Vec<(Option<MoveWord>, OpeningStats)>),
    }
    impl Output {
        fn value(self, total: bool) -> Value {
            match self {
                Self::Page(p) => {
                    if total {
                        json!({"rows":p.rows,"has_next":p.next.is_some(),"exact_total":p.exact_total})
                    } else {
                        json!({"rows":p.rows,"has_next":p.next.is_some()})
                    }
                }
                Self::Aggregate(v) => json!(v),
            }
        }
    }
    let op = || -> R<Output> {
        match r.metric {
            "first-page" | "first-page-total" | "deep-page" => Ok(Output::Page(ix.page(
                r.data,
                &q,
                &PageRequest {
                    limit: 50,
                    after: deep.clone(),
                    exact_total: r.metric == "first-page-total",
                },
                r.c,
            )?)),
            "aggregate" => Ok(Output::Aggregate(
                if r.mode == "unified-disk-baseline" {
                    ix.aggregate_baseline(r.data, &q, r.c)?
                } else {
                    ix.aggregate(r.data, &q, r.c)?
                }
                .into_iter()
                .collect(),
            )),
            _ => Err("unregistered disk metric".into()),
        }
    };
    let warm = op()?.value(r.metric == "first-page-total");
    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let t = Instant::now();
        let result = std::hint::black_box(op()?);
        samples.push(ns(t));
        if result.value(r.metric == "first-page-total") != warm {
            return Err("timed disk result changed".into());
        }
    }
    let verify_start = Instant::now();
    let opening = ix
        .aggregate(r.data, &q, r.c)?
        .into_iter()
        .collect::<Vec<_>>();
    let v = heed::lmdb_version();
    let mut output = json!({"identity":{"corpus_sha256":r.corpus_sha,"plan_sha256":r.plan_sha,"case_id":r.case["id"],"metric":r.metric},"samples_ns":samples,"timed_result":warm,"resources":{"storage":r.storage,"index":r.mode,"prepare_open_ns":r.prepare_ns,"index_build_ns":build_ns,"index_engine_reopen_ns":open_ns,"index_projection_open_ns":projection_open_ns,"scratch_bytes":bytes(r.scratch)?,"index_build_stats":stats,"positions":ix.positions(),"read_only_mode":if r.mode=="disk-redb"{"read-transactions-only"}else{"native-read-only"},"native_lmdb":format!("{}.{}.{}",v.major,v.minor,v.patch)}});
    if q.sort == Sort::Id {
        let total = ix
            .page(
                r.data,
                &q,
                &PageRequest {
                    limit: 1,
                    after: None,
                    exact_total: true,
                },
                r.c,
            )?
            .exact_total
            .ok_or("missing exact total")?;
        let mut h = Sha256::new();
        h.update(format!(
            "{{\"exact_total\":{},\"opening\":{},\"rows\":[",
            total,
            canonical(&json!(opening))
        ));
        let mut count = 0u64;
        let visited = ix.visit_exact_hits(r.data, &q, r.c, |id, hits| {
            let header = r.data.header(id)?;
            if header.id != id {
                return Err(Error::Corrupt("header ID differs".into()));
            }
            if count != 0 {
                h.update(b",");
            }
            h.update(canonical(&json!(Row {
                header,
                hits: hits.to_vec()
            })));
            count += 1;
            Ok(())
        })?;
        if visited != count || count != total {
            return Err("streamed count differs".into());
        }
        h.update(b"]}");
        output["result_sha256"] = json!(format!("{:x}", h.finalize()));
        // On the smaller corpus cross-check the original full result too.
        if r.n <= 25000 {
            let rows = ix.query(r.data, &q, r.c)?;
            output["result"] = json!({"exact_total":rows.len(),"rows":rows,"opening":opening});
        }
    } else {
        let rows = ix.query(r.data, &q, r.c)?;
        output["result"] = json!({"exact_total":rows.len(),"rows":rows,"opening":opening});
    }
    output["resources"]["full_verification_ns"] = json!(ns(verify_start));
    println!("{}", output);
    Ok(())
}
pub(super) fn stream_build(
    sid: SnapshotId,
    games: impl IntoIterator<Item = Result<Game>>,
    scratch: &Path,
    c: &Cancel,
    put: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<DiskBuildStats> {
    let mib = std::env::var("PLYBYTE_LAB_INDEX_SCRATCH_MIB")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(1024);
    if !(128..=8192).contains(&mib) {
        return Err(Error::Invalid("index scratch limit".into()));
    }
    build_disk_hybrid_streamed(
        sid,
        games,
        scratch,
        BuildLimits {
            max_scratch_bytes: mib * 1024 * 1024,
            max_partition_records: 100_000,
        },
        HotBuildOptions {
            disk: DiskBuildOptions {
                partitions: 1024,
                fingerprint_bits: 48,
                singleton_page_entries: 768,
            },
            starts: standard_opening_hot_starts()?,
        },
        c,
        put,
    )
}
fn build<S: Source>(
    r: &Run<'_, S>,
    put: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> R<DiskBuildStats> {
    Ok(stream_build(
        r.data.id(),
        (1..=r.n).map(|id| r.data.game(GameId(id), r.c)),
        r.scratch,
        r.c,
        put,
    )?)
}
pub(super) fn stats(s: DiskBuildStats) -> Value {
    json!({"positions":s.positions,"singletons":s.singletons,"blocks":s.blocks,"kv_bytes":s.kv_bytes,"sidecar_bytes":s.sidecar_bytes,"peak_spill_bytes":s.scratch.scratch_bytes,"max_partition_records":s.scratch.max_partition_records})
}
pub(super) fn run(
    data: &Data,
    scratch: &Path,
    mode: &str,
    case: &Value,
    metric: &str,
    corpus_sha: &str,
    plan_sha: &str,
    n: u64,
    prepare_ns: u64,
    c: &Cancel,
) -> R<()> {
    let r = Run {
        data,
        scratch,
        mode,
        storage: "packed-buffered",
        case,
        metric,
        corpus_sha,
        plan_sha,
        n,
        prepare_ns,
        c,
    };
    let q: Query = serde_json::from_value(case["query"].clone())?;
    if !matches!(
        q.position,
        Some(PositionQuery {
            position: Position::Exact(_),
            ..
        })
    ) || q.sort != Sort::Id && metric != "aggregate"
    {
        return Err("persistent experiment requires exact position and ID order".into());
    }
    let p = scratch.join("position-index");
    let stat_path = scratch.join("position-build.json");
    let start = Instant::now();
    let mut build_ns = 0;
    if mode == "disk-redb" {
        if !p.exists() {
            let db = redb::Database::create(&p)?;
            let tx = db.begin_write()?;
            let s = {
                let mut table = tx.open_table(TABLE)?;
                build(&r, |k, v| {
                    table.insert(k, v).map_err(io)?;
                    Ok(())
                })?
            };
            tx.commit()?;
            drop(db);
            build_ns = ns(start);
            fs::write(&stat_path, serde_json::to_vec(&stats(s))?)?;
        }
        let stats: Value = serde_json::from_reader(fs::File::open(stat_path)?)?;
        let t = Instant::now();
        let db = redb::Database::open(&p)?;
        let tx = db.begin_read()?;
        let read = Red(tx.open_table(TABLE)?);
        evaluate(&read, &r, build_ns, ns(t), &stats)
    } else if mode == "disk-lmdb" {
        if !p.exists() {
            fs::create_dir(&p)?;
            // Exclusively owned runner scratch; no concurrent writer or resize.
            let env = unsafe {
                EnvOpenOptions::new()
                    .map_size(4 * 1024 * 1024 * 1024)
                    .max_dbs(1)
                    .open(&p)?
            };
            let mut tx = env.write_txn()?;
            let table: HDb<Bytes, Bytes> = env.create_database(&mut tx, None)?;
            let s = build(&r, |k, v| table.put(&mut tx, k, v).map_err(io))?;
            tx.commit()?;
            env.force_sync()?;
            env.prepare_for_closing().wait();
            build_ns = ns(start);
            fs::write(&stat_path, serde_json::to_vec(&stats(s))?)?;
        }
        let stats: Value = serde_json::from_reader(fs::File::open(stat_path)?)?;
        let t = Instant::now();
        let env = unsafe { EnvOpenOptions::new().flags(EnvFlags::READ_ONLY).open(&p)? };
        assert!(env.write_txn().is_err());
        let tx = env.read_txn()?;
        let table = env
            .open_database(&tx, None)?
            .ok_or("missing position table")?;
        let result = evaluate(&Lmdb { table, tx: &tx }, &r, build_ns, ns(t), &stats);
        drop(tx);
        env.prepare_for_closing().wait();
        result
    } else {
        Err("unknown disk index".into())
    }
}
