//! Matched native advanced-search qualification. No second chess matcher.
use plybyte_core::*;
use plybyte_index_lab::advanced::{
    parse_fragment, records::Ending, CompiledFragment, FragmentQuery, MoveNumbering,
};
use plybyte_index_lab::Source;
use plybyte_transactional_experiments::unified_api::{
    FragmentDiagnostics, Mutation, SummaryMode, UnifiedLab,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
    time::Instant,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAP: usize = 32 * 1024 * 1024 * 1024;
fn ns(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}
fn version() -> String {
    let v = heed::lmdb_version();
    format!("{}.{}.{}", v.major, v.minor, v.patch)
}
fn create(a: &[String]) -> R<()> {
    let path = Path::new(&a[2]);
    let summary = SummaryMode::profile(&a[4])?;
    // A compressed canonical stream avoids a multi-GB expanded input
    // copy on hosted scale runners. Every child exit is checked before
    // compacting or reporting a successful construction.
    struct Decoder(Option<std::process::Child>);
    impl Drop for Decoder {
        fn drop(&mut self) {
            if let Some(mut p) = self.0.take() {
                let _ = p.kill();
                let _ = p.wait();
            }
        }
    }
    let mut decoder = Decoder(None);
    let input: Box<dyn BufRead> = if a[3].ends_with(".zst") {
        let mut p = std::process::Command::new("zstd")
            .args(["-dc", "--", &a[3]])
            .stdout(std::process::Stdio::piped())
            .spawn()?;
        let stdout = p.stdout.take().ok_or("decoder stdout")?;
        decoder.0 = Some(p);
        Box::new(BufReader::new(stdout))
    } else {
        Box::new(BufReader::new(File::open(&a[3])?))
    };
    let timer = Instant::now();
    let db =
        UnifiedLab::create_summary_profile(path, path.parent().unwrap(), [40; 16], MAP, summary)?;
    let c = Cancel::default();
    let mut sid = db.read(|p, _| Ok(p.id()))?;
    let mut batch = vec![];
    let mut count = 0u64;
    let mut builds = 0u64;
    let mut writes = 0u64;
    let mut commit = |batch: &mut Vec<Mutation>| -> R<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let (next, ids, stats) = db.apply_measured(sid, std::mem::take(batch), &c)?;
        assert_eq!(
            ids,
            (count + 1..=count + ids.len() as u64)
                .map(GameId)
                .collect::<Vec<_>>()
        );
        count += ids.len() as u64;
        sid = next;
        builds += stats.summary_builds;
        writes += stats.summary_writes;
        Ok(())
    };
    let mut ordinal = 0u64;
    for line in input.lines() {
        let g: Game = serde_json::from_str(&line?)?;
        ordinal += 1;
        assert_eq!(g.header.id, GameId(ordinal));
        batch.push(Mutation::Insert(g));
        if batch.len() == 512 {
            commit(&mut batch)?;
        }
    }
    if let Some(mut p) = decoder.0.take() {
        if !p.wait()?.success() {
            return Err("zstd input failed".into());
        }
    }
    commit(&mut batch)?;
    assert_eq!(count, ordinal);
    let build_ns = ns(timer);
    let summary_bytes = db.read(|p, _| p.summary_bytes())?;
    let copy = path.with_extension("compact");
    let compact_ns = Instant::now();
    let physical = db.compact_copy(&copy)?;
    let compact_ns = ns(compact_ns);
    db.close();
    // The benchmark queries the compacted authoritative file, not an in-memory
    // model. Fresh lock files are created at each path.
    let sealed = UnifiedLab::open_readonly(&copy, path.parent().unwrap(), MAP)?;
    assert_eq!(sealed.read(|p, _| Ok(p.id()))?, sid);
    let summary_physical_bytes = sealed.read(|p, _| p.summary_physical_bytes())?;
    let table_physical_bytes = sealed.read(|p, _| p.physical_table_bytes())?;
    let (early_covered, early_bytes) = sealed.read(|p, _| p.early_extension_stats())?;
    sealed.close();
    println!(
        "{}",
        json!({"snapshot":sid,"games":count,"profile":a[4],"native_version":version(),"build_ns":build_ns,"physical_bytes":physical,"compact_ns":compact_ns,"summary_bytes":summary_bytes,"summary_physical_bytes":summary_physical_bytes,"table_physical_bytes":table_physical_bytes,"early_covered":early_covered,"early_bytes":early_bytes,"summary_builds":builds,"summary_writes":writes,"compact_path":copy})
    );
    Ok(())
}
fn query(a: &[String]) -> R<()> {
    let db_path = Path::new(&a[2]);
    let req: Value = serde_json::from_reader(File::open(&a[3])?)?;
    let q = &req["query"];
    let auto = req["plan"] == "auto";
    let prune = if auto {
        true
    } else if req["plan"] == "direct" {
        false
    } else {
        SummaryMode::profile(req["profile"].as_str().ok_or("profile")?)? != SummaryMode::Off
    };
    let profiled = req["profiled"] == true;
    let verify_hits = req["verify_hits"] == true || req["occurrences"] == "all";
    let occurrences = if req["occurrences"] == "all" {
        Occurrences::All
    } else {
        Occurrences::FirstPerGame
    };
    let after = req["after"].as_u64().unwrap_or(0);
    let prefix_plies = req["prefix_plies"]
        .as_u64()
        .map(usize::try_from)
        .transpose()?;
    let workers = usize::try_from(req["workers"].as_u64().ok_or("workers")?)?;
    if ![1, 4].contains(&workers) || req["exact_total"] != true {
        return Err("unsupported operation".into());
    }
    let txt = |k: &str| q[k].as_str().unwrap_or("");
    let num = |k: &str, d: u16| -> R<u16> {
        Ok(q[k].as_u64().map(u16::try_from).transpose()?.unwrap_or(d))
    };
    let pattern = match txt("pattern") {
        "" => None,
        "queenless" => Some(plybyte_index_lab::Pattern {
            material: vec![
                plybyte_index_lab::MaterialRange {
                    color: 0,
                    role: 4,
                    min: 0,
                    max: 0,
                },
                plybyte_index_lab::MaterialRange {
                    color: 1,
                    role: 4,
                    min: 0,
                    max: 0,
                },
            ],
            ..Default::default()
        }),
        "no-white-rook" => Some(plybyte_index_lab::Pattern {
            material: vec![plybyte_index_lab::MaterialRange {
                color: 0,
                role: 3,
                min: 0,
                max: 0,
            }],
            ..Default::default()
        }),
        "white-e4-pawns" => Some(plybyte_index_lab::Pattern {
            pawns: [Some(0x000000001000ef00), None],
            ..Default::default()
        }),
        "eight-white-pawns" => Some(plybyte_index_lab::Pattern {
            material: vec![plybyte_index_lab::MaterialRange {
                color: 0,
                role: 0,
                min: 8,
                max: 8,
            }],
            ..Default::default()
        }),
        _ => return Err("unregistered material/pawn pattern".into()),
    };
    if pattern.is_some()
        && q.as_object()
            .ok_or("query object")?
            .keys()
            .any(|k| !matches!(k.as_str(), "id" | "pattern" | "variations"))
    {
        return Err("material/pawn control supports only scope and occurrence options".into());
    }
    let f = if pattern.is_none() {
        if req["shared_query"] == true {
            let shared_fragment = |text: &str| -> R<plybyte_index_lab::advanced::SharedFragment> {
                Ok(plybyte_index_lab::advanced::SharedFragment {
                    men: parse_fragment(text)?.0,
                })
            };
            Some(CompiledFragment::new_shared(
                &plybyte_index_lab::advanced::SharedPositionQuery {
                    look_for: shared_fragment(txt("look"))?,
                    or: shared_fragment(txt("or"))?,
                    exclude: shared_fragment(txt("exclude"))?,
                    mirror_horizontal: txt("mirror").contains('h'),
                    mirror_vertical: txt("mirror").contains('v'),
                    first: num("first", 1)?,
                    last: num("last", 40)?,
                    length: num("length", 1)?,
                    numbering: if txt("numbering") == "relative" {
                        MoveNumbering::Relative
                    } else {
                        MoveNumbering::Fen
                    },
                    include_variations: q["variations"] == true,
                    sacrifice: false,
                },
            )?)
        } else {
            Some(CompiledFragment::new(FragmentQuery {
                look_for: parse_fragment(txt("look"))?,
                either: parse_fragment(txt("or"))?,
                exclude: parse_fragment(txt("exclude"))?,
                horizontal: txt("mirror").contains('h'),
                vertical: txt("mirror").contains('v'),
                first: num("first", 1)?,
                last: num("last", 40)?,
                length: num("length", 1)?,
                numbering: if txt("numbering") == "relative" {
                    MoveNumbering::Relative
                } else {
                    MoveNumbering::Fen
                },
                scope: if q["variations"] == true {
                    Scope::AllVariations
                } else {
                    Scope::Mainline
                },
            })?)
        }
    } else {
        None
    };
    let mut filters = vec![];
    if let Some(n) = q["elo_min"].as_u64() {
        filters.push(Filter::EloBoth {
            min: u16::try_from(n)?,
            max: u16::MAX,
        });
    }
    if let Some(r) = q["result"].as_str() {
        if r != "1/2" {
            return Err("result not registered".into());
        }
        filters.push(Filter::Result(GameResult::Draw));
    }
    let filter = if filters.is_empty() {
        Filter::All
    } else {
        Filter::And(filters)
    };
    let endings = match txt("ending") {
        "" => vec![],
        "mate" => vec![Ending::Mate],
        "check" => vec![Ending::Check],
        "stalemate" => vec![Ending::Stalemate],
        _ => return Err("ending".into()),
    };
    let scope = txt("records");
    if !["", "games", "all", "analysis"].contains(&scope) {
        return Err("scope".into());
    }
    use plybyte_index_lab::advanced::records::{CompiledMetadata, Criteria, RecordScope};
    let scope = match scope {
        "analysis" => RecordScope::Analysis,
        "all" => RecordScope::GamesAndAnalysis,
        _ => RecordScope::Games,
    };
    let metadata = CompiledMetadata::new(Criteria {
        scope,
        endings,
        ..Default::default()
    })?;
    let db = UnifiedLab::open_readonly(db_path, db_path.parent().unwrap(), MAP)?;
    let timer = Instant::now();
    let (sid, high, scope_empty) = db.read(|p, c| {
        Ok((
            p.id(),
            p.high_water()?,
            pattern.is_none() && p.fragment_scope_empty(&metadata, c)?,
        ))
    })?;
    let limit = usize::try_from(req["limit"].as_u64().unwrap_or(0))?;
    let per = (high / (workers as u64) + u64::from(high % (workers as u64) != 0)).max(1);
    // Fixed ID ranges, same sealed immutable snapshot; chunks keep the
    // normal native read-lease limits in force even on million-game runs.
    // The empty scope proof is obtained in the same sealed generation
    // as the range plan. Avoid worker startup for a proved empty scope.
    let all = if scope_empty {
        (0..workers)
            .filter(|worker| (*worker as u64) * per + 1 <= high)
            .map(|_| {
                (
                    Vec::new(),
                    FragmentDiagnostics::default(),
                    format!("{:x}", Sha256::digest([])),
                    0,
                )
            })
            .collect()
    } else {
        std::thread::scope(
            |threads| -> R<Vec<(Vec<u64>, FragmentDiagnostics, String, u64)>> {
                let mut handles = vec![];
                for worker in 0..workers {
                    let lo = (worker as u64) * per + 1;
                    let hi = high.min((worker as u64 + 1) * per);
                    if lo > hi {
                        continue;
                    }
                    let db = &db;
                    let f = &f;
                    let pattern = &pattern;
                    let filter = &filter;
                    let metadata = &metadata;
                    handles.push(threads.spawn(move || -> Result<_> {
                        let mut ids = vec![];
                        let mut total = FragmentDiagnostics::default();
                        let mut digest = Sha256::new();
                        let mut hit_count = 0u64;
                        let mut begin = lo;
                        while begin <= hi {
                            let end = hi.min(begin + 24999);
                            let d = db.read(|p, c| {
                                if p.id() != sid {
                                    return Err(Error::Conflict);
                                }
                                let visitor = |id: GameId, hits: Vec<Hit>| {
                                    if id.0 > after && (limit == 0 || ids.len() < limit) {
                                        ids.push(id.0);
                                    }
                                    if verify_hits {
                                        digest.update(id.0.to_le_bytes());
                                        digest.update((hits.len() as u64).to_le_bytes());
                                        for h in hits {
                                            hit_count += 1;
                                            digest.update(h.ply.to_le_bytes());
                                            digest.update((h.variation.len() as u64).to_le_bytes());
                                            for p in h.variation {
                                                digest.update(p.to_le_bytes());
                                            }
                                            digest.update(
                                                h.next
                                                    .map_or(0u32, |n| u32::from(n) + 1)
                                                    .to_le_bytes(),
                                            );
                                        }
                                    }
                                    Ok(())
                                };
                                if let Some(pattern) = pattern {
                                    p.pattern_visit_range(
                                        pattern,
                                        if q["variations"] == true {
                                            Scope::AllVariations
                                        } else {
                                            Scope::Mainline
                                        },
                                        occurrences,
                                        prune,
                                        (GameId(begin), GameId(end)),
                                        profiled,
                                        c,
                                        visitor,
                                    )
                                } else if auto {
                                    p.fragment_visit_auto(
                                        f.as_ref().unwrap(),
                                        filter,
                                        metadata,
                                        occurrences,
                                        Some((GameId(begin), GameId(end))),
                                        c,
                                        profiled,
                                        visitor,
                                    )
                                } else {
                                    p.fragment_visit_range_profiled(
                                        f.as_ref().unwrap(),
                                        filter,
                                        metadata,
                                        occurrences,
                                        prune,
                                        Some((GameId(begin), GameId(end))),
                                        c,
                                        profiled,
                                        prefix_plies,
                                        visitor,
                                    )
                                }
                            })?;
                            total.merge(d);
                            begin = end + 1;
                        }
                        Ok((ids, total, format!("{:x}", digest.finalize()), hit_count))
                    }));
                }
                let mut out = vec![];
                for h in handles {
                    out.push(h.join().map_err(|_| "query worker panicked")??);
                }
                Ok(out)
            },
        )?
    };
    let mut ids = vec![];
    let mut d = FragmentDiagnostics::default();
    let mut digests = vec![];
    let mut hit_count = 0;
    let mut occurrence_ranges = vec![];
    for (worker, (v, x, h, n)) in all.into_iter().enumerate() {
        ids.extend(v);
        d.merge(x);
        occurrence_ranges.push(json!({"lo":worker as u64*per+1,"hi":high.min((worker as u64+1)*per),"hits":n,"sha256":h}));
        digests.push(h);
        hit_count += n;
    }
    if limit != 0 {
        ids.truncate(limit);
    }
    let total = d.matches;
    let query_ns = ns(timer);
    db.close();
    println!(
        "{}",
        json!({"query_id":q["id"],"complete":true,"failed":0,"matches":total,"ids":ids,"query_ns":query_ns,"empty_scope_proof":scope_empty,"workers":workers,"native_version":version(),"snapshot":sid,"candidates":d.candidates,"replayed":d.bodies,"summary_reads":d.summaries,"header_reads":d.headers,"header_projections":d.header_projections,"positions":d.work.positions_tested,"moves":d.work.moves_replayed,"profiled":profiled,"prefix_plies":prefix_plies,"after":after,"verify_hits":verify_hits,"occurrence_digests":if verify_hits{Some(digests)}else{None},"hit_count":hit_count,"occurrence_ranges":occurrence_ranges,"prefix_matches":d.prefix_matches,"prefix_rejections":d.prefix_rejections,"plan":{"automatic":auto,"direct_ranges":d.direct_ranges,"summary_ranges":d.summary_ranges,"metadata_ranges":d.metadata_ranges,"terminal_ranges":d.terminal_ranges,"temporal_ranges":d.temporal_ranges,"pattern_ranges":d.pattern_ranges},"stage_ns":{"planning":d.planning_ns,"header":d.header_ns,"summary_get":d.summary_get_ns,"summary_filter":d.summary_filter_ns,"body":d.body_ns,"replay":d.replay_ns,"result":d.result_ns,"prefix":d.prefix_ns}})
    );
    Ok(())
}
/// Durable incremental edit screen on an actual built native database. The
/// extra record is removed at the end of each repetition; IDs are never reused.
fn mutation_screen(a: &[String]) -> R<()> {
    let path = Path::new(&a[2]);
    let repetitions: usize = a[3].parse()?;
    if repetitions == 0 || repetitions > 100 {
        return Err("repetitions".into());
    }
    let db = UnifiedLab::open_with_map(path, path.parent().unwrap(), None, MAP)?;
    let c = Cancel::default();
    let mut sid = db.read(|p, _| Ok(p.id()))?;
    let before = db.physical_bytes();
    let fixtures = plybyte_conformance::fixtures::semantic_games()?;
    let mut rows = vec![];
    let mut apply = |case: &str, changes: Vec<Mutation>| -> R<Vec<GameId>> {
        let t = Instant::now();
        let (next, ids, stats) = db.apply_measured(sid, changes, &c)?;
        let elapsed = ns(t);
        sid = next;
        if matches!(case, "annotation" | "metadata") {
            assert_eq!(
                (
                    stats.summary_builds,
                    stats.summary_writes,
                    stats.move_writes
                ),
                (0, 0, 0)
            );
        }
        rows.push(json!({"case":case,"ns":elapsed,"summary_builds":stats.summary_builds,"summary_writes":stats.summary_writes,"move_writes":stats.move_writes,"posting_writes":stats.index.posting_writes}));
        Ok(ids)
    };
    for i in 0..repetitions {
        let mut g = fixtures[0].clone();
        let ids = apply("insert", vec![Mutation::Insert(g.clone())])?;
        g.header.id = ids[0];
        g.line.initial_comments.push(format!("edit {i}"));
        apply("annotation", vec![Mutation::Replace(g.clone())])?;
        g.header.event.name = Some(format!("event {i}"));
        apply("metadata", vec![Mutation::Replace(g.clone())])?;
        g.line.moves[0].alternatives.clear();
        apply("variation", vec![Mutation::Replace(g.clone())])?;
        g.line.moves.truncate(1);
        g.header.mainline_plies = 1;
        apply("mainline", vec![Mutation::Replace(g.clone())])?;
        let mut p = fixtures[4].clone();
        p.header.id = g.header.id;
        apply("promotion-start", vec![Mutation::Replace(p.clone())])?;
        p.line.moves[0].word = p.line.moves[0].alternatives.last().unwrap().moves[0].word;
        p.line.moves[0].alternatives.clear();
        apply("promotion", vec![Mutation::Replace(p.clone())])?;
        db.read(|pin, c| {
            assert_eq!(pin.game(g.header.id, c)?, p);
            Ok(())
        })?;
        apply("delete", vec![Mutation::Delete(g.header.id)])?;
        db.read(|pin, c| {
            assert!(matches!(pin.game(g.header.id, c), Err(Error::NotFound)));
            Ok(())
        })?;
    }
    let after = db.physical_bytes();
    db.close();
    println!(
        "{}",
        json!({"native_version":version(),"repetitions":repetitions,"before_allocated_bytes":before,"after_allocated_bytes":after,"samples":rows})
    );
    Ok(())
}
fn typed_scope(a: &[String]) -> R<()> {
    use plybyte_core::records::{PlayableRecord, RecordScope};
    use plybyte_index_lab::advanced::records::{
        Bounds, CompiledMetadata, Criteria, EloMode, EloRange,
    };
    let path = Path::new(&a[2]);
    let records: Vec<PlayableRecord> = serde_json::from_reader(File::open(&a[3])?)?;
    let db = UnifiedLab::create_profile(
        path,
        path.parent().unwrap(),
        [32; 16],
        64 * 1024 * 1024,
        true,
    )?;
    let sid = db.read(|p, _| Ok(p.id()))?;
    let (sid, ids, _) = db.apply_measured(
        sid,
        records
            .iter()
            .cloned()
            .map(Mutation::InsertRecord)
            .collect(),
        &Cancel::default(),
    )?;
    let f = CompiledFragment::new(FragmentQuery {
        look_for: parse_fragment("Pe4")?,
        ..Default::default()
    })?;
    let mut results = vec![];
    db.read(|p, c| {
        assert_eq!(p.verify(c)?, 2);
        for (record, id) in records.iter().zip(&ids) {
            let mut record = record.clone();
            record.game.header.id = *id;
            assert_eq!(p.playable_record(*id, c)?, record);
        }
        for prune in [false, true] {
            for (scope, want) in [
                (RecordScope::Games, vec![1]),
                (RecordScope::Analysis, vec![2]),
                (RecordScope::GamesAndAnalysis, vec![1, 2]),
            ] {
                for elo in [false, true] {
                    let m = CompiledMetadata::new(Criteria {
                        scope,
                        elo: elo.then_some(EloRange {
                            range: Bounds {
                                min: Some(2000),
                                max: None,
                            },
                            mode: EloMode::One,
                        }),
                        ..Default::default()
                    })?;
                    let mut found = vec![];
                    p.fragment_visit_scoped(
                        &f,
                        &Filter::All,
                        &m,
                        Occurrences::All,
                        prune,
                        c,
                        |id, _| {
                            found.push(
                                p.playable_record(id, c)?
                                    .attributes
                                    .source_record
                                    .unwrap()
                                    .0,
                            );
                            Ok(())
                        },
                    )?;
                    let expected = if elo {
                        want.iter().copied().filter(|&i| i == 1).collect()
                    } else {
                        want.clone()
                    };
                    assert_eq!(found, expected);
                    results.push(
                        json!({"scope":format!("{scope:?}"),"elo":elo,"prune":prune,"ids":found}),
                    );
                }
            }
        }
        assert_eq!(p.id(), sid);
        Ok(())
    })?;
    db.close();
    println!(
        "{}",
        json!({"native_version":version(),"passed":true,"cases":results})
    );
    Ok(())
}
fn fixture_jsonl(a: &[String]) -> R<()> {
    use std::io::Write;
    let mut file = std::io::BufWriter::new(File::create(&a[2])?);
    for g in plybyte_conformance::fixtures::semantic_games()? {
        serde_json::to_writer(&mut file, &g)?;
        writeln!(file)?;
    }
    file.flush()?;
    Ok(())
}
fn exact_regression(a: &[String]) -> R<()> {
    let path = Path::new(&a[2]);
    let db = UnifiedLab::open_readonly(path, path.parent().unwrap(), MAP)?;
    let root = Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::Mainline,
            occurrences: Occurrences::FirstPerGame,
        }),
        sort: Sort::Id,
    };
    let first = PageRequest {
        limit: 25,
        after: None,
        exact_total: true,
    };
    let mut cases = vec![];
    let mut qs = vec![("root", root.clone())];
    let g = db.read(|p, c| p.game(GameId(1), c))?;
    let mut b = g.start.board()?;
    for (i, n) in g.line.moves.iter().take(12).enumerate() {
        let m = gigachess::Move::from_word(n.word);
        if m.is_null() {
            break;
        }
        b.play(m).map_err(|_| "illegal fixture move")?;
        if i == 0 || i == 11 {
            let start = Start::Board96(b.to_board96().map_err(|e| format!("{e:?}"))?.to_vec());
            let mut q = root.clone();
            q.position.as_mut().unwrap().position = Position::Exact(start);
            qs.push((
                if i == 0 {
                    "first-move"
                } else {
                    "deep-position"
                },
                q,
            ));
        }
    }
    for (name, q) in qs {
        let reference = db.read(|p, c| p.page(&q, &first, c))?;
        let aggregate = db.read(|p, c| p.aggregate(&q, c))?;
        let mut page_ns = vec![];
        let mut aggregate_ns = vec![];
        for _ in 0..30 {
            let t = Instant::now();
            let page = db.read(|p, c| p.page(&q, &first, c))?;
            page_ns.push(ns(t));
            assert_eq!(page, reference);
            let t = Instant::now();
            let stats = db.read(|p, c| p.aggregate(&q, c))?;
            aggregate_ns.push(ns(t));
            assert_eq!(stats, aggregate);
        }
        let bytes =
            serde_json::to_vec(&(reference.clone(), aggregate.into_iter().collect::<Vec<_>>()))?;
        cases.push(json!({"case":name,"page_ns":page_ns,"aggregate_ns":aggregate_ns,"total":reference.exact_total,"sha256":format!("{:x}",Sha256::digest(bytes))}));
    }
    db.close();
    println!("{}", json!({"cases":cases}));
    Ok(())
}
fn repeated_edits(a: &[String]) -> R<()> {
    let path = Path::new(&a[2]);
    let db = UnifiedLab::open_with_map(path, path.parent().unwrap(), None, MAP)?;
    let c = Cancel::default();
    let (mut sid, originals) = db.read(|p, c| {
        Ok((
            p.id(),
            (1..=128)
                .map(|i| p.game(GameId(i), c))
                .collect::<Result<Vec<_>>>()?,
        ))
    })?;
    let initial = std::fs::metadata(path)?.len();
    let mut cases = vec![];
    for (kind, batch, rounds) in [
        ("rating", 1, 30),
        ("annotation", 1, 30),
        ("rating-batch", 16, 12),
        ("rating-batch", 128, 12),
    ] {
        let mut samples = vec![];
        for i in 0..rounds {
            let mut updates = vec![];
            for g in originals.iter().take(batch) {
                let mut next = g.clone();
                if i % 2 == 0 {
                    if kind == "annotation" {
                        next.line.initial_comments.push("Repeated edit".into());
                    } else {
                        next.header.white_elo = Some(if g.header.white_elo == Some(2000) {
                            2001
                        } else {
                            2000
                        });
                    }
                }
                updates.push(Mutation::Replace(next));
            }
            let start = Instant::now();
            let (next, _, m) = db.apply_measured(sid, updates, &c)?;
            let elapsed = ns(start);
            sid = next;
            assert_eq!(m.move_writes, 0);
            assert_eq!(m.index.posting_writes, 0);
            assert_eq!(m.summary_writes, 0);
            samples.push(json!({"ns":elapsed,"bytes":std::fs::metadata(path)?.len(),"aggregate_writes":m.index.aggregate_writes}));
        }
        cases.push(json!({"case":kind,"batch":batch,"samples":samples}));
    }
    // Same-process pinned read proof with actual edit and restored game.
    let old_game = originals[0].clone();
    let mut new_game = old_game.clone();
    new_game.header.white_elo = Some(if old_game.header.white_elo == Some(1999) {
        1998
    } else {
        1999
    });
    let (new_sid, writer_ns) = db.read(|p, c| {
        assert_eq!(p.game(old_game.header.id, c)?, old_game);
        let t = Instant::now();
        let (next, _) = std::thread::scope(|s| {
            s.spawn(|| {
                db.apply(
                    sid,
                    vec![Mutation::Replace(new_game.clone())],
                    &Cancel::default(),
                )
            })
            .join()
            .unwrap()
        })?;
        let elapsed = ns(t);
        assert_eq!(p.id(), sid);
        assert_eq!(p.game(old_game.header.id, c)?, old_game);
        Ok((next, elapsed))
    })?;
    sid = new_sid;
    assert_eq!(db.read(|p, c| p.game(new_game.header.id, c))?, new_game);
    let (sid, _) = db.apply(sid, vec![Mutation::Replace(old_game)], &c)?;
    db.read(|p, c| {
        assert_eq!(p.id(), sid);
        for g in &originals {
            assert_eq!(p.game(g.header.id, c)?, *g);
        }
        Ok(())
    })?;
    let bytes = std::fs::metadata(path)?.len();
    db.close();
    println!(
        "{}",
        json!({"initial_bytes":initial,"final_bytes":bytes,"cases":cases,"pinned_reader_verified":true,"concurrent_commit_ns":writer_ns})
    );
    Ok(())
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("create") if a.len() == 5 => create(&a),
        Some("typed-scope") if a.len() == 4 => typed_scope(&a),
        Some("query") if a.len() == 4 => query(&a),
        Some("exact-regression") if a.len() == 3 => exact_regression(&a),
        Some("repeated-edits") if a.len() == 3 => repeated_edits(&a),
        Some("mutations") if a.len() == 4 => mutation_screen(&a),
        Some("fixture-jsonl") if a.len() == 3 => fixture_jsonl(&a),
        Some("native-version") => {
            println!("{}", version());
            Ok(())
        }
        _ => Err("create DB JSONL direct|summary; query DB REQUEST; native-version".into()),
    }
}
