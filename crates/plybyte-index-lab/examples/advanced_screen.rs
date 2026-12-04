//! Matched-membership comparison of replay, reachability scan and numeric metadata-first.
use gigachess::{Color, Role};
use plybyte_core::*;
use plybyte_index_lab::{
    advanced::*,
    disk::*,
    disk_readers::{Red, TABLE},
    BuildLimits, Source,
};
use std::{
    collections::BTreeMap,
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    time::Instant,
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Mem {
    id: SnapshotId,
    games: BTreeMap<GameId, Game>,
}
impl Source for Mem {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.games.get(&id).cloned().ok_or(Error::NotFound)
    }
    fn fragment_prefix(&self, id: GameId, plies: usize, c: &Cancel) -> Result<MainlinePrefix> {
        c.check()?;
        MainlinePrefix::from_game(self.games.get(&id).ok_or(Error::NotFound)?, plies)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.games
            .get(&id)
            .map(|g| g.header.clone())
            .ok_or(Error::NotFound)
    }
}
fn f(s: &str, c: Color, r: Role) -> Fragment {
    let b = s.as_bytes();
    Fragment(vec![((b[1] - b'1') * 8 + b[0] - b'a', Man::Piece(c, r))])
}
type Case = (String, FragmentQuery, Filter, Option<Vec<GameId>>);
fn cases() -> Vec<Case> {
    let rare = FragmentQuery {
        look_for: f("h7", Color::White, Role::Bishop),
        ..Default::default()
    };
    let initial = vec![
        (
            "initial",
            FragmentQuery {
                look_for: f("e2", Color::White, Role::Pawn),
                last: 1,
                ..Default::default()
            },
            Filter::All,
        ),
        ("rare-bishop", rare.clone(), Filter::All),
        (
            "opening-last1",
            FragmentQuery {
                look_for: parse_fragment("Pe4 pe5 Nf3").unwrap(),
                last: 1,
                ..Default::default()
            },
            Filter::All,
        ),
        (
            "opening-last2",
            FragmentQuery {
                look_for: parse_fragment("Pe4 pe5 Nf3").unwrap(),
                last: 2,
                ..Default::default()
            },
            Filter::All,
        ),
        (
            "exclude-only",
            FragmentQuery {
                exclude: parse_fragment("Xd5 xd5").unwrap(),
                length: 2,
                ..Default::default()
            },
            Filter::All,
        ),
        (
            "mirrors",
            FragmentQuery {
                horizontal: true,
                vertical: true,
                ..rare.clone()
            },
            Filter::All,
        ),
        (
            "combined-elo",
            rare,
            Filter::EloBoth {
                min: 2700,
                max: 3500,
            },
        ),
        (
            "or-exclude-persist",
            FragmentQuery {
                look_for: f("c4", Color::White, Role::Bishop),
                either: f("f3", Color::White, Role::Knight),
                exclude: f("e2", Color::White, Role::Pawn),
                length: 2,
                first: 2,
                last: 10,
                scope: Scope::AllVariations,
                ..Default::default()
            },
            Filter::All,
        ),
        (
            "strict-castle",
            FragmentQuery {
                look_for: f("g1", Color::White, Role::King),
                first: 10,
                last: 10,
                ..Default::default()
            },
            Filter::All,
        ),
        (
            "bishop-draw",
            FragmentQuery {
                look_for: f("h7", Color::White, Role::Bishop),
                ..Default::default()
            },
            Filter::Result(GameResult::Draw),
        ),
    ];
    initial
        .into_iter()
        .map(|(name, q, f)| (name.to_owned(), q, f, None))
        .collect()
}
fn audit_cases(path: &Path) -> Any<Vec<Case>> {
    let values: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    let mut cases = vec![];
    for item in values.as_array().ok_or("audit list")? {
        let name = item["name"].as_str().ok_or("case name")?.to_owned();
        let args = item["args"].as_array().ok_or("args")?;
        let mut q = FragmentQuery::default();
        let mut i = 0;
        let mut seen = std::collections::BTreeSet::new();
        while i < args.len() {
            let flag = args[i].as_str().ok_or("flag")?;
            i += 1;
            if !seen.insert(flag) {
                return Err("duplicate audit flag".into());
            }
            if flag == "--include-variations" {
                q.scope = Scope::AllVariations;
                continue;
            }
            let v = args
                .get(i)
                .and_then(|x| x.as_str())
                .ok_or("missing audit value")?;
            i += 1;
            match flag {
                "--look-for" => q.look_for = parse_fragment(v)?,
                "--or" => q.either = parse_fragment(v)?,
                "--exclude" => q.exclude = parse_fragment(v)?,
                "--first-move" => q.first = v.parse()?,
                "--last-move" => q.last = v.parse()?,
                "--length" => q.length = v.parse()?,
                "--mirror" => match v {
                    "h" => q.horizontal = true,
                    "v" => q.vertical = true,
                    "hv" => {
                        q.horizontal = true;
                        q.vertical = true
                    }
                    _ => return Err("invalid mirror".into()),
                },
                "--move-numbering" => {
                    q.numbering = match v {
                        "fen" => MoveNumbering::Fen,
                        "relative" => MoveNumbering::Relative,
                        _ => return Err("invalid numbering".into()),
                    }
                }
                _ => return Err(format!("unsupported audit flag: {flag}").into()),
            }
        }
        let ids = item["ids"]
            .as_array()
            .ok_or("ids")?
            .iter()
            .map(|v| v.as_u64().map(GameId).ok_or("invalid id"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if ids.windows(2).any(|v| v[0] >= v[1]) {
            return Err("oracle IDs not strictly ascending".into());
        }
        cases.push((name, q, Filter::All, Some(ids)));
    }
    if cases.is_empty() {
        return Err("empty audit".into());
    }
    Ok(cases)
}
fn run(games: Vec<Game>, root: &Path, samples: usize, cases: Vec<Case>) -> Any<serde_json::Value> {
    let c = Cancel::default();
    let id = SnapshotId {
        source: [37; 16],
        generation: 1,
    };
    let n = games.len();
    let src = Mem {
        id,
        games: games.into_iter().map(|g| (g.header.id, g)).collect(),
    };
    let scratch = Scratch(plybyte_index_lab::create_scratch_dir(root, "p3-advanced")?);
    let path = scratch.0.join("index.redb");
    let db = redb::Database::create(&path)?;
    let tx = db.begin_write()?;
    let t = Instant::now();
    let stats = {
        let mut table = tx.open_table(TABLE)?;
        build_disk_hybrid_ordered(
            id,
            src.games.values().cloned(),
            &scratch.0,
            BuildLimits {
                max_scratch_bytes: 180 * 1024 * 1024,
                max_partition_records: 250000,
            },
            HotBuildOptions {
                disk: DiskBuildOptions {
                    partitions: 64,
                    fingerprint_bits: 48,
                    singleton_page_entries: 768,
                },
                starts: standard_opening_hot_starts()?,
            },
            &c,
            |k, v| {
                table.insert(k, v).map_err(|e| Error::Io(e.to_string()))?;
                Ok(())
            },
        )?
    };
    tx.commit()?;
    let build = t.elapsed().as_nanos() as u64;
    let tx = db.begin_read()?;
    let reader = Red(tx.open_table(TABLE)?);
    let idx = DiskIndex::open_verified(&reader, id, &c)?;
    let t = Instant::now();
    let postings = idx.build_fragment_postings(&c)?;
    let postings_build_ns = t.elapsed().as_nanos() as u64;
    let postings_payload_bytes = postings.payload_bytes();
    assert_eq!(postings.games(), n as u64);
    let t = Instant::now();
    let starts = idx.build_prefix_catalog(&src, 0, 16384, &c)?;
    let starts_ns = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    let prefixes = idx.build_prefix_catalog(&src, 4, 16384, &c)?;
    let prefixes_ns = t.elapsed().as_nanos() as u64;
    assert_eq!(starts.games(), n as u64);
    assert_eq!(prefixes.games(), n as u64);
    let mut workloads = vec![];
    for (name, q, filter, independent) in &cases {
        let f = CompiledFragment::new(q.clone())?;
        let (expected, _) = replay_memberships(src.games.values(), &f, filter, &c)?;
        if let Some(ids) = independent {
            assert_eq!(&expected, ids, "independent oracle case {name}");
        }
        let mut measures = vec![];
        let mut plans = vec![Plan::Replay, Plan::ReachScan, Plan::Auto, Plan::Inverted];
        if *filter != Filter::All {
            plans.push(Plan::MetadataFirst);
        }
        let plans = plans.into_iter().map(|p| (p, None)).chain([
            (Plan::Prefix, Some(&starts)),
            (Plan::Prefix, Some(&prefixes)),
        ]);
        for (plan, catalog) in plans {
            let mut ns = vec![];
            let mut diag = Diagnostics::default();
            for _ in 0..samples {
                let mut ids = vec![];
                let t = Instant::now();
                let mut visitor = |id| {
                    ids.push(id);
                    Ok(())
                };
                diag = if let Some(catalog) = catalog {
                    idx.visit_fragment_prefix(
                        &src,
                        &f,
                        filter,
                        (catalog, Some(&postings)),
                        &c,
                        &mut visitor,
                    )?
                } else if plan == Plan::Inverted {
                    idx.visit_fragment_postings(&src, &f, filter, &postings, &c, &mut visitor)?
                } else {
                    idx.visit_fragment(&src, &f, filter, plan, &c, &mut visitor)?
                };
                ns.push(t.elapsed().as_nanos() as u64);
                assert_eq!(ids, expected);
            }
            measures.push(serde_json::json!({"requested":format!("{plan:?}"),"prefix_plies":catalog.map(PrefixCatalog::plies),"prefix_groups":diag.prefix_groups,"prefix_matches":diag.prefix_matches,"prefix_rejected":diag.prefix_rejected,"prefix_positions":diag.prefix_work.positions_tested,"prefix_moves":diag.prefix_work.moves_replayed,"actual":format!("{:?}",diag.plan),"ns":ns,"sampled_summaries":diag.sampled_summaries,"sampled_possible":diag.sampled_possible,"records":diag.records,"summaries":diag.summaries,"headers":diag.headers,"bodies":diag.bodies,"positions":diag.work.positions_tested,"moves":diag.work.moves_replayed}));
        }
        let mut digest = sha2::Sha256::new();
        use sha2::Digest;
        for id in &expected {
            digest.update(id.0.to_le_bytes());
        }
        let hash: String = digest
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        workloads.push(serde_json::json!({"case":name,"count":expected.len(),"ordered_ids_sha256":hash,"external_membership_verified":independent.is_some(),"plans":measures}));
    }
    let first = CompiledFragment::new(cases[0].1.clone())?;
    if n > 0 {
        let incomplete = PrefixCatalog::new(id, 0, 1)?;
        assert!(matches!(
            idx.visit_fragment_prefix(
                &src,
                &first,
                &Filter::All,
                (&incomplete, None),
                &c,
                |_| panic!("incomplete catalog")
            ),
            Err(Error::Corrupt(_))
        ));
    }
    let stale = PrefixCatalog::new(
        SnapshotId {
            generation: id.generation + 1,
            ..id
        },
        0,
        1,
    )?;
    assert!(matches!(
        idx.visit_fragment_prefix(&src, &first, &Filter::All, (&stale, None), &c, |_| panic!(
            "stale catalog"
        )),
        Err(Error::Conflict)
    ));
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(matches!(
        idx.visit_fragment(
            &src,
            &CompiledFragment::new(cases[0].1.clone())?,
            &Filter::All,
            Plan::Auto,
            &cancelled,
            |_| panic!("cancelled visitor")
        ),
        Err(Error::Cancelled)
    ));
    Ok(
        serde_json::json!({"games":n,"file_bytes":fs::metadata(&path)?.len(),"build_ns":build,"positions":stats.positions,"postings_build_ns":postings_build_ns,"postings_payload_bytes":postings_payload_bytes,"prefix_catalogs":[{"plies":0,"build_ns":starts_ns,"payload_bytes":starts.payload_bytes(),"start_groups":starts.start_groups(),"prefix_groups":starts.prefix_groups()},{"plies":4,"build_ns":prefixes_ns,"payload_bytes":prefixes.payload_bytes(),"start_groups":prefixes.start_groups(),"prefix_groups":prefixes.prefix_groups()}],"workloads":workloads,"limitations":"same compiled predicate used by replay and index-assisted plans; independent authored edge regressions separate; in-memory game source; warm redb, separate plan runs"}),
    )
}
fn main() -> Any<()> {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().ok_or("scratch directory")?);
    let (cases, samples) = match args.next().as_deref() {
        None => (cases(), 5),
        Some("--audit") => (
            audit_cases(Path::new(&args.next().ok_or("audit JSON")?))?,
            1,
        ),
        _ => return Err("invalid arguments".into()),
    };
    if args.next().is_some() {
        return Err("extra arguments".into());
    }
    let mut games = vec![];
    plybyte_core::pgn::read_pgn(
        BufReader::new(std::io::stdin().lock()),
        &Cancel::default(),
        |g| {
            if games.len() >= 25000 {
                return Err(Error::Invalid("25k cap".into()));
            }
            games.push(g);
            Ok(())
        },
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&run(games, &root, samples, cases)?)?
    );
    Ok(())
}
#[test]
fn all_fragment_plans_match_replay() {
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    run(games, &std::env::temp_dir(), 1, cases()).unwrap();
}

