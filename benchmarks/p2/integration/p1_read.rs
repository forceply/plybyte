// Native read comparison using P1's exact published Store and PBX2 codec.
// Run inside isolated integration checkout, not a writable production database.
use plybyte_conformance::filter;
use plybyte_core::*;
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use plybyte_transactional_experiments as p1;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, hint::black_box, path::Path, time::Instant};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Samples = BTreeMap<String, Vec<u64>>;
fn timed<T>(s: &mut Samples, name: &str, f: impl FnOnce() -> R<T>) -> R<T> {
    let t = Instant::now();
    let x = f()?;
    s.entry(name.into())
        .or_default()
        .push(t.elapsed().as_nanos() as u64);
    Ok(x)
}
fn hash<T: serde::Serialize>(h: &mut Sha256, x: &T) -> R<()> {
    let b = serde_json::to_vec(x)?;
    h.update((b.len() as u64).to_le_bytes());
    h.update(b);
    Ok(())
}
fn size(p: &Path) -> R<u64> {
    if p.is_file() {
        return Ok(p.metadata()?.len());
    }
    let mut n = 0;
    for e in std::fs::read_dir(p)? {
        n += size(&e?.path())?;
    }
    Ok(n)
}
fn selected(h: Header, f: &Filter, top: &mut BTreeMap<(bool, u16, u64), Header>, count: &mut u64) {
    if filter(&h, f) {
        *count += 1;
        let key = (
            h.date.year.is_none(),
            u16::MAX - h.date.year.unwrap_or_default(),
            h.id.0,
        );
        top.insert(key, h);
        if top.len() > 50 {
            top.pop_last();
        }
    }
}
// The lean variant is query-only. It uses P1's exact typed SQL schema
// and predicate implementation; it does not pretend to be a Store of games.
// Check all source projection headers before stripping redundant bytes.
// Independently hash every retained typed field before/after compacting.
fn projection_digest(conn: &rusqlite::Connection) -> R<(u64, String)> {
    let mut q = conn.prepare(
        "SELECT id,is_game,white,black,event,site,eco,year,welo,belo,result FROM games ORDER BY id",
    )?;
    let mut rows = q.query([])?;
    let mut n = 0;
    let mut h = Sha256::new();
    while let Some(r) = rows.next()? {
        hash(
            &mut h,
            &(
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<Vec<u8>>>(2)?,
                r.get::<_, Option<Vec<u8>>>(3)?,
                r.get::<_, Option<Vec<u8>>>(4)?,
                r.get::<_, Option<Vec<u8>>>(5)?,
                r.get::<_, Option<Vec<u8>>>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<i64>>(8)?,
                r.get::<_, Option<i64>>(9)?,
                r.get::<_, Option<i64>>(10)?,
            ),
        )?;
        n += 1;
    }
    Ok((n, format!("{:x}", h.finalize())))
}
fn verify_projection(m: &dyn p1::Store, source: &Sealed) -> R<()> {
    let mut n = 0u64;
    m.scan(&mut |id, b| {
        let mut expected = source.header(id)?;
        expected.mainline_plies = 0;
        assert_eq!(p1::decode_header(b)?, expected);
        n += 1;
        Ok(())
    })?;
    assert_eq!(n, source.count());
    Ok(())
}
// Independently construct every retained SQL field from the canonical
// source. This is a schema oracle, not another SQL predicate implementation.
fn expected_projection_digest(source: &Sealed) -> R<(u64, String)> {
    let mut h = Sha256::new();
    let mut n = 0u64;
    let norm = |v: Option<&str>| v.map(|s| s.to_lowercase().into_bytes());
    let mut error = None;
    source
        .stream(&Cancel::default(), &mut |g| {
            let v = &g.header;
            let result = match v.result {
                GameResult::WhiteWin => 0i64,
                GameResult::BlackWin => 1,
                GameResult::Draw => 2,
                GameResult::Unfinished => 3,
                GameResult::Unknown => 4,
            };
            let fields = (
                v.id.0.to_be_bytes().to_vec(),
                1i64,
                norm(v.white.name.as_deref()),
                norm(v.black.name.as_deref()),
                norm(v.event.name.as_deref()),
                norm(v.site.name.as_deref()),
                norm(v.eco.as_deref()),
                v.date.year.map(i64::from),
                v.white_elo.map(i64::from),
                v.black_elo.map(i64::from),
                Some(result),
            );
            if let Err(e) = hash(&mut h, &fields) {
                error = Some(e.to_string());
                return Err(Error::Cancelled);
            }
            n += 1;
            Ok(())
        })
        .map_err(|e| error.unwrap_or_else(|| e.to_string()))?;
    Ok((n, format!("{:x}", h.finalize())))
}
// Create the exact schema needed by P1's read-only typed SQL query
// implementation. Do not duplicate game bytes or build irrelevant indexes.
// Schema is explicitly pinned to the P1 revision in prepare.py.
fn direct_projection(path: &Path) -> R<rusqlite::Connection> {
    let conn = rusqlite::Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA cache_size=-32768;
        CREATE TABLE games(id BLOB PRIMARY KEY,payload BLOB NOT NULL DEFAULT X'',is_game INTEGER NOT NULL DEFAULT 1,
        white BLOB,black BLOB,event BLOB,site BLOB,eco BLOB,year INTEGER,welo INTEGER,belo INTEGER,result INTEGER,duplicate BLOB) WITHOUT ROWID;")?;
    Ok(conn)
}
fn project_batch(conn: &mut rusqlite::Connection, headers: &[Header]) -> R<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt=tx.prepare_cached("INSERT INTO games(id,white,black,event,site,eco,year,welo,belo,result) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)")?;
        let norm = |v: Option<&str>| v.map(|s| s.to_lowercase().into_bytes());
        for v in headers {
            let result = match v.result {
                GameResult::WhiteWin => 0i64,
                GameResult::BlackWin => 1,
                GameResult::Draw => 2,
                GameResult::Unfinished => 3,
                GameResult::Unknown => 4,
            };
            stmt.execute(rusqlite::params![
                v.id.0.to_be_bytes().as_slice(),
                norm(v.white.name.as_deref()),
                norm(v.black.name.as_deref()),
                norm(v.event.name.as_deref()),
                norm(v.site.name.as_deref()),
                norm(v.eco.as_deref()),
                v.date.year,
                v.white_elo,
                v.black_elo,
                result
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}
fn finish_projection(conn: &rusqlite::Connection) -> R<()> {
    // Same partial indexes as P1 except the deliberately unsupported duplicate index.
    // Build after bulk import instead of maintaining every index on every row.
    conn.execute_batch(
        "CREATE INDEX g_white ON games(white) WHERE is_game=1;
        CREATE INDEX g_black ON games(black) WHERE is_game=1;
        CREATE INDEX g_event ON games(event) WHERE is_game=1;
        CREATE INDEX g_site ON games(site) WHERE is_game=1;
        CREATE INDEX g_eco ON games(eco) WHERE is_game=1;
        CREATE INDEX g_year_elo ON games(year DESC,welo DESC,id) WHERE is_game=1;
        CREATE INDEX g_welo ON games(welo) WHERE is_game=1;
        CREATE INDEX g_belo ON games(belo) WHERE is_game=1;
        CREATE INDEX g_result ON games(result) WHERE is_game=1;
        ANALYZE; PRAGMA wal_checkpoint(TRUNCATE);",
    )?;
    Ok(())
}
fn verify_direct_projection(path: &Path, source: &Sealed) -> R<String> {
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let expected = expected_projection_digest(source)?;
    assert_eq!(projection_digest(&conn)?, expected);
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    assert_eq!(integrity, "ok");
    let bad:i64=conn.query_row("SELECT count(*) FROM games WHERE length(payload)!=0 OR duplicate IS NOT NULL OR is_game!=1",[],|r|r.get(0))?;
    assert_eq!(bad, 0);
    Ok(expected.1)
}
fn strip_projection(path: &Path, source: &Sealed) -> R<(u64, String)> {
    let (m, native) = p1::open_readonly("sqlite-native", path)?;
    assert!(native);
    verify_projection(m.as_ref(), source)?;
    drop(m);
    let mut conn = rusqlite::Connection::open(path)?;
    conn.execute_batch("PRAGMA synchronous=FULL; PRAGMA busy_timeout=5000;")?;
    let expected = projection_digest(&conn)?;
    assert_eq!(expected, expected_projection_digest(source)?);
    let tx = conn.transaction()?;
    tx.execute_batch("DROP INDEX g_duplicate; UPDATE games SET payload=x'',duplicate=NULL;")?;
    tx.commit()?;
    conn.execute_batch("ANALYZE; VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
    assert_eq!(projection_digest(&conn)?, expected);
    let bad:i64=conn.query_row("SELECT count(*) FROM games WHERE length(payload)!=0 OR duplicate IS NOT NULL OR is_game!=1",[],|r|r.get(0))?;
    assert_eq!(bad, 0);
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    assert_eq!(integrity, "ok");
    drop(conn);
    // Verify retained metadata after a separate read-only reopen.
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    assert_eq!(projection_digest(&conn)?, expected);
    Ok(expected)
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    if a.get(1).is_some_and(|s| s == "--open-only") {
        let path = Path::new(&a[3]);
        let t = Instant::now();
        let h = if a[2] == "packed" {
            Sealed::open_with(path, ReadStrategy::Buffered)?.header(GameId(1))?
        } else {
            let split = matches!(
                a[2].as_str(),
                "lmdb+sqlite-meta" | "lmdb+sqlite-lean" | "lmdb+sqlite-direct"
            );
            let (r, _) = p1::open_readonly(if split { "lmdb" } else { &a[2] }, path)?;
            let _meta = if split {
                Some(
                    p1::open_readonly(
                        "sqlite-native",
                        &path
                            .parent()
                            .ok_or("missing parent")?
                            .join("metadata.sqlite"),
                    )?
                    .0,
                )
            } else {
                None
            };
            p1::decode_header(&r.get(GameId(1))?.ok_or("missing first header")?)?
        };
        println!(
            "{}",
            serde_json::json!({"id":h.id,"ns":t.elapsed().as_nanos() as u64})
        );
        return Ok(());
    }
    let root = Path::new(&a[1]);
    let scratch = Path::new(&a[2]);
    let label = &a[3];
    let direct = label == "lmdb+sqlite-direct";
    let lean = direct || label == "lmdb+sqlite-lean";
    let split = lean || label == "lmdb+sqlite-meta";
    let engine = if split { "lmdb" } else { label.as_str() };
    let compact = a.get(4).is_some_and(|x| x == "--compact");
    assert!(!lean || compact, "lean projection is compacted only");
    std::fs::create_dir(scratch)?;
    let path = scratch.join("engine");
    let source = Sealed::open_with(root, ReadStrategy::Buffered)?;
    let c = Cancel::default();
    let mut w = p1::open(engine, &path)?;
    let meta_path = scratch.join("metadata.sqlite");
    let mut direct_conn = if direct {
        Some(direct_projection(&meta_path)?)
    } else {
        None
    };
    let mut headers = Vec::with_capacity(1000);
    let mut meta = if split && !direct {
        Some(p1::open("sqlite-native", &meta_path)?)
    } else {
        None
    };
    let mut projections = Vec::with_capacity(1000);
    let mut changes = Vec::with_capacity(1000);
    let mut source_digest = Sha256::new();
    let mut failure = None;
    let t = Instant::now();
    source
        .stream(&c, &mut |g| {
            let res = (|| -> R<()> {
                hash(&mut source_digest, &g)?;
                changes.push(p1::put(&g)?);
                if direct {
                    headers.push(g.header.clone());
                }
                if meta.is_some() {
                    // Internal projection only. The P1 SQL adapter expects PBX2
                    // values, so store a header with a zero-length body. Never
                    // expose these surrogate records through the game API.
                    let mut h = g.header.clone();
                    h.mainline_plies = 0;
                    let projection = Game {
                        header: h,
                        start: Start::Standard,
                        line: Line {
                            initial_comments: vec![],
                            moves: vec![],
                        },
                    };
                    projections.push(p1::put(&projection)?);
                }
                if changes.len() == 1000 {
                    w.import_fresh(&changes)?;
                    changes.clear();
                    if let Some(m) = &mut direct_conn {
                        project_batch(m, &headers)?;
                        headers.clear();
                    }
                    if let Some(m) = &mut meta {
                        m.import_fresh(&projections)?;
                        projections.clear();
                    }
                }
                Ok(())
            })();
            if let Err(e) = res {
                failure = Some(e.to_string());
                return Err(Error::Cancelled);
            }
            Ok(())
        })
        .map_err(|e| failure.unwrap_or_else(|| e.to_string()))?;
    if !changes.is_empty() {
        w.import_fresh(&changes)?;
    }
    if let Some(m) = &mut meta {
        if !projections.is_empty() {
            m.import_fresh(&projections)?;
        }
    }
    if let Some(m) = &mut direct_conn {
        if !headers.is_empty() {
            project_batch(m, &headers)?;
        }
    }
    let import_ns = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    w.finish_import()?;
    if let Some(m) = &mut meta {
        m.finish_import()?;
    }
    if let Some(m) = &direct_conn {
        finish_projection(m)?;
    }
    let finish_import_ns = t.elapsed().as_nanos() as u64;
    drop(direct_conn);
    drop(w);
    drop(meta);
    let original_closed_bytes = size(scratch)?;
    let mut compact_ns = None;
    let mut lean_digest = None;
    let mut closed_bytes = original_closed_bytes;
    let path = if compact {
        let mut w = p1::open(engine, &path)?;
        let t = Instant::now();
        let dest = scratch.join("compact");
        let result = if w.compact_backup(&dest)? {
            dest
        } else if w.reclaim()? {
            path
        } else {
            return Err("compaction unsupported".into());
        };
        drop(w);
        if direct {
            let m = rusqlite::Connection::open(&meta_path)?;
            m.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
            drop(m);
            lean_digest = Some(verify_direct_projection(&meta_path, &source)?);
        } else if lean {
            lean_digest = Some(strip_projection(&meta_path, &source)?.1);
        } else if split {
            let mut m = p1::open("sqlite-native", &meta_path)?;
            assert!(m.reclaim()?);
            drop(m);
        }
        compact_ns = Some(t.elapsed().as_nanos() as u64);
        closed_bytes = if result.is_dir() {
            size(&result)? + if split { size(&meta_path)? } else { 0 }
        } else {
            size(scratch)?
        };
        result
    } else {
        path
    };
    // No source mutating APIs are invoked after this point. P1 2.6 redb
    // has no native OS-read-only open; its result is labeled accordingly.
    let (mut r, native_readonly) = p1::open_readonly(engine, &path)?;
    let meta = if split {
        let (m, native) = p1::open_readonly("sqlite-native", &meta_path)?;
        assert!(native);
        Some(m)
    } else {
        None
    };
    assert_eq!(
        r.indexed(),
        engine.ends_with("+idx") || engine == "sqlite-native"
    );
    assert!(
        r.apply(&[], true).is_err(),
        "read-only wrapper permitted writes"
    );
    let mut digest = Sha256::new();
    let mut n = 0u64;
    r.scan(&mut |id, b| {
        let g = p1::decode(b)?;
        assert_eq!(id, g.header.id);
        hash(&mut digest, &g)?;
        n += 1;
        Ok(())
    })?;
    assert_eq!(n, source.count());
    assert_eq!(digest.finalize()[..], source_digest.finalize()[..]);
    if !lean {
        if let Some(m) = &meta {
            verify_projection(m.as_ref(), &source)?;
        }
    }
    let mut seed = 0x504c59u64;
    let mut ids = Vec::new();
    for _ in 0..128 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ids.push(source.game_id_at(seed % source.count())?);
    }
    let first = source.header(ids[0])?;
    let player = first
        .white
        .name
        .clone()
        .unwrap_or_else(|| "unlikely player".into());
    let filters = [
        ("metadata-all", Filter::All),
        (
            "metadata-combined",
            Filter::And(vec![
                Filter::Year {
                    min: 1980,
                    max: 2026,
                },
                Filter::EloBoth {
                    min: 1800,
                    max: 3000,
                },
            ]),
        ),
        (
            "metadata-complex",
            Filter::And(vec![
                Filter::Year {
                    min: 2015,
                    max: 2025,
                },
                Filter::EloBoth {
                    min: 2500,
                    max: u16::MAX,
                },
                Filter::Text {
                    field: Field::Eco,
                    mode: TextMatch::Prefix,
                    value: "B".into(),
                },
                Filter::Result(GameResult::BlackWin),
            ]),
        ),
        (
            "metadata-player",
            Filter::Text {
                field: Field::EitherPlayer,
                mode: TextMatch::Exact,
                value: player,
            },
        ),
        (
            "metadata-not-unicode",
            Filter::Not(Box::new(Filter::Text {
                field: Field::EitherPlayer,
                mode: TextMatch::Contains,
                value: "å".into(),
            })),
        ),
    ];
    let native_query = |f: &Filter| match &meta {
        Some(m) => m.native_query(f),
        None => r.native_query(f),
    };
    for (_, f) in &filters {
        if let Some(mut actual) = native_query(f)? {
            actual.sort_unstable();
            let mut expected = Vec::new();
            source.stream(&c, &mut |g| {
                if filter(&g.header, f) {
                    expected.push(g.header.id);
                }
                Ok(())
            })?;
            assert_eq!(actual, expected, "native SQL exact predicate mismatch");
        }
    }
    let mut results = [Samples::new(), Samples::new()];
    let mut hashes = [Sha256::new(), Sha256::new()];
    let p = PageRequest {
        limit: 50,
        after: None,
        exact_total: true,
    };
    // Warm-up both sides; each pair is on the same runner, against identical games.
    for &id in &ids {
        black_box(source.game(id, &c)?);
        black_box(p1::decode(&r.get(id)?.ok_or("missing")?)?);
    }
    for rep in 0..5 {
        for i in if rep % 2 == 0 { [0, 1] } else { [1, 0] } {
            let s = &mut results[i];
            let h = &mut hashes[i];
            for &id in &ids {
                let header = timed(s, "header-random", || {
                    if i == 0 {
                        Ok(source.header(id)?)
                    } else {
                        p1::decode_header(&r.get(id)?.ok_or("missing")?)
                    }
                })?;
                hash(h, &header)?;
                let g = timed(s, "game-random", || {
                    if i == 0 {
                        Ok(source.game(id, &c)?)
                    } else {
                        p1::decode(&r.get(id)?.ok_or("missing")?)
                    }
                })?;
                hash(h, &g)?;
            }
            let batch = timed(s, "batch-100", || {
                if i == 0 {
                    ids[..100]
                        .iter()
                        .map(|&id| Ok(source.game(id, &c)?))
                        .collect::<R<Vec<_>>>()
                } else {
                    r.read_batch(&ids[..100])?
                        .into_iter()
                        .map(|b| p1::decode(&b.ok_or("missing batched game")?))
                        .collect::<R<Vec<_>>>()
                }
            })?;
            hash(h, &batch)?;
            for (name, f) in &filters {
                let value = timed(s, name, || {
                    if i == 0 {
                        let q = Query {
                            filter: f.clone(),
                            position: None,
                            sort: Sort::YearDescending,
                        };
                        let page = source.query(&q, &p, &c)?;
                        Ok((
                            page.exact_total.unwrap(),
                            page.rows.into_iter().map(|r| r.header).collect::<Vec<_>>(),
                        ))
                    } else {
                        let mut top = BTreeMap::new();
                        let mut count = 0;
                        let candidates = match native_query(f)? {
                            Some(ids) => Some(ids.into_iter().collect()),
                            None => p1::metadata_index::candidates(r.as_ref(), f)?,
                        };
                        if let Some(ids) = candidates {
                            for id in ids {
                                selected(
                                    p1::decode_header(&r.get(id)?.ok_or("stale metadata key")?)?,
                                    f,
                                    &mut top,
                                    &mut count,
                                );
                            }
                        } else {
                            r.scan(&mut |_, b| {
                                selected(p1::decode_header(b)?, f, &mut top, &mut count);
                                Ok(())
                            })?;
                        }
                        Ok((count, top.into_values().collect()))
                    }
                })?;
                hash(h, &value)?;
                let id_name = format!("{name}-id-first");
                let value = timed(s, &id_name, || {
                    if i == 0 {
                        let q = Query {
                            filter: f.clone(),
                            position: None,
                            sort: Sort::Id,
                        };
                        let page = source.query(&q, &p, &c)?;
                        Ok((
                            page.exact_total.unwrap(),
                            page.rows.into_iter().map(|r| r.header).collect::<Vec<_>>(),
                        ))
                    } else {
                        let mut matches = Vec::new();
                        if let Some(ids) = native_query(f)? {
                            // Exact predicate was independently verified over every
                            // matching ID before timing. Re-sort to common Sort::Id.
                            matches = ids;
                        } else if let Some(ids) = p1::metadata_index::candidates(r.as_ref(), f)? {
                            for id in ids {
                                let h =
                                    p1::decode_header(&r.get(id)?.ok_or("stale metadata key")?)?;
                                if filter(&h, f) {
                                    matches.push(id);
                                }
                            }
                        } else {
                            r.scan(&mut |id, b| {
                                if filter(&p1::decode_header(b)?, f) {
                                    matches.push(id);
                                }
                                Ok(())
                            })?;
                        }
                        matches.sort_unstable();
                        let count = matches.len() as u64;
                        let rows = r
                            .read_batch(&matches[..matches.len().min(50)])?
                            .into_iter()
                            .map(|b| p1::decode_header(&b.ok_or("missing metadata page")?))
                            .collect::<R<Vec<_>>>()?;
                        Ok((count, rows))
                    }
                })?;
                hash(h, &value)?;
            }
            let mut count = 0u64;
            let mut plies = 0u64;
            timed(s, "stream-full", || {
                if i == 0 {
                    source.stream(&c, &mut |g| {
                        count += 1;
                        plies += g.line.moves.len() as u64;
                        black_box(g);
                        Ok(())
                    })?;
                } else {
                    r.scan(&mut |_, b| {
                        let g = p1::decode(b)?;
                        count += 1;
                        plies += g.line.moves.len() as u64;
                        black_box(g);
                        Ok(())
                    })?;
                }
                Ok(())
            })?;
            hash(h, &(count, plies))?;
        }
    }
    // Fresh process, warm filesystem cache. Exclude process spawn/loader
    // overhead from engine-open samples; also retain parent wall-clock time.
    // Native reader is closed before reopen; no cache eviction.
    drop(meta);
    drop(r);
    let mut cold: [Samples; 2] = std::array::from_fn(|_| Samples::new());
    for rep in 0..30 {
        for i in if rep % 2 == 0 { [0, 1] } else { [1, 0] } {
            let t = Instant::now();
            let mut cmd = std::process::Command::new(std::env::current_exe()?);
            cmd.arg("--open-only");
            if i == 0 {
                cmd.arg("packed").arg(root);
            } else {
                cmd.arg(label).arg(&path);
            }
            let out = cmd.output()?;
            let wall = t.elapsed().as_nanos() as u64;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
            }
            let sample: serde_json::Value = serde_json::from_slice(&out.stdout)?;
            assert_eq!(sample["id"], serde_json::json!(1));
            cold[i]
                .entry("process-cold-open-first-header".into())
                .or_default()
                .push(sample["ns"].as_u64().ok_or("startup sample")?);
            cold[i].entry("process-wall".into()).or_default().push(wall);
        }
    }
    let [a, b] = hashes.map(|h| format!("{:x}", h.finalize()));
    assert_eq!(a, b);
    println!(
        "{}",
        serde_json::json!({"games":source.count(),"engine":label,"payload_engine":engine,"metadata_projection":if direct{Some("direct typed SQLite projection, bulk-built indexes, no surrogate payload")}else if lean{Some("typed SQLite projection, redundant PBX2 payload and duplicate index removed")}else if split{Some("typed SQLite header-only surrogate")}else{None},"projection_digest":lean_digest,"read_mode":if native_readonly{"P1 native read-only open"}else{"guarded read transactions; native read-only unavailable"},"scope":"paired release; buffered packed control; P1 native defaults, typed SQL or secondary-key metadata; native batched read; warm queries, process-cold open+first header+handle close separately","indexed":split||engine.ends_with("+idx")||engine=="sqlite-native","compact":compact,"precompact_closed_bytes":original_closed_bytes,"compact_ns":compact_ns,"finish_import_ns":finish_import_ns,"metadata_projection_bytes":if split{Some(size(&meta_path)?)}else{None},"scratch_retained_bytes":size(scratch)?,"startup_packed":cold[0],"startup_p1":cold[1],"result_digest":a,"packed_bytes":size(root)?,"engine_closed_bytes":closed_bytes,"p1_import_ns":import_ns,"packed":results[0],"p1":results[1]})
    );
    Ok(())
}
