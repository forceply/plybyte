//! Four deterministic, actual durable mixed traces on the same native schema.
//! Oracle bookkeeping and assertions are outside operation timing.
use plybyte_conformance::{aggregate, canonical::read_records, filter, query};
use plybyte_core::*;
use plybyte_transactional_experiments::{self as s, Change, Result as R, Store};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufReader, Read},
    path::Path,
    time::Instant,
};

fn elapsed(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn hash(path: &Path) -> R<String> {
    let mut f = File::open(path)?;
    let mut b = [0u8; 65536];
    let mut h = Sha256::new();
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn game(db: &dyn Store, id: GameId) -> R<Game> {
    s::decode(&db.get(id)?.ok_or("missing game")?)
}
fn sorted(rows: &mut [Row], sort: Sort) {
    rows.sort_unstable_by(|a, b| {
        let (a, b) = (&a.header, &b.header);
        (match sort {
            Sort::Id => std::cmp::Ordering::Equal,
            Sort::YearAscending => a
                .date
                .year
                .is_none()
                .cmp(&b.date.year_opt().is_none())
                .then(a.date.year_opt().cmp(&b.date.year_opt())),
            Sort::YearDescending => b.date.year_opt().cmp(&a.date.year_opt()),
            Sort::WhiteEloDescending => b.white_elo.cmp(&a.white_elo),
        })
        .then(a.id.cmp(&b.id))
    })
}
fn add(s: &mut OpeningStats, h: &Header) {
    s.count += 1;
    match h.result {
        GameResult::WhiteWin => s.white_wins += 1,
        GameResult::BlackWin => s.black_wins += 1,
        GameResult::Draw => s.draws += 1,
        GameResult::Unfinished => s.unfinished += 1,
        GameResult::Unknown => s.unknown += 1,
    };
    for n in [h.white_elo, h.black_elo].into_iter().flatten() {
        s.rating_sum += u64::from(n);
        s.rating_count += 1;
    }
}
fn row_query(db: &dyn Store, q: &Query, only_page: bool) -> R<(usize, Vec<Row>)> {
    if only_page && q.position.is_none() {
        if let Some((n, headers)) = db.native_header_page(q, 50)? {
            return Ok((
                n,
                headers
                    .into_iter()
                    .map(|header| Row {
                        header,
                        hits: vec![],
                    })
                    .collect(),
            ));
        }
    }
    let mut hits = BTreeMap::<GameId, Vec<Hit>>::new();
    if let Some(p) = &q.position {
        let Position::Exact(start) = &p.position else {
            return Err("exact mainline only".into());
        };
        if p.scope != Scope::Mainline {
            return Err("mainline only".into());
        }
        s::position_keys::visit(db, start, &mut |h| {
            hits.entry(h.game).or_default().push(h);
            Ok(())
        })?;
    } else if let Some(ids) = s::metadata_index::candidates(db, &q.filter)? {
        hits.extend(ids.into_iter().map(|id| (id, vec![])));
    } else {
        db.scan(&mut |id, b| {
            let h = s::decode_header(b)?;
            if filter(&h, &q.filter) {
                hits.insert(id, vec![]);
            }
            Ok(())
        })?;
    }
    // Common unfiltered ID page: full distinct count from postings, only
    // fetch the displayed headers. Filtered pages and aggregates rehydrate
    // the necessary headers in native batched read transactions.
    let fast = only_page && q.sort == Sort::Id && q.filter == Filter::All;
    let total = hits.len();
    let ids: Vec<_> = if fast {
        hits.keys().take(50).copied().collect()
    } else {
        hits.keys().copied().collect()
    };
    let mut rows = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(256) {
        let data = db.read_batch(chunk)?;
        if data.len() != chunk.len() {
            return Err("batch length mismatch".into());
        }
        for (&id, b) in chunk.iter().zip(data) {
            let h = s::decode_header(&b.ok_or("orphan posting")?)?;
            if h.id != id {
                return Err("posting header identity mismatch".into());
            }
            if filter(&h, &q.filter) {
                let mut hs = hits.remove(&id).ok_or("missing hits")?;
                hs.sort();
                if q.position
                    .as_ref()
                    .is_some_and(|p| p.occurrences == Occurrences::FirstPerGame)
                {
                    hs.truncate(1);
                }
                rows.push(Row {
                    header: h,
                    hits: hs,
                });
            }
        }
    }
    sorted(&mut rows, q.sort);
    let total = if fast { total } else { rows.len() };
    if only_page {
        rows.truncate(50);
    }
    Ok((total, rows))
}
fn opening(db: &dyn Store, q: &Query) -> R<BTreeMap<Option<MoveWord>, OpeningStats>> {
    let (_, rows) = row_query(db, q, false)?;
    let mut stats = BTreeMap::<Option<MoveWord>, OpeningStats>::new();
    for r in rows {
        for h in r.hits {
            add(stats.entry(h.next).or_default(), &r.header);
        }
    }
    Ok(stats)
}
struct Expected {
    games: BTreeMap<GameId, Game>,
    queries: Vec<Query>,
    rows: Vec<BTreeMap<GameId, Row>>,
    high: u64,
}
impl Expected {
    fn insert(&mut self, g: Game) -> R<()> {
        let id = g.header.id;
        for (q, m) in self.queries.iter().zip(&mut self.rows) {
            m.remove(&id);
            let r = query(std::slice::from_ref(&g), q, &Cancel::default())?;
            if let Some(r) = r.into_iter().next() {
                m.insert(id, r);
            }
        }
        self.high = self.high.max(id.0);
        self.games.insert(id, g);
        Ok(())
    }
    fn delete(&mut self, id: GameId) {
        self.games.remove(&id);
        for m in &mut self.rows {
            m.remove(&id);
        }
    }
    fn page(&self, i: usize) -> (usize, Vec<Row>) {
        let m = &self.rows[i];
        let total = m.len();
        let mut rows = if self.queries[i].sort == Sort::Id {
            m.values().take(50).cloned().collect::<Vec<_>>()
        } else {
            m.values().cloned().collect::<Vec<_>>()
        };
        sorted(&mut rows, self.queries[i].sort);
        rows.truncate(50);
        (total, rows)
    }
    fn opening(&self, i: usize) -> BTreeMap<Option<MoveWord>, OpeningStats> {
        aggregate(&self.rows[i].values().cloned().collect::<Vec<_>>())
    }
}
fn pick(e: &Expected, r: u64) -> GameId {
    // deterministic stable IDs (never reuse deleted IDs), no timed oracle work
    let mut id = 1 + r % e.high;
    while !e.games.contains_key(&GameId(id)) {
        id = id % e.high + 1;
    }
    GameId(id)
}
fn next(r: &mut u64) -> u64 {
    *r = r
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *r
}
fn checkpoint(db: &dyn Store, e: &Expected) -> R<String> {
    let mut sha = Sha256::new();
    let mut n = 0usize;
    db.scan(&mut |id, b| {
        let g = s::decode(b)?;
        if e.games.get(&id) != Some(&g) {
            return Err("database differs from independent final state".into());
        }
        sha.update(id.0.to_be_bytes());
        sha.update((b.len() as u64).to_be_bytes());
        sha.update(b);
        n += 1;
        Ok(())
    })?;
    if n != e.games.len() {
        return Err("final count mismatch".into());
    }
    for (i, q) in e.queries.iter().enumerate() {
        if row_query(db, q, true)? != e.page(i) {
            return Err("checkpoint page differs".into());
        }
        if q.position.is_some() && opening(db, q)? != e.opening(i) {
            return Err("checkpoint aggregate differs".into());
        }
    }
    Ok(format!("{:x}", sha.finalize()))
}
fn trace(
    db: &mut dyn Store,
    e: &mut Expected,
    name: &str,
    writes: u64,
    steps: u64,
    seed: u64,
) -> R<Value> {
    let mut r = seed;
    let mut samples = Vec::new();
    let mut nw = 0;
    let mut nr = 0;
    // Exact quota per 100 operations with deterministic permutation.
    let mut checksum = Sha256::new();
    for i in 0..steps {
        let write = ((i % 100) * 37 + seed % 100) % 100 < writes;
        let id = pick(e, next(&mut r));
        let mut precommit = None;
        let mut changed = 0usize;
        let (kind, ns, ack_ns) = if write {
            let j = nw;
            nw += 1;
            let op = if name == "reference" {
                5
            } else if name == "professional" {
                j % 4
            } else {
                j % 6
            };
            let mut replacements = Vec::new();
            let mut deleted = Vec::new();
            let start = Instant::now();
            let kind = match op {
                0 => {
                    let mut g = game(db, id)?;
                    g.line
                        .initial_comments
                        .push(format!("P0 analysis {seed} {i}"));
                    replacements.push(g);
                    "annotation"
                }
                1 => {
                    let mut g = game(db, id)?;
                    g.header.white.name = Some(format!("P0 correction {seed} {i}"));
                    g.header.white_elo = Some(2501);
                    replacements.push(g);
                    "header"
                }
                2 => {
                    let mut g = game(db, id)?;
                    g.line.moves.pop();
                    g.header.mainline_plies = g.line.moves.len() as u32;
                    replacements.push(g);
                    "mainline"
                }
                3 => {
                    let mut g = game(db, id)?;
                    g.header.id = GameId(e.high + 1);
                    replacements.push(g);
                    "insert"
                }
                4 => {
                    deleted.push(id);
                    "delete"
                }
                _ => {
                    let batch = if name == "reference" { 100 } else { 8 };
                    for k in 0..batch {
                        let src = pick(e, r.wrapping_add(k * 7919));
                        let mut g = game(db, src)?;
                        g.header.id = GameId(e.high + k + 1);
                        replacements.push(g);
                    }
                    "import"
                }
            };
            let mut c = replacements.iter().map(s::put).collect::<R<Vec<_>>>()?;
            c.extend(deleted.iter().map(|id| Change::Delete(*id)));
            changed = c.len();
            // Explicit requested durable native transaction. This includes
            // record encoding, metadata and exact posting maintenance.
            db.apply_observed(&c, true, &mut || precommit = Some(elapsed(start)))?;
            let total = elapsed(start);
            for d in deleted {
                e.delete(d);
            }
            for g in replacements {
                e.insert(g)?;
            }
            (
                kind,
                total,
                Some(total - precommit.ok_or("missing commit boundary")?),
            )
        } else {
            let j = nr;
            nr += 1;
            // Conditional read mixes are profile-specific hypotheses.
            // Category order: opening, position, metadata, dedup, batch, point.
            let mix = match name {
                "professional" => [2, 5, 4, 1, 2, 6],
                "personal" => [1, 2, 3, 2, 2, 10],
                "editing" => [1, 2, 5, 4, 2, 6],
                _ => [2, 6, 6, 1, 3, 2],
            };
            let mut slot = (j * 7) % 20;
            let mut category = 5;
            for (k, count) in mix.into_iter().enumerate() {
                if slot < count {
                    category = k;
                    break;
                }
                slot -= count;
            }
            match category {
                0 => {
                    let t = Instant::now();
                    let qi = (j % 2) as usize;
                    let actual = opening(db, &e.queries[qi])?;
                    let ns = elapsed(t);
                    let expected = e.opening(qi);
                    if actual != expected {
                        return Err("opening oracle mismatch".into());
                    }
                    ("opening", ns, None)
                }
                1 => {
                    let qi = 1 + (j % 3) as usize;
                    let t = Instant::now();
                    let actual = row_query(db, &e.queries[qi], true)?;
                    let ns = elapsed(t);
                    if actual != e.page(qi) {
                        return Err(format!("position/metadata page mismatch {qi}").into());
                    }
                    ("search", ns, None)
                }
                2 => {
                    let qi = 4 + (j % 2) as usize;
                    let t = Instant::now();
                    let actual = row_query(db, &e.queries[qi], true)?;
                    let ns = elapsed(t);
                    if actual != e.page(qi) {
                        return Err("metadata oracle mismatch".into());
                    }
                    ("metadata", ns, None)
                }
                3 => {
                    let t = Instant::now();
                    let b = db.get(id)?.ok_or("missing duplicate source")?;
                    let actual = s::metadata_index::duplicates(db, &b)?;
                    let ns = elapsed(t);
                    let mut g = e.games[&id].clone();
                    g.header.id = GameId(0);
                    let expected = e
                        .games
                        .iter()
                        .filter_map(|(&id, v)| {
                            let mut h = v.header.clone();
                            h.id = GameId(0);
                            (h == g.header && v.start == g.start && v.line == g.line).then_some(id)
                        })
                        .collect::<Vec<_>>();
                    if actual != expected {
                        return Err("duplicate oracle mismatch".into());
                    }
                    ("dedup", ns, None)
                }
                4 => {
                    let ids = (0..8)
                        .map(|k| pick(e, r.wrapping_add(k * 3571)))
                        .collect::<Vec<_>>();
                    let t = Instant::now();
                    let actual = db
                        .read_batch(&ids)?
                        .into_iter()
                        .map(|b| s::decode(&b.ok_or("missing batch game")?))
                        .collect::<R<Vec<_>>>()?;
                    let ns = elapsed(t);
                    if !actual.iter().zip(ids).all(|(a, id)| a == &e.games[&id])
                        || actual.len() != 8
                    {
                        return Err("batch oracle mismatch".into());
                    }
                    ("batch-read", ns, None)
                }
                _ => {
                    let t = Instant::now();
                    let actual = game(db, id)?;
                    let ns = elapsed(t);
                    if actual != e.games[&id] {
                        return Err("game oracle mismatch".into());
                    }
                    ("game-read", ns, None)
                }
            }
        };
        checksum.update(kind.as_bytes());
        checksum.update(id.0.to_le_bytes());
        checksum.update((changed as u64).to_le_bytes());
        samples.push(json!({"kind":kind,"write":write,"ns":ns,"commit_ack_ns":ack_ns,"precommit_ns":precommit,"changed_games":changed}));
    }
    if nw * 100 != steps * writes {
        return Err("profile quota mismatch".into());
    }
    Ok(
        json!({"profile":name,"read_count":nr,"write_count":nw,"trace_sha256":format!("{:x}",checksum.finalize()),"samples":samples,"service_ns":samples.iter().map(|s|s["ns"].as_u64().unwrap()).sum::<u64>(),"final_digest":checkpoint(db,e)?}),
    )
}
fn main() -> R<()> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a.len() != 6 {
        return Err("ENGINE CORPUS SHA COUNT FRESH_ROOT STEPS".into());
    }
    let (engine, corpus, sha, root) = (&a[0], Path::new(&a[1]), &a[2], Path::new(&a[4]));
    let n: u64 = a[3].parse()?;
    let steps: u64 = a[5].parse()?;
    if n < 2000 || steps < 100 || steps % 100 != 0 || hash(corpus)? != *sha || root.exists() {
        return Err("invalid trace input or nonfresh root".into());
    }
    fs::create_dir(root)?;
    let mut db = s::open(engine, &root.join("db"))?;
    if !db.indexed() {
        return Err("requires indexed native store".into());
    }
    let mut games = Vec::new();
    let t = Instant::now();
    let mut batch = Vec::new();
    let count = read_records(
        BufReader::new(File::open(corpus)?),
        &Cancel::default(),
        |g| {
            batch.push(s::put(&g).map_err(|e| Error::Io(e.to_string()))?);
            games.push(g);
            if batch.len() == 500 {
                db.import_fresh(&batch)
                    .map_err(|e| Error::Io(e.to_string()))?;
                batch.clear();
            }
            Ok(())
        },
    )?;
    if !batch.is_empty() {
        db.import_fresh(&batch)?;
    }
    db.finish_import()?;
    let import_ns = elapsed(t);
    if n != count {
        return Err("source count mismatch".into());
    }
    let ix = plybyte_conformance::workload::sample_indices(n);
    let sampled = ix.iter().map(|&i| &games[i as usize]).collect::<Vec<_>>();
    let all = plybyte_conformance::workload::cases(&sampled)?;
    let get = |id: &str| -> R<Query> {
        Ok(all
            .iter()
            .find(|(k, _)| *k == id)
            .ok_or("missing workload case")?
            .1
            .clone())
    };
    let mut qs = vec![
        get("position-start-mainline-all")?,
        get("position-filtered")?,
        get("position-sampled-ply16")?,
        get("position-start-mainline-all")?,
        get("metadata-complex")?,
        get("metadata-year-descending")?,
    ];
    // All exact position cases use mainline-only; explicit not all variations.
    for q in &mut qs {
        if let Some(p) = &mut q.position {
            p.scope = Scope::Mainline;
        }
    }
    let mut e = Expected {
        games: BTreeMap::new(),
        rows: vec![BTreeMap::new(); qs.len()],
        queries: qs,
        high: 0,
    };
    let t = Instant::now();
    for g in games {
        e.insert(g)?;
    }
    let oracle_ns = elapsed(t);
    let initial = checkpoint(db.as_ref(), &e)?;
    // Explicit rollback test changes both a game's mainline and index membership.
    let id = pick(&e, 719);
    let mut g = e.games[&id].clone();
    g.line.moves.clear();
    g.header.mainline_plies = 0;
    db.apply(&[s::put(&g)?], false)?;
    if checkpoint(db.as_ref(), &e)? != initial {
        return Err("rollback changed state".into());
    }
    let mut profiles = Vec::new();
    for (i, (name, writes)) in [
        ("professional", 5),
        ("personal", 20),
        ("editing", 50),
        ("reference", 1),
    ]
    .into_iter()
    .enumerate()
    {
        profiles.push(trace(
            db.as_mut(),
            &mut e,
            name,
            writes,
            steps,
            20261203 + i as u64 * 7919,
        )?);
    }
    let final_hash = checkpoint(db.as_ref(), &e)?;
    // Reuse P1's native two-reader/one-writer trace, now with mainline
    // posting maintenance enabled. Changes are restored by the original harness.
    let concurrent = {
        let games = e.games.values().map(s::put).collect::<R<Vec<_>>>()?;
        s::concurrent_corpus::run(db.as_mut(), &games)?
    };
    if checkpoint(db.as_ref(), &e)? != final_hash {
        return Err("concurrent restore differs".into());
    }

    let compact = root.join("compacted");
    let t = Instant::now();
    let backed = db.compact_backup(&compact)?;
    let reclaimed = if backed { true } else { db.reclaim()? };
    let maintenance_ns = elapsed(t);
    drop(db);
    let original_bytes = s::maintenance::bytes(&root.join("db"))?;
    let read_path = if backed { &compact } else { &root.join("db") };
    let t = Instant::now();
    let (mut ro, native) = s::open_readonly(engine, read_path)?;
    let reopen_ns = elapsed(t);
    if !native || checkpoint(ro.as_ref(), &e)? != final_hash {
        return Err("read-only reopen/compact verification failed".into());
    }
    let readonly_reference = trace(
        ro.as_mut(),
        &mut e,
        "sealed-reference",
        0,
        steps,
        20261203 + 4 * 7919,
    )?;
    drop(ro);
    let compacted_bytes = s::maintenance::bytes(read_path)?;
    println!(
        "{}",
        json!({"engine":engine,"corpus_sha256":sha,"record_count":n,"steps_per_profile":steps,"import_ns":import_ns,"oracle_setup_ns":oracle_ns,"initial_digest":initial,"final_digest":final_hash,"profiles":profiles,"readonly_reference":readonly_reference,"concurrent":concurrent,"maintenance_ns":maintenance_ns,"maintenance_supported":reclaimed,"original_bytes":original_bytes,"compacted_bytes":compacted_bytes,"native_readonly_reopen_ns":reopen_ns,"limitations":"exact mainline positions, flat occurrence keys, no persistent hot caches or all-variation postings; one client, serial trace; native durable commit request, not power loss; oracle excluded from timing"})
    );
    Ok(())
}
