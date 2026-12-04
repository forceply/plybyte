//! Durable edit comparison on the verified canonical transport. Each engine
//! gets the same games and edit trace. P1 control indexes mainline only and
//! has no incrementally cached aggregate; this difference is reported.
use plybyte_conformance::{aggregate, canonical::read_records, query, workload::sample_indices};
use plybyte_core::*;
use plybyte_index_lab::Source;
use plybyte_transactional_experiments::{
    self as p1,
    unified_api::{Mutation, MutationStats, UnifiedLab},
    Store,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufReader, Read},
    path::{Path, PathBuf},
    time::Instant,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Stats = BTreeMap<Option<MoveWord>, OpeningStats>;
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn hash(p: &Path) -> R<String> {
    let mut f = File::open(p)?;
    let mut d = Sha256::new();
    let mut b = [0; 65536];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        d.update(&b[..n]);
    }
    Ok(format!("{:x}", d.finalize()))
}
fn total_bytes(p: &Path) -> R<u64> {
    if p.is_file() {
        return Ok(fs::metadata(p)?.len());
    }
    let mut n = 0;
    for e in fs::read_dir(p)? {
        n += total_bytes(&e?.path())?;
    }
    Ok(n)
}
fn merge(to: &mut Stats, from: Stats, add: bool) {
    for (k, v) in from {
        let s = to.entry(k).or_default();
        macro_rules! field {
            ($f:ident) => {
                s.$f = if add {
                    s.$f.checked_add(v.$f)
                } else {
                    s.$f.checked_sub(v.$f)
                }
                .expect("oracle stats delta");
            };
        }
        field!(count);
        field!(white_wins);
        field!(black_wins);
        field!(draws);
        field!(unfinished);
        field!(unknown);
        field!(rating_sum);
        field!(rating_count);
        if s.count == 0 {
            assert_eq!(*s, OpeningStats::default());
            to.remove(&k);
        }
    }
}
fn root_query() -> Query {
    Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    }
}
fn root_contribution(g: &Game, q: &Query, c: &Cancel) -> plybyte_core::Result<Stats> {
    Ok(aggregate(&query(std::slice::from_ref(g), q, c)?))
}
fn metrics(s: MutationStats) -> Value {
    json!({"changed_games":s.changed_games,"header_writes":s.header_writes,"move_writes":s.move_writes,"annotation_writes":s.annotation_writes,"variation_writes":s.variation_writes,"secondary_writes":s.secondary_writes,"summary_builds":s.summary_builds,"summary_writes":s.summary_writes,"fact_writes":s.fact_writes,"posting_writes":s.index.posting_writes,"aggregate_writes":s.index.aggregate_writes,"positions_changed":s.index.positions_changed,"promotions":s.index.promotions,"demotions":s.index.demotions})
}
enum Engine {
    Unified { db: UnifiedLab, sid: SnapshotId },
    Control(Box<dyn Store>),
}
impl Engine {
    fn import(&mut self, games: Vec<Game>, c: &Cancel) -> R<()> {
        match self {
            Self::Unified { db, sid } => {
                let expected: Vec<_> = games.iter().map(|g| g.header.id).collect();
                let (next, ids) =
                    db.apply(*sid, games.into_iter().map(Mutation::Insert).collect(), c)?;
                assert_eq!(ids, expected);
                *sid = next;
            }
            Self::Control(db) => {
                let changes = games.iter().map(p1::put).collect::<p1::Result<Vec<_>>>()?;
                db.import_fresh(&changes)?;
            }
        }
        Ok(())
    }
    fn get(&self, id: GameId) -> R<Option<Game>> {
        match self {
            Self::Unified { db, .. } => Ok(db.read(|p, c| match p.game(id, c) {
                Ok(g) => Ok(Some(g)),
                Err(Error::NotFound) => Ok(None),
                Err(e) => Err(e),
            })?),
            Self::Control(db) => db.get(id)?.map(|b| p1::decode(&b)).transpose(),
        }
    }
    fn edit(&mut self, old: Option<&Game>, new: Option<&Game>, c: &Cancel) -> R<(u64, Value)> {
        let t = Instant::now();
        match self {
            Self::Unified { db, sid } => {
                let m = match (old, new) {
                    (None, Some(g)) => Mutation::Insert(g.clone()),
                    (Some(_), Some(g)) => Mutation::Replace(g.clone()),
                    (Some(g), None) => Mutation::Delete(g.header.id),
                    _ => return Err("empty edit".into()),
                };
                let (next, ids, s) = db.apply_measured(*sid, vec![m], c)?;
                let elapsed = ns(t);
                *sid = next;
                if old.is_none() {
                    assert_eq!(ids, vec![new.unwrap().header.id]);
                }
                Ok((elapsed, metrics(s)))
            }
            Self::Control(db) => {
                let change = if let Some(g) = new {
                    p1::put(g)?
                } else {
                    p1::Change::Delete(old.ok_or("empty edit")?.header.id)
                };
                db.apply(&[change], true)?;
                Ok((ns(t), Value::Null))
            }
        }
    }
    fn check_root(&self, q: &Query, expected: &Stats, c: &Cancel, full_control: bool) -> R<()> {
        match self {
            Self::Unified { db, .. } => {
                assert_eq!(db.read(|p, c| p.aggregate(q, c))?, *expected);
            }
            Self::Control(db) if full_control => {
                let mut stats = Stats::new();
                let mut last = None;
                let mut first = Vec::new();
                p1::position_keys::visit(db.as_ref(), &Start::Standard, &mut |h| {
                    c.check()?;
                    if last != Some(h.game) {
                        last = Some(h.game);
                        first.push(h);
                    }
                    Ok(())
                })?;
                // Do not nest a native read transaction inside the index cursor.
                for h in first {
                    c.check()?;
                    let game = p1::decode(&db.get(h.game)?.ok_or("stale root posting")?)?;
                    let rows = query(std::slice::from_ref(&game), q, c)?;
                    assert_eq!(rows.len(), 1);
                    assert_eq!(rows[0].hits[0], h);
                    merge(&mut stats, aggregate(&rows), true);
                }
                assert_eq!(&stats, expected);
            }
            _ => {}
        }
        Ok(())
    }
}
fn apply(
    engine: &mut Engine,
    old: Option<&Game>,
    new: Option<&Game>,
    kind: &str,
    expected: &mut Stats,
    q: &Query,
    c: &Cancel,
    out: &mut BTreeMap<String, Vec<Value>>,
) -> R<()> {
    if let Some(g) = old {
        merge(expected, root_contribution(g, q, c)?, false);
    }
    if let Some(g) = new {
        merge(expected, root_contribution(g, q, c)?, true);
    }
    let (elapsed, stats) = engine.edit(old, new, c)?;
    let id = old.or(new).ok_or("empty change")?.header.id;
    assert_eq!(engine.get(id)?.as_ref(), new);
    if !stats.is_null() {
        if kind == "header" {
            assert_eq!(stats["move_writes"], 0);
            assert_eq!(stats["posting_writes"], 0);
            assert_eq!(stats["aggregate_writes"], 0);
        }
        if kind == "annotation" {
            assert_eq!(stats["header_writes"], 0);
            assert_eq!(stats["move_writes"], 0);
            assert_eq!(stats["posting_writes"], 0);
            assert_eq!(stats["aggregate_writes"], 0);
        }
        if kind == "rating" {
            assert_eq!(stats["move_writes"], 0);
            assert_eq!(stats["posting_writes"], 0);
        }
        if kind == "variation" {
            assert_eq!(stats["move_writes"], 0);
        }
    }
    engine.check_root(q, expected, c, false)?;
    out.entry(kind.into())
        .or_default()
        .push(json!({"ns":elapsed,"game_id":id,"records":stats}));
    Ok(())
}
fn main() -> R<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["native-version"] {
        let v = heed::lmdb_version();
        println!("{}.{}.{}", v.major, v.minor, v.patch);
        return Ok(());
    }
    if args.len() != 5 {
        return Err("usage: mutable_bench engine jsonl count scratch map-MiB".into());
    }
    let name = &args[0];
    let corpus = Path::new(&args[1]);
    let n: u64 = args[2].parse()?;
    let root = PathBuf::from(&args[3]);
    fs::create_dir(&root)?;
    let map: usize = args[4]
        .parse::<usize>()?
        .checked_mul(1024 * 1024)
        .ok_or("map overflow")?;
    let path = root.join("db");
    let corpus_sha = hash(corpus)?;
    let c = Cancel::default();
    let q = root_query();
    let mut engine = if name == "unified" {
        let db = UnifiedLab::open_with_map(&path, &root, Some([61; 16]), map)?;
        let sid = db.read(|p, _| Ok(p.id()))?;
        Engine::Unified { db, sid }
    } else {
        Engine::Control(p1::open(name, &path)?)
    };
    let t = Instant::now();
    let mut count = 0u64;
    let mut plies = 0u64;
    let mut expected = Stats::new();
    let mut sample = Vec::new();
    let wanted: BTreeSet<_> = sample_indices(n).into_iter().map(|i| i + 1).collect();
    let mut batch = Vec::with_capacity(512);
    read_records(BufReader::new(File::open(corpus)?), &c, |g| {
        count += 1;
        assert_eq!(g.header.id.0, count);
        plies += u64::from(g.header.mainline_plies);
        merge(&mut expected, root_contribution(&g, &q, &c)?, true);
        if wanted.contains(&count)
            && g.line.moves.len() >= 2
            && g.start
                .board()?
                .legal_moves()
                .into_iter()
                .any(|m| m.word() != g.line.moves[0].word)
        {
            sample.push(g.clone());
        }
        batch.push(g);
        if batch.len() == 512 {
            engine.import(std::mem::take(&mut batch), &c).map_err(io)?;
        }
        Ok(())
    })?;
    if !batch.is_empty() {
        engine.import(batch, &c)?;
    }
    assert_eq!(count, n);
    if let Engine::Control(db) = &mut engine {
        db.finish_import()?;
    }
    let import_ns = ns(t);
    let bytes_initial = total_bytes(&root)?;
    engine.check_root(&q, &expected, &c, false)?;
    let mut samples = BTreeMap::new();
    let mut next = n.checked_add(1).ok_or("id overflow")?;
    for (i, base) in sample.into_iter().take(30).enumerate() {
        let mut g = base.clone();
        let old = g.clone();
        g.header.event.name = Some(format!("PlyByte qualification edit {i}"));
        apply(
            &mut engine,
            Some(&old),
            Some(&g),
            "header",
            &mut expected,
            &q,
            &c,
            &mut samples,
        )?;
        let old = g.clone();
        g.line
            .initial_comments
            .push(format!("Qualification comment {i} — Ω"));
        apply(
            &mut engine,
            Some(&old),
            Some(&g),
            "annotation",
            &mut expected,
            &q,
            &c,
            &mut samples,
        )?;
        let old = g.clone();
        g.header.white_elo = Some(if g.header.white_elo == Some(2450) {
            2451
        } else {
            2450
        });
        apply(
            &mut engine,
            Some(&old),
            Some(&g),
            "rating",
            &mut expected,
            &q,
            &c,
            &mut samples,
        )?;
        let old = g.clone();
        let board = g.start.board()?;
        if let Some(m) = board
            .legal_moves()
            .into_iter()
            .find(|m| m.word() != g.line.moves[0].word)
        {
            g.line.moves[0].alternatives.push(Line {
                initial_comments: vec![],
                moves: vec![Node {
                    word: m.word(),
                    annotation: Annotation {
                        before: vec![],
                        after: vec![],
                        nags: vec![],
                    },
                    alternatives: vec![],
                }],
            });
            apply(
                &mut engine,
                Some(&old),
                Some(&g),
                "variation",
                &mut expected,
                &q,
                &c,
                &mut samples,
            )?;
        }
        let old = g.clone();
        g.line.moves.pop();
        g.header.mainline_plies = g.line.moves.len() as u32;
        apply(
            &mut engine,
            Some(&old),
            Some(&g),
            "mainline",
            &mut expected,
            &q,
            &c,
            &mut samples,
        )?;
        apply(
            &mut engine,
            Some(&g),
            Some(&base),
            "restore",
            &mut expected,
            &q,
            &c,
            &mut samples,
        )?;
        // Temporary test mutation, not duplicated corpus scale.
        let mut inserted = plybyte_conformance::sample_game();
        inserted.header.id = GameId(next);
        next += 1;
        inserted.header.event.name = Some(format!("Ephemeral edit fixture {i}"));
        apply(
            &mut engine,
            None,
            Some(&inserted),
            "insert",
            &mut expected,
            &q,
            &c,
            &mut samples,
        )?;
        apply(
            &mut engine,
            Some(&inserted),
            None,
            "delete",
            &mut expected,
            &q,
            &c,
            &mut samples,
        )?;
    }
    assert_eq!(samples.get("mainline").map(Vec::len), Some(30));
    // Full root check on controls is expensive and outside edit timing.
    engine.check_root(&q, &expected, &c, true)?;
    match engine {
        Engine::Unified { db, .. } => db.close(),
        Engine::Control(db) => drop(db),
    }
    let bytes_final = total_bytes(&root)?;
    let v = heed::lmdb_version();
    let native_version = format!("{}.{}.{}", v.major, v.minor, v.patch);
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "engine":name,"native_lmdb":native_version,
            "canonical_sha256":corpus_sha,"games":n,"mainline_plies":plies,"import_ns":import_ns,
            "initial_physical_bytes_including_side_files":bytes_initial,"final_physical_bytes_including_side_files":bytes_final,
            "samples":samples,"root_aggregate":expected.into_iter().collect::<Vec<_>>(),
            "scope":if name=="unified"{"all-variation positions, metadata/dedup and incremental aggregate"}else{"P1 mainline positions and metadata/dedup; no cached aggregate"},
            "durability":"native default LMDB commit or SQLite FULL; all edit results checked; common root aggregate verified; no physical power-loss claim"
        }))?
    );
    Ok(())
}
