//! Practical preview API benchmark. Same physical database is queried by
//! the pinned production baseline and the candidate; no experimental engine.
use plybyte::{
    advanced::*,
    records::{Ending, RecordScope},
    *,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    time::{Duration, Instant},
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn opts() -> NativeOptions {
    NativeOptions {
        map_bytes: 32usize * 1024 * 1024 * 1024,
        max_read_age: Duration::from_secs(1800),
    }
}
fn starts() -> Vec<Start> {
    let fen = |s: &str| Start::Fen {
        fen: s.into(),
        chess960: false,
    };
    vec![
        Start::Standard,
        fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"),
        fen("rnbqkbnr/pp1ppppp/8/2p5/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2"),
        fen("rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1"),
        fen("rnbqkb1r/pppppppp/5n2/8/8/5N2/PPPPPPPP/RNBQKB1R w KQkq - 2 2"),
    ]
}
fn cache_starts() -> Any<Vec<Start>> {
    use gigachess::{san::san_to_move, Board};
    // Board96 validates both cached hash and checker state.
    // Unlike the borrowed replay visitor, these boards are serialized.
    let initial = Board::startpos();
    let mut keys = vec![Start::Standard];
    for mv in initial.legal_moves() {
        let mut b = initial;
        b.play(mv).map_err(|_| "legal first move")?;
        keys.push(Start::Board96(
            b.to_board96().map_err(|_| "Board96")?.to_vec(),
        ));
    }
    for san in ["e4", "d4", "c4", "Nf3"] {
        let mut b = initial;
        let mv = san_to_move(&b, san).ok_or("registered opening move")?;
        b.play(mv).map_err(|_| "legal opening move")?;
        for mv in b.legal_moves() {
            let mut reply = b;
            reply.play(mv).map_err(|_| "legal reply")?;
            keys.push(Start::Board96(
                reply.to_board96().map_err(|_| "Board96")?.to_vec(),
            ));
        }
    }
    assert_eq!(keys.len(), 101);
    Ok(keys)
}
fn measure<T: PartialEq>(n: usize, mut run: impl FnMut() -> Result<T>) -> Result<(T, Vec<u64>)> {
    let expected = run()?;
    let mut ns = vec![];
    for _ in 0..n {
        let t = Instant::now();
        let got = run()?;
        ns.push(t.elapsed().as_nanos() as u64);
        if got != expected {
            return Err(Error::Corrupt("nonrepeatable benchmark result".into()));
        }
    }
    Ok((expected, ns))
}
fn digest_ids(ids: &[u64]) -> String {
    let mut h = Sha256::new();
    for id in ids {
        h.update(id.to_le_bytes());
    }
    format!("{:x}", h.finalize())
}
fn page_value(p: &Page) -> Value {
    json!({"rows":p.rows,"total":p.exact_total,"more":p.next.is_some()})
}
fn build(a: &[String]) -> Any<()> {
    let source = Path::new(&a[2]);
    let path = Path::new(&a[3]);
    let copy = Path::new(&a[4]);
    let preset = a[5].as_str();
    let indexes = match preset {
        "compact" | "opening-cache-only" => IndexOptions::COMPACT,
        "personal" => IndexOptions::PERSONAL,
        "summary-only" => IndexOptions {
            metadata: false,
            exact_positions: false,
            advanced_search: true,
        },
        "metadata-only" => IndexOptions {
            metadata: true,
            exact_positions: false,
            advanced_search: false,
        },
        "reference" => IndexOptions::REFERENCE,
        _ => return Err("preset".into()),
    };
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::create(path, indexes, opts())?;
    let imported = plybyte::native_import::import_chessbase(
        &db,
        source,
        RecordScope::GamesAndAnalysis,
        128,
        &c,
    )?;
    let import_ns = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    if preset == "opening-cache-only" {
        db.configure_opening_cache(db.snapshot_id()?, &cache_starts()?, &c)?;
    }
    let cache_ns = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    let compacted = db.compact_copy(copy)?;
    let compact_ns = t.elapsed().as_nanos() as u64;
    let (tables, cache_keys) = db.read(&c, |s| Ok((s.table_bytes()?, s.opening_cache_count()?)))?;
    // Measure ordinary durable edits on the writable original, after making
    // the immutable benchmark copy. Neither measured reader sees the edits.
    let original = db.read(&c, |s| s.record(GameId(1)))?;
    let mut mutations = vec![];
    for i in 0..10 {
        let t = Instant::now();
        let (sid, ids) = db.commit(
            db.snapshot_id()?,
            vec![Mutation::InsertRecord(original.clone())],
            &c,
        )?;
        mutations.push(json!({"case":"insert","ns":t.elapsed().as_nanos() as u64}));
        let id = ids[0];
        let mut r = db.read(&c, |s| s.record(id))?;
        r.game.line.initial_comments.push(format!("screen {i}"));
        let t = Instant::now();
        let (sid, _) = db.commit(sid, vec![Mutation::ReplaceRecord(r.clone())], &c)?;
        mutations.push(json!({"case":"annotation","ns":t.elapsed().as_nanos() as u64}));
        r.game.header.white_elo = Some(2100 + i);
        let t = Instant::now();
        let (sid, _) = db.commit(sid, vec![Mutation::ReplaceRecord(r)], &c)?;
        mutations.push(json!({"case":"rating","ns":t.elapsed().as_nanos() as u64}));
        let t = Instant::now();
        db.commit(sid, vec![Mutation::Delete(id)], &c)?;
        mutations.push(json!({"case":"delete","ns":t.elapsed().as_nanos() as u64}));
    }
    db.close();
    let check = NativeDatabase::open_read_only(copy, opts())?;
    let n = check.read(&c, |s| s.count())?;
    assert_eq!(n, imported.committed);
    check.close();
    println!(
        "{}",
        json!({"preset":preset,"games":n,"import_ns":import_ns,"cache_build_ns":cache_ns,"cache_keys":cache_keys,"compact_ns":compact_ns,"physical_bytes":compacted,"table_bytes":tables,"mutations":mutations})
    );
    Ok(())
}
fn parse(q: &Value) -> Any<(FragmentQuery, Filter, Criteria)> {
    let txt = |k: &str| q[k].as_str().unwrap_or("");
    let num = |k: &str, d: u16| -> Any<u16> {
        Ok(q[k].as_u64().map(u16::try_from).transpose()?.unwrap_or(d))
    };
    let f = FragmentQuery {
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
    };
    let mut filters = vec![];
    if let Some(n) = q["elo_min"].as_u64() {
        filters.push(Filter::EloBoth {
            min: u16::try_from(n)?,
            max: u16::MAX,
        });
    }
    if q["result"] == "1/2" {
        filters.push(Filter::Result(GameResult::Draw));
    }
    let filter = if filters.is_empty() {
        Filter::All
    } else {
        Filter::And(filters)
    };
    let m = Criteria {
        scope: match txt("records") {
            "analysis" => RecordScope::Analysis,
            "all" => RecordScope::GamesAndAnalysis,
            _ => RecordScope::Games,
        },
        endings: if q["ending"] == "mate" {
            vec![Ending::Mate]
        } else {
            vec![]
        },
        ..Default::default()
    };
    Ok((f, filter, m))
}
fn digest_hits(h: &mut Sha256, id: GameId, hits: &[Hit]) {
    h.update(id.0.to_le_bytes());
    h.update((hits.len() as u64).to_le_bytes());
    for hit in hits {
        h.update(hit.ply.to_le_bytes());
        h.update((hit.variation.len() as u64).to_le_bytes());
        for p in &hit.variation {
            h.update(p.to_le_bytes());
        }
        h.update(hit.next.map_or(0u32, |n| u32::from(n) + 1).to_le_bytes());
    }
}
fn diagnose(
    s: &ReadSnapshot<'_>,
    f: &FragmentQuery,
    filter: &Filter,
    m: &Criteria,
    p: &PageRequest,
) -> Result<Value> {
    // P3_DIAGNOSTIC_START
    let (_, d) = s.fragment_page_explained(f, filter, m, Occurrences::FirstPerGame, p)?;
    Ok(
        json!({"candidates":d.candidates,"matches":d.matches,"bodies":d.bodies,"headers":d.headers,"header_projections":d.header_projections,"summaries":d.summaries,
        "direct_ranges":d.direct_ranges,"summary_ranges":d.summary_ranges,"metadata_ranges":d.metadata_ranges,"terminal_ranges":d.terminal_ranges,
        "positions":d.work.positions_tested,"moves":d.work.moves_replayed,"planning_ns":d.planning_ns,"planner_sampled":d.planner_sampled,"planner_possible":d.planner_possible,"summary_get_ns":d.summary_get_ns,"summary_filter_ns":d.summary_filter_ns,"body_ns":d.body_ns,"replay_ns":d.replay_ns}),
    )
    // P3_DIAGNOSTIC_END
}
fn fragment(db: &NativeDatabase, q: &Value, n: usize, c: &Cancel) -> Any<Value> {
    let (f, filter, m) = parse(q)?;
    let (ids, full_ns) = measure(n, || {
        db.read(c, |s| {
            let mut ids = vec![];
            let total = s.fragment(&f, &filter, &m, Occurrences::FirstPerGame, |id, _| {
                ids.push(id.0);
                Ok(())
            })?;
            assert_eq!(total, ids.len() as u64);
            Ok(ids)
        })
    })?;
    assert!(ids.windows(2).all(|w| w[0] < w[1]));
    let identities=db.read(c,|s|{
        let mut checks=vec![];
        for occ in [Occurrences::FirstPerGame,Occurrences::All]{
            let mut h=Sha256::new();let mut matched=vec![];let mut hits=0u64;
            let total=s.fragment(&f,&filter,&m,occ,|id,v|{
                matched.push(id.0);hits+=v.len() as u64;digest_hits(&mut h,id,&v);Ok(())
            })?;
            assert_eq!(matched,ids);assert_eq!(total,ids.len() as u64);
            checks.push(json!({"occurrences":format!("{occ:?}"),"hits":hits,"sha256":format!("{:x}",h.finalize())}));
        }
        Ok(checks)
    })?;
    let req = PageRequest {
        limit: 25,
        after: None,
        exact_total: false,
    };
    let (first, first_ns) = measure(n, || {
        db.read(c, |s| {
            s.fragment_page(&f, &filter, &m, Occurrences::FirstPerGame, &req)
        })
    })?;
    let counted_req = PageRequest {
        exact_total: true,
        ..req.clone()
    };
    let (counted, counted_ns) = measure(n, || {
        db.read(c, |s| {
            s.fragment_page(&f, &filter, &m, Occurrences::FirstPerGame, &counted_req)
        })
    })?;
    assert_eq!(counted.rows, first.rows);
    assert_eq!(counted.exact_total, Some(ids.len() as u64));
    assert!(first.exact_total.is_none());
    assert_eq!(
        first.rows.iter().map(|r| r.header.id.0).collect::<Vec<_>>(),
        ids[..ids.len().min(25)]
    );
    assert_eq!(first.next.is_some(), ids.len() > 25);
    let mut continuation = None;
    if let Some(after) = first.next.clone() {
        let p = PageRequest {
            after: Some(after),
            ..req.clone()
        };
        let (second, ns) = measure(n, || {
            db.read(c, |s| {
                s.fragment_page(&f, &filter, &m, Occurrences::FirstPerGame, &p)
            })
        })?;
        let counted2 = db.read(c, |s| {
            s.fragment_page(
                &f,
                &filter,
                &m,
                Occurrences::FirstPerGame,
                &PageRequest {
                    exact_total: true,
                    ..p.clone()
                },
            )
        })?;
        assert_eq!(second.rows, counted2.rows);
        assert_eq!(counted2.exact_total, Some(ids.len() as u64));
        assert_eq!(
            second
                .rows
                .iter()
                .map(|r| r.header.id.0)
                .collect::<Vec<_>>(),
            ids[25..ids.len().min(50)]
        );
        continuation = Some(
            json!({"page":page_value(&second),"ns":ns,"diagnostics":db.read(c,|s|diagnose(s,&f,&filter,&m,&p))?}),
        );
    }
    let diagnostic = db.read(c, |s| diagnose(s, &f, &filter, &m, &req))?;
    let counted_diag = db.read(c, |s| diagnose(s, &f, &filter, &m, &counted_req))?;
    Ok(
        json!({"id":q["id"],"matches":ids.len(),"ids_sha256_u64le":digest_ids(&ids),"occurrences":identities,"full_ids_ns":full_ns,
        "count_free_ns":first_ns,"counted_ns":counted_ns,"first":page_value(&first),"counted":page_value(&counted),"continuation":continuation,"diagnostics":diagnostic,"counted_diagnostics":counted_diag}),
    )
}
fn pattern(
    db: &NativeDatabase,
    name: &str,
    p: Pattern,
    scope: Scope,
    n: usize,
    c: &Cancel,
) -> Any<Value> {
    let (ids, ns) = measure(n, || {
        db.read(c, |s| {
            let mut ids = vec![];
            s.pattern(&p, scope, Occurrences::FirstPerGame, |id, _| {
                ids.push(id.0);
                Ok(())
            })?;
            Ok(ids)
        })
    })?;
    let identity = db.read(c, |s| {
        let mut digest = Sha256::new();
        let mut hits = 0u64;
        let mut actual = vec![];
        s.pattern(&p, scope, Occurrences::All, |id, v| {
            actual.push(id.0);
            hits += v.len() as u64;
            digest_hits(&mut digest, id, &v);
            Ok(())
        })?;
        assert_eq!(actual, ids);
        Ok(json!({"hits":hits,"sha256":format!("{:x}",digest.finalize())}))
    })?;
    Ok(
        json!({"id":name,"matches":ids.len(),"ids_sha256_u64le":digest_ids(&ids),"all_occurrences":identity,"full_ids_ns":ns}),
    )
}
fn query(a: &[String]) -> Any<()> {
    let db = NativeDatabase::open_read_only(Path::new(&a[2]), opts())?;
    let tier = a[3].as_str();
    let c = Cancel::default();
    let n = if tier == "smoke" { 5 } else { 3 };
    let cases: Vec<Value> = serde_json::from_reader(std::fs::File::open(&a[4])?)?;
    let games = db.read(&c, |s| s.count())?;
    let mut fragments = vec![];
    let mut patterns = vec![];
    if a.len() == 5 {
        for q in cases {
            if tier != "smoke"
                && ![
                    "initial",
                    "strict-last-1",
                    "strict-last-2",
                    "bounded-fen",
                    "rare",
                    "mirror-horizontal",
                    "mirror-both-or-exclude-length",
                    "joker-exclude",
                    "variation",
                    "metadata-selective",
                    "ending-plus-position",
                ]
                .contains(&q["id"].as_str().unwrap_or(""))
            {
                continue;
            }
            if tier == "standard"
                && ![
                    "initial",
                    "strict-last-2",
                    "rare",
                    "mirror-horizontal",
                    "mirror-both-or-exclude-length",
                    "metadata-selective",
                ]
                .contains(&q["id"].as_str().unwrap_or(""))
            {
                continue;
            }
            eprintln!("fragment {}", q["id"]);
            fragments.push(fragment(&db, &q, n, &c)?);
        }
        // Broad unrestricted first proof, not just the registry's Last=1.
        fragments.push(fragment(
            &db,
            &json!({"id":"initial-unrestricted","look":"Pe2"}),
            n,
            &c,
        )?);

        let material = |role, min, max| Pattern {
            material: vec![MaterialRange {
                color: 0,
                role,
                min,
                max,
            }],
            ..Default::default()
        };
        for (name, p, scope) in [
            (
                "queenless",
                Pattern {
                    material: vec![
                        MaterialRange {
                            color: 0,
                            role: 4,
                            min: 0,
                            max: 0,
                        },
                        MaterialRange {
                            color: 1,
                            role: 4,
                            min: 0,
                            max: 0,
                        },
                    ],
                    ..Default::default()
                },
                Scope::Mainline,
            ),
            ("no-white-rook", material(3, 0, 0), Scope::AllVariations),
            ("eight-white-pawns", material(0, 8, 8), Scope::Mainline),
            (
                "e4-pawn-structure",
                Pattern {
                    pawns: [Some(0x000000001000ef00), None],
                    ..Default::default()
                },
                Scope::Mainline,
            ),
        ] {
            if tier == "standard" && scope == Scope::AllVariations {
                continue;
            }
            patterns.push(pattern(&db, name, p, scope, n, &c)?);
        }
    }
    let player = db.read(&c, |s| {
        Ok(s.header(GameId(1))?.white.name.unwrap_or_default())
    })?;
    let filters = [
        ("all", Filter::All),
        (
            "player",
            Filter::Text {
                field: Field::EitherPlayer,
                mode: TextMatch::Exact,
                value: player.clone(),
            },
        ),
        (
            "opponent-preparation",
            Filter::And(vec![
                Filter::Text {
                    field: Field::EitherPlayer,
                    mode: TextMatch::Exact,
                    value: player,
                },
                Filter::EloBoth {
                    min: 1800,
                    max: 3000,
                },
            ]),
        ),
        (
            "filtered-draw",
            Filter::And(vec![
                Filter::Text {
                    field: Field::EitherPlayer,
                    mode: TextMatch::Prefix,
                    value: "A".into(),
                },
                Filter::Result(GameResult::Draw),
            ]),
        ),
    ];
    let mut openings = vec![];
    let starts = starts();
    for (filter_name, filter) in filters {
        for (position, start) in starts.iter().enumerate() {
            for occurrences in [Occurrences::FirstPerGame, Occurrences::All] {
                if tier == "standard" && (position > 2 || occurrences == Occurrences::All) {
                    continue;
                }
                let q = Query {
                    filter: filter.clone(),
                    position: Some(PositionQuery {
                        position: Position::Exact(start.clone()),
                        scope: Scope::Mainline,
                        occurrences,
                    }),
                    sort: Sort::Id,
                };
                let (stats, ns) = measure(n, || db.read(&c, |s| s.aggregate(&q)))?;
                let explain = db.read(&c, |s| s.explain(&q))?;
                openings.push(json!({"filter":filter_name,"position":position,"occurrences":format!("{occurrences:?}"),"stats":stats.into_iter().collect::<Vec<_>>(),"ns":ns,"explain":explain}));
            }
        }
    }
    // A repeated successive-position exploration session, one pinned snapshot.
    let (session, session_ns) = measure(n, || {
        db.read(&c, |s| {
            starts
                .iter()
                .take(if tier == "standard" { 3 } else { starts.len() })
                .map(|start| {
                    s.aggregate(&Query {
                        filter: Filter::All,
                        position: Some(PositionQuery {
                            position: Position::Exact(start.clone()),
                            scope: Scope::Mainline,
                            occurrences: Occurrences::FirstPerGame,
                        }),
                        sort: Sort::Id,
                    })
                })
                .collect::<Result<Vec<_>>>()
        })
    })?;
    for (i, stats) in session.into_iter().enumerate() {
        assert_eq!(
            json!(stats.into_iter().collect::<Vec<_>>()),
            openings
                .iter()
                .find(|r| r["filter"] == "all"
                    && r["position"] == i
                    && r["occurrences"] == "FirstPerGame")
                .unwrap()["stats"]
        );
    }
    db.close();
    println!(
        "{}",
        json!({"games":games,"fragments":fragments,"patterns":patterns,"openings":openings,"opening_session_ns":session_ns})
    );
    Ok(())
}
fn main() -> Any<()> {
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let a: Vec<_> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("build") if a.len() == 6 => build(&a),
        Some("query") if a.len() == 5 || (a.len() == 6 && a[5] == "--opening-only") => query(&a),
        _ => Err("build source db copy preset | query db tier registry".into()),
    }
}

#[test]
fn opening_cache_keys_are_validated_and_distinct() {
    let starts = cache_starts().unwrap();
    assert_eq!(starts.len(), 101);
    let mut unique = std::collections::BTreeSet::new();
    for start in starts {
        let b = start.board().unwrap();
        // Clocks and all caches are canonical for these first two plies.
        assert!(unique.insert(b.to_board96().unwrap()));
    }
}
