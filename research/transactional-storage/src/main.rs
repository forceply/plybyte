use plybyte_core::*;
use plybyte_transactional_experiments::{self as storage, Change, Store};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
    path::Path,
    time::Instant,
};
type R<T> = storage::Result<T>;

fn tags_game(mut tags: BTreeMap<String, String>, text: &str, i: u64) -> R<Game> {
    let get = |k: &str| tags.get(k).cloned().filter(|s| s != "?");
    let entity = |k: &str| Entity {
        id: None,
        name: get(k),
    };
    let date = get("Date").or_else(|| get("UTCDate")).unwrap_or_default();
    let mut parts = date.split('.');
    let date = PartialDate {
        year: parts.next().and_then(|x| x.parse().ok()),
        month: parts.next().and_then(|x| x.parse().ok()),
        day: parts.next().and_then(|x| x.parse().ok()),
    };
    let fen = get("FEN").unwrap_or_else(|| gigachess::Board::startpos().to_fen());
    let board = gigachess::fen::parse_fen(&fen)?;
    let bytes = gigachess::database::parse_movetext_to_moves2(&fen, text)?;
    let nodes = bytes
        .chunks_exact(2)
        .map(|b| Node {
            word: u16::from_le_bytes([b[0], b[1]]),
            annotation: Annotation {
                before: vec![],
                after: vec![],
                nags: vec![],
            },
            alternatives: vec![],
        })
        .collect::<Vec<_>>();
    let header = Header {
        id: GameId(i),
        white: entity("White"),
        black: entity("Black"),
        event: entity("Event"),
        site: entity("Site"),
        date,
        white_elo: get("WhiteElo").and_then(|x| x.parse().ok()),
        black_elo: get("BlackElo").and_then(|x| x.parse().ok()),
        result: match get("Result").as_deref() {
            Some("1-0") => GameResult::WhiteWin,
            Some("0-1") => GameResult::BlackWin,
            Some("1/2-1/2") => GameResult::Draw,
            Some("*") => GameResult::Unfinished,
            _ => GameResult::Unknown,
        },
        eco: get("ECO"),
        round: get("Round"),
        tags: std::mem::take(&mut tags),
        mainline_plies: nodes.len().try_into()?,
    };
    let start = if header.tags.contains_key("FEN") {
        Start::Fen {
            fen,
            chess960: board.is_chess960(),
        }
    } else {
        Start::Standard
    };
    Ok(Game {
        header,
        start,
        line: Line {
            initial_comments: vec![],
            moves: nodes,
        },
    })
}
fn read_games(n: usize) -> R<Vec<Change>> {
    let mut games = Vec::with_capacity(n);
    let mut tags = BTreeMap::new();
    let mut movetext = String::new();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.starts_with("[Event ") && !tags.is_empty() {
            games.push(storage::put(&tags_game(
                std::mem::take(&mut tags),
                &movetext,
                (games.len() + 1) as u64,
            )?)?);
            movetext.clear();
            if games.len() == n {
                break;
            }
        }
        if line.starts_with('[') && line.ends_with("\"]") {
            let (k, v) = line[1..line.len() - 2]
                .split_once(" \"")
                .ok_or("bad fixture tag")?;
            tags.insert(k.to_owned(), v.replace("\\\"", "\"").replace("\\\\", "\\"));
        } else {
            movetext.push_str(&line);
            movetext.push('\n');
        }
    }
    if games.len() < n && !tags.is_empty() {
        games.push(storage::put(&tags_game(
            tags,
            &movetext,
            (games.len() + 1) as u64,
        )?)?);
    }
    if games.len() != n {
        return Err(format!("expected {n} games, read {}", games.len()).into());
    }
    Ok(games)
}
fn stat(mut samples: Vec<u64>) -> Value {
    samples.sort_unstable();
    let p = |n: usize| samples[(samples.len() * n).div_ceil(100).saturating_sub(1)];
    json!({"samples":samples.len(),"median_ns":p(50),"p95_ns":(samples.len()>=30).then(||p(95)),"p99_ns":(samples.len()>=100).then(||p(99)),"total_ns":samples.iter().sum::<u64>(),"raw_ns":samples})
}
fn measure(f: impl FnOnce() -> R<()>) -> R<u64> {
    let t = Instant::now();
    f()?;
    Ok(t.elapsed().as_nanos().try_into()?)
}
fn file_bytes(path: &Path) -> R<u64> {
    if path.is_dir() {
        let mut n = 0;
        for e in std::fs::read_dir(path)? {
            n += file_bytes(&e?.path())?;
        }
        Ok(n)
    } else {
        Ok(std::fs::metadata(path)?.len())
    }
}
fn query(db: &dyn Store, f: &Filter, offset: usize) -> R<(usize, Vec<GameId>)> {
    let mut found = vec![];
    db.scan(&mut |_, b| {
        let h = storage::decode_header(b)?;
        if plybyte_conformance::filter(&h, f) {
            found.push((h.date.year, h.white_elo, h.id));
        }
        Ok(())
    })?;
    found.sort_unstable_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    Ok((
        found.len(),
        found.iter().skip(offset).take(50).map(|x| x.2).collect(),
    ))
}
fn proc_io() -> Option<u64> {
    std::fs::read_to_string("/proc/self/io")
        .ok()?
        .lines()
        .find_map(|s| s.strip_prefix("write_bytes: ")?.parse().ok())
}
fn run(engine: &str, games: &[Change], root: &Path) -> R<Value> {
    let io_before = proc_io();
    let path = root.join(engine);
    let mut db = storage::open(engine, &path)?;
    let mut metrics = serde_json::Map::new();
    let mut samples = vec![];
    for chunk in games.chunks(500) {
        samples.push(measure(|| db.apply(chunk, true))?);
    }
    metrics.insert("batch_import_500".into(), stat(samples));
    let mut reads = vec![];
    for i in 0..500 {
        let k = (i * 7919) % games.len();
        let Change::Put(id, expected) = &games[k] else {
            unreachable!()
        };
        let expected = storage::decode(expected)?;
        reads.push(measure(|| {
            assert_eq!(storage::decode(&db.get(*id)?.ok_or("missing")?)?, expected);
            Ok(())
        })?);
    }
    metrics.insert("point_read_decode".into(), stat(reads));
    let mut inserts = vec![];
    let mut header = vec![];
    let mut moves = vec![];
    let mut annotations = vec![];
    let mut deletes = vec![];
    let mut rollbacks = vec![];
    for i in 0..100 {
        let Change::Put(_, bytes) = &games[i % games.len()] else {
            unreachable!()
        };
        let mut g = storage::decode(bytes)?;
        g.header.id = GameId(games.len() as u64 + i as u64 + 1);
        let c = storage::put(&g)?;
        inserts.push(measure(|| db.apply(&[c], true))?);
        g.header.white.name = Some("José Иванов".into());
        let c = storage::put(&g)?;
        header.push(measure(|| db.apply(&[c], true))?);
        g.start = Start::Standard;
        g.line = tags_game(BTreeMap::new(), "1. e4 e5 2. Nf3 Nc6 *", 0)?.line;
        g.header.mainline_plies = g.line.moves.len() as u32;
        let c = storage::put(&g)?;
        moves.push(measure(|| db.apply(&[c], true))?);
        let mut variation = tags_game(BTreeMap::new(), "1. d4 d5 *", 0)?.line;
        variation.moves[0]
            .annotation
            .after
            .push("Nested annotation — שלום".into());
        variation.moves[0]
            .alternatives
            .push(tags_game(BTreeMap::new(), "1. c4 e5 *", 0)?.line);
        g.line.moves[0].alternatives.push(variation);
        g.line.moves[0].annotation.nags.push(1);
        let c = storage::put(&g)?;
        annotations.push(measure(|| db.apply(&[c], true))?);
        assert_eq!(
            storage::decode(&db.get(g.header.id)?.ok_or("missing annotation edit")?)?,
            g
        );
        rollbacks.push(measure(|| db.apply(&[Change::Delete(g.header.id)], false))?);
        assert!(db.get(g.header.id)?.is_some());
        deletes.push(measure(|| db.apply(&[Change::Delete(g.header.id)], true))?);
        assert!(db.get(g.header.id)?.is_none());
    }
    for (name, s) in [
        ("single_insert", inserts),
        ("header_edit", header),
        ("mainline_edit", moves),
        ("nested_annotation_edit", annotations),
        ("rollback", rollbacks),
        ("delete", deletes),
    ] {
        metrics.insert(name.into(), stat(s));
    }
    let text = |field, mode, value: &str| Filter::Text {
        field,
        mode,
        value: value.into(),
    };
    let filters = [
        ("broad", Filter::All, 10000),
        (
            "opponent",
            Filter::And(vec![
                text(Field::EitherPlayer, TextMatch::Contains, "a"),
                text(Field::EitherPlayer, TextMatch::Prefix, "b"),
            ]),
            0,
        ),
        (
            "compound",
            Filter::And(vec![
                Filter::Year {
                    min: 2010,
                    max: 2020,
                },
                Filter::EloBoth {
                    min: 1800,
                    max: 2400,
                },
                Filter::Or(vec![
                    text(Field::Eco, TextMatch::Prefix, "B"),
                    Filter::Result(GameResult::Draw),
                ]),
                Filter::Not(Box::new(text(Field::Event, TextMatch::Contains, "bullet"))),
            ]),
            500,
        ),
        (
            "unicode",
            text(Field::EitherPlayer, TextMatch::Contains, "é"),
            0,
        ),
    ];
    let mut fingerprints = BTreeMap::new();
    for (name, f, offset) in filters {
        let mut ss = vec![];
        for _ in 0..5 {
            let t = Instant::now();
            let result = query(db.as_ref(), &f, offset)?;
            ss.push(t.elapsed().as_nanos() as u64);
            fingerprints.insert(name, json!({"count":result.0,"ids":result.1}));
        }
        metrics.insert(format!("scan_query_{name}"), stat(ss));
    }
    let mut digest = Sha256::new();
    let mut count = 0;
    db.scan(&mut |i, b| {
        digest.update(i.0.to_be_bytes());
        digest.update(b);
        count += 1;
        Ok(())
    })?;
    assert_eq!(count, games.len());
    let live_bytes = file_bytes(root)?;
    drop(db);
    let closed_bytes = file_bytes(root)?;
    let db = storage::open(engine, &path)?;
    let Change::Put(id, bytes) = &games[0] else {
        unreachable!()
    };
    assert_eq!(db.get(*id)?.as_ref(), Some(bytes));
    drop(db);
    Ok(
        json!({"engine":engine,"codec":"PBX2","games":count,"durability":if engine=="sqlite-normal"{"WAL NORMAL; excluded from durable comparisons"}else{"requested durable native commits; power-loss equivalence unverified"},"live_bytes":live_bytes,"closed_bytes":closed_bytes,"process_write_bytes":io_before.zip(proc_io()).map(|(a,b)|b.saturating_sub(a)),"fingerprints":fingerprints,"digest":format!("{:x}",digest.finalize()),"metrics":metrics}),
    )
}
fn main() -> R<()> {
    let args = std::env::args().collect::<Vec<_>>();
    let n: usize = args
        .get(1)
        .ok_or("usage: benchmark GAME_COUNT ENGINE,... SCRATCH_DIR < corpus.pgn")?
        .parse()?;
    let engines = args.get(2).ok_or("engines")?;
    let root = Path::new(args.get(3).ok_or("scratch dir")?);
    std::fs::create_dir(root)?; // fail if existing; never overwrite user data
    let t = Instant::now();
    let games = read_games(n)?;
    eprintln!("loaded {n} mainlines in {:?}", t.elapsed());
    let mut reference = None;
    for e in engines.split(',') {
        let result = run(e, &games, root)?;
        if let Some((digest, fp)) = &reference {
            assert_eq!(digest, &result["digest"]);
            assert_eq!(fp, &result["fingerprints"]);
        } else {
            reference = Some((result["digest"].clone(), result["fingerprints"].clone()));
        }
        println!("{}", serde_json::to_string(&result)?);
        // Delete only the exclusively owned path created for this run.
        let path = root.join(e);
        if path.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
    }
    std::fs::remove_dir(root)?;
    Ok(())
}