#[test]
fn scoped_fragments_respect_record_kind_and_missing_metadata() {
    use plybyte_index_lab::advanced::records::*;
    struct ScopedMem {
        inner: Mem,
        kinds: BTreeMap<GameId, RecordKind>,
    }
    impl Source for ScopedMem {
        fn id(&self) -> SnapshotId {
            self.inner.id()
        }
        fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
            self.inner.game(id, c)
        }
        fn header(&self, id: GameId) -> Result<Header> {
            self.inner.header(id)
        }
    }
    impl RecordSource for ScopedMem {
        fn validate_metadata(&self, q: &Criteria) -> Result<()> {
            if q.time_control.is_some() {
                Err(Error::Unsupported("test source has no time control"))
            } else {
                Ok(())
            }
        }
        fn facts(&self, id: GameId) -> Result<RecordFacts> {
            let header = self.header(id)?;
            let score = Score::from(header.result);
            Ok(RecordFacts {
                kind: self.kinds[&id],
                header,
                names: Default::default(),
                annotator: None,
                source: None,
                score,
                eco: None,
                chess960: false,
                moves: Some(0),
                round: None,
                subround: None,
                time_control: None,
            })
        }
    }
    let c = Cancel::default();
    let id = SnapshotId {
        source: [99; 16],
        generation: 1,
    };
    let mut g = plybyte_conformance::sample_game();
    g.line.moves.clear();
    g.header.mainline_plies = 0;
    let games: Vec<_> = (1..=4)
        .map(|n| {
            let mut g = g.clone();
            g.header.id = GameId(n);
            g.header.white_elo = if n == 2 { None } else { Some(2400) };
            g.header.black_elo = Some(2400);
            g
        })
        .collect();
    let src = ScopedMem {
        inner: Mem {
            id,
            games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        },
        kinds: [
            (GameId(1), RecordKind::Game),
            (GameId(2), RecordKind::Analysis),
            (GameId(3), RecordKind::Inactive),
            (GameId(4), RecordKind::Analysis),
        ]
        .into_iter()
        .collect(),
    };
    let scratch = Scratch(
        plybyte_index_lab::create_scratch_dir(&std::env::temp_dir(), "p3-records").unwrap(),
    );
    let db = redb::Database::create(scratch.0.join("scope.redb")).unwrap();
    let tx = db.begin_write().unwrap();
    {
        let mut table = tx.open_table(TABLE).unwrap();
        build_disk_hybrid(
            id,
            games,
            &scratch.0,
            BuildLimits {
                max_scratch_bytes: 1024 * 1024,
                max_partition_records: 100,
            },
            &c,
            |k, v| {
                table.insert(k, v).map_err(|e| Error::Io(e.to_string()))?;
                Ok(())
            },
        )
        .unwrap();
    }
    tx.commit().unwrap();
    let tx = db.begin_read().unwrap();
    let reader = Red(tx.open_table(TABLE).unwrap());
    let idx = DiskIndex::open_verified(&reader, id, &c).unwrap();
    let fragment = CompiledFragment::new(FragmentQuery {
        look_for: parse_fragment("Pe2").unwrap(),
        last: 1,
        ..Default::default()
    })
    .unwrap();
    let catalog = idx.build_prefix_catalog(&src, 4, 16, &c).unwrap();
    for (scope, elo, expected) in [
        (RecordScope::Games, None, vec![GameId(1)]),
        (RecordScope::Analysis, None, vec![GameId(2), GameId(4)]),
        (
            RecordScope::GamesAndAnalysis,
            Some(EloRange {
                range: Bounds {
                    min: Some(2200),
                    max: None,
                },
                mode: EloMode::Both,
            }),
            vec![GameId(1), GameId(4)],
        ),
    ] {
        let metadata = CompiledMetadata::new(Criteria {
            scope,
            elo,
            ..Default::default()
        })
        .unwrap();
        for plan in [Plan::Replay, Plan::ReachScan, Plan::Auto] {
            let mut ids = vec![];
            idx.visit_fragment_scoped(&src, &fragment, (&Filter::All, &metadata), plan, &c, |id| {
                ids.push(id);
                Ok(())
            })
            .unwrap();
            assert_eq!(ids, expected);
        }
    }
    for (scope, expected) in [
        (RecordScope::Games, vec![GameId(1)]),
        (RecordScope::Analysis, vec![GameId(2), GameId(4)]),
    ] {
        let metadata = CompiledMetadata::new(Criteria {
            scope,
            ..Default::default()
        })
        .unwrap();
        let mut ids = vec![];
        let diag = idx
            .visit_fragment_prefix_scoped(
                &src,
                &fragment,
                (&Filter::All, &metadata),
                (&catalog, None),
                &c,
                |id| {
                    ids.push(id);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(ids, expected);
        assert_eq!(diag.bodies, 0);
        let metadata = CompiledMetadata::new(Criteria {
            scope,
            endings: vec![Ending::Mate],
            ..Default::default()
        })
        .unwrap();
        let diag = idx
            .visit_fragment_prefix_scoped(
                &src,
                &fragment,
                (&Filter::All, &metadata),
                (&catalog, None),
                &c,
                |_| panic!("not mate"),
            )
            .unwrap();
        assert_eq!(diag.bodies, expected.len() as u64);
        assert_eq!(diag.work.moves_replayed, 0);
    }
    let unsupported = CompiledMetadata::new(Criteria {
        time_control: Some(TimeControl::Blitz),
        ..Default::default()
    })
    .unwrap();
    assert!(matches!(
        idx.visit_fragment_scoped(
            &src,
            &fragment,
            (&Filter::All, &unsupported),
            Plan::Auto,
            &c,
            |_| panic!("unsupported capability")
        ),
        Err(Error::Unsupported(_))
    ));
}
