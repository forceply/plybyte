use gigachess::{Board, Move};
use plybyte_core::*;
use plybyte_index::*;
use std::{collections::BTreeMap, hint::black_box, time::Instant};

struct Memory {
    snapshot: Snapshot,
    games: BTreeMap<GameId, Game>,
}
impl Source for Memory {
    fn id(&self) -> Snapshot {
        self.snapshot
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.games.get(&id).cloned().ok_or(Error::NotFound)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.games
            .get(&id)
            .map(|g| g.header.clone())
            .ok_or(Error::NotFound)
    }
}
fn generate(n: usize) -> (Vec<Game>, Start) {
    let mut rare = Start::Standard;
    let mut games = Vec::with_capacity(n);
    let mut rng = 123456789u64;
    for i in 0..n {
        let mut g = plybyte_conformance::sample_game();
        g.header.id = GameId(i as u64 + 1);
        g.header.date.year = 1990 + (i % 35) as u16;
        g.header.white_elo = Fact::Value(1600 + (i % 1000) as u32);
        g.header.black_elo = Fact::Value(1800 + (i % 900) as u32);
        let mut b = Board::startpos();
        g.line.moves.clear();
        for j in 0..12 {
            let legal = b.legal_moves();
            if legal.is_empty() {
                break;
            }
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let m: Move = legal[(rng as usize) % legal.len()];
            let m = if j == 0 && i % 2 == 0 {
                legal
                    .iter()
                    .copied()
                    .find(|m| m.from().index() == 12 && m.to().index() == 28)
                    .unwrap()
            } else {
                m
            };
            g.line.moves.push(Node {
                word: m.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            });
            b.play(m).unwrap();
        }
        if i == 0 {
            rare = Start::Board96(b.to_board96().unwrap().to_vec());
        }
        g.header.mainline_plies = g.line.moves.len() as u32;
        games.push(g);
    }
    (games, rare)
}
// Restricted benchmark reader for the shared CC0 corpus. Same GigaChess
// mainline projection as P1; intentionally not a general lossless PGN importer.
fn read_pgn(n: usize) -> (Vec<Game>, Start) {
    use std::io::{self, BufRead};
    fn make(tags: BTreeMap<String, String>, text: &str, id: u64) -> Game {
        let get = |key: &str| tags.get(key).cloned().filter(|s| s != "?");
        let entity = |key: &str| Entity {
            id: None,
            name: get(key),
        };
        let date = get("Date").or_else(|| get("UTCDate")).unwrap_or_default();
        let mut parts = date.split('.');
        let date = PartialDate {
            year: parts.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            month: parts.next().and_then(|s| s.parse().ok()),
            day: parts.next().and_then(|s| s.parse().ok()),
        };
        let fen = get("FEN").unwrap_or_else(|| Board::startpos().to_fen());
        let board = gigachess::fen::parse_fen(&fen).unwrap();
        let bytes = gigachess::database::parse_movetext_to_moves2(&fen, text).unwrap();
        assert_eq!(bytes.len() % 2, 0);
        let moves: Vec<_> = bytes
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
            .collect();
        let header = Header {
            id: GameId(id),
            white: entity("White"),
            black: entity("Black"),
            event: entity("Event"),
            site: entity("Site"),
            date,
            white_elo: get("WhiteElo")
                .and_then(|s| s.parse().ok())
                .map_or(Fact::Missing, Fact::Value),
            black_elo: get("BlackElo")
                .and_then(|s| s.parse().ok())
                .map_or(Fact::Missing, Fact::Value),
            result: match get("Result").as_deref() {
                Some("1-0") => Fact::Value(Score::WhiteWin),
                Some("0-1") => Fact::Value(Score::BlackWin),
                Some("1/2-1/2") => Fact::Value(Score::Draw),
                Some("*") => Fact::Value(Score::Unfinished),
                _ => Fact::Missing,
            },
            eco: get("ECO"),
            round: get("Round"),
            tags: tags.clone(),
            mainline_plies: moves.len().try_into().unwrap(),
        };
        let start = if tags.contains_key("FEN") {
            Start::Fen {
                fen,
                chess960: board.is_chess960(),
            }
        } else {
            Start::Standard
        };
        Game {
            header,
            start,
            line: Line {
                initial_comments: vec![],
                moves,
            },
        }
    }
    let mut games = Vec::with_capacity(n);
    let mut tags = BTreeMap::new();
    let mut text = String::new();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        if line.starts_with("[Event ") && !tags.is_empty() {
            games.push(make(
                std::mem::take(&mut tags),
                &text,
                (games.len() + 1) as u64,
            ));
            text.clear();
            if games.len() == n {
                break;
            }
        }
        if line.starts_with('[') && line.ends_with("\"]") {
            let (k, v) = line[1..line.len() - 2].split_once(" \"").unwrap();
            tags.insert(k.to_owned(), v.to_owned());
        } else {
            text.push_str(&line);
            text.push('\n');
        }
    }
    if games.len() < n && !tags.is_empty() {
        games.push(make(tags, &text, (games.len() + 1) as u64));
    }
    assert_eq!(games.len(), n);
    let candidate = games
        .iter()
        .find(|g| g.line.moves.len() >= 40)
        .expect("long mainline for rare workload");
    let mut b = candidate.start.board().unwrap();
    for node in &candidate.line.moves {
        b.play(Move::from_word(node.word)).unwrap();
    }
    (games, Start::Board96(b.to_board96().unwrap().to_vec()))
}

fn timed<T>(mut f: impl FnMut() -> T) -> Vec<u64> {
    (0..30)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed().as_nanos() as u64
        })
        .collect()
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n = args
        .get(1)
        .map(|s| s.parse::<usize>().unwrap())
        .unwrap_or(2500);
    let annotated = args.iter().any(|s| s == "--annotated-pgn");
    let pgn = annotated || args.iter().any(|s| s == "--pgn");
    let (games, rare) = if annotated {
        let mut games = Vec::new();
        plybyte_core::pgn::read_pgn(std::io::stdin().lock(), &Cancel::default(), |g| {
            games.push(g);
            Ok(())
        })
        .unwrap();
        assert_eq!(games.len(), n);
        let g = games
            .iter()
            .find(|g| g.line.moves.len() >= 40)
            .expect("long game");
        let mut b = g.start.board().unwrap();
        for node in &g.line.moves {
            b.play(Move::from_word(node.word)).unwrap();
        }
        (games, Start::Board96(b.to_board96().unwrap().to_vec()))
    } else if pgn {
        read_pgn(n)
    } else {
        generate(n)
    };
    fn count_plies(line: &Line) -> usize {
        line.moves.len()
            + line
                .moves
                .iter()
                .flat_map(|n| &n.alternatives)
                .map(count_plies)
                .sum::<usize>()
    }
    let all_plies: usize = games.iter().map(|g| count_plies(&g.line)).sum();
    let plies: usize = games.iter().map(|g| g.line.moves.len()).sum();
    if pgn && n == 25000 {
        assert_eq!(plies, 1648722, "shared corpus mainline count");
        if annotated {
            assert_eq!(all_plies - plies, 61828, "shared corpus variation count");
        }
    }
    let source = Memory {
        snapshot: Snapshot {
            source: [7; 16],
            generation: 1,
        },
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    let cancel = Cancel::default();
    let q = |start, filter| Query {
        filter,
        position: Some(PositionQuery {
            position: Position::Exact(start),
            scope: if annotated {
                Scope::AllVariations
            } else {
                Scope::Mainline
            },
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    };
    let queries = [
        ("common", q(Start::Standard, Filter::All)),
        ("rare", q(rare, Filter::All)),
        (
            "filtered",
            q(
                Start::Standard,
                if annotated {
                    Filter::And(vec![
                        Filter::EloBoth {
                            min: 1800,
                            max: 2600,
                        },
                        Filter::Result(Fact::Value(Score::Draw)),
                    ])
                } else {
                    Filter::And(vec![
                        Filter::Year {
                            min: 2005,
                            max: 2020,
                        },
                        Filter::EloBoth {
                            min: 2100,
                            max: 2600,
                        },
                    ])
                },
            ),
        ),
    ];
    let expected: Vec<_> = queries
        .iter()
        .map(|(_, q)| plybyte_conformance::query(&games, q, &cancel).unwrap())
        .collect();
    assert!(
        !expected[1].is_empty() && expected[1].len() <= 10,
        "rare workload must actually be rare"
    );
    if annotated {
        assert!(!expected[2].is_empty(), "annotated filter must match");
    }
    let mut output = Vec::new();
    for mode in [
        Mode::GameIds,
        Mode::Ply,
        Mode::NextMove,
        Mode::Adaptive,
        Mode::AdaptiveCached,
        Mode::Roaring,
        Mode::AdaptiveMeta,
        Mode::Sparse,
        Mode::SparseSorted,
        Mode::Hybrid,
    ] {
        if let Some(wanted) = args.iter().find_map(|s| s.strip_prefix("--mode=")) {
            if wanted != format!("{mode:?}") {
                continue;
            }
        }
        if args.iter().any(|s| s == "--direct-only")
            && !matches!(
                mode,
                Mode::NextMove
                    | Mode::Adaptive
                    | Mode::AdaptiveCached
                    | Mode::AdaptiveMeta
                    | Mode::Sparse
                    | Mode::SparseSorted
                    | Mode::Hybrid
            )
        {
            continue;
        }
        let t = Instant::now();
        let (idx, spill) = if let Some(root) = args.iter().find_map(|s| s.strip_prefix("--spill="))
        {
            let (idx, stats) = Index::build_partitioned(
                source.id(),
                games.iter().cloned(),
                mode,
                std::path::Path::new(root),
                BuildLimits {
                    max_scratch_bytes: 160 * 1024 * 1024,
                    max_partition_records: 250000,
                },
                &cancel,
            )
            .unwrap();
            (idx, Some(stats))
        } else {
            (
                Index::build(source.id(), games.iter().cloned(), mode, &cancel).unwrap(),
                None,
            )
        };
        let build_ns = t.elapsed().as_nanos() as u64;
        let mut workloads = Vec::new();
        for ((name, q), exp) in queries.iter().zip(&expected) {
            assert_eq!(&idx.query(&source, q, &cancel).unwrap(), exp);
            assert_eq!(
                idx.aggregate(&source, q, &cancel).unwrap(),
                plybyte_conformance::aggregate(exp)
            );
            let p = PageRequest {
                limit: 25,
                after: None,
                exact_total: true,
            };
            let no_count = PageRequest {
                exact_total: false,
                ..p.clone()
            };
            let deep = if exp.len() > 100 {
                idx.page(
                    &source,
                    q,
                    &PageRequest {
                        limit: (exp.len() / 2) as u32,
                        after: None,
                        exact_total: false,
                    },
                    &cancel,
                )
                .unwrap()
                .next
            } else {
                None
            };
            let deep_page = PageRequest {
                limit: 25,
                after: deep.clone(),
                exact_total: false,
            };
            let page = idx.page(&source, q, &no_count, &cancel).unwrap();
            assert_eq!(page.rows, exp.iter().take(25).cloned().collect::<Vec<_>>());
            if deep.is_some() {
                assert_eq!(
                    idx.page(&source, q, &deep_page, &cancel).unwrap().rows,
                    exp.iter()
                        .skip(exp.len() / 2)
                        .take(25)
                        .cloned()
                        .collect::<Vec<_>>()
                );
            }
            workloads.push(serde_json::json!({"name":name,"count":exp.len(),"query_ns":timed(||idx.query(&source,q,&cancel).unwrap()),"aggregate_ns":timed(||idx.aggregate(&source,q,&cancel).unwrap()),"page_ns":timed(||idx.page(&source,q,&p,&cancel).unwrap()),"page_no_count_ns":timed(||idx.page(&source,q,&no_count,&cancel).unwrap()),"deep_page_ns":deep.map(|_|timed(||idx.page(&source,q,&deep_page,&cancel).unwrap()))}));
        }
        let patterns = if args.iter().any(|s| s == "--pattern") {
            let rare_board = match &queries[1].1.position {
                Some(PositionQuery {
                    position: Position::Exact(start),
                    ..
                }) => start.board().unwrap(),
                _ => unreachable!(),
            };
            let mut masks = vec![];
            for (color, c) in [gigachess::Color::White, gigachess::Color::Black]
                .into_iter()
                .enumerate()
            {
                for (role, r) in [
                    gigachess::Role::Pawn,
                    gigachess::Role::Knight,
                    gigachess::Role::Bishop,
                    gigachess::Role::Rook,
                    gigachess::Role::Queen,
                    gigachess::Role::King,
                ]
                .into_iter()
                .enumerate()
                {
                    let bb = rare_board.piece_bb(c, r);
                    masks.push(PieceMask {
                        color: color as u8,
                        role: role as u8,
                        required: bb,
                        forbidden: !bb,
                    });
                }
            }
            let p = Pattern {
                masks,
                turn: None,
                ..Pattern::default()
            };
            let q = Query {
                filter: Filter::All,
                position: Some(PositionQuery {
                    position: Position::Partial {
                        masks: p.masks.clone(),
                        turn: None,
                    },
                    scope: Scope::Mainline,
                    occurrences: Occurrences::All,
                }),
                sort: Sort::Id,
            };
            let oracle = plybyte_conformance::query(&games, &q, &cancel).unwrap();
            let expected = oracle
                .iter()
                .map(|row| (row.header.id, row.hits.clone()))
                .collect::<BTreeMap<_, _>>();
            let candidates = idx.pattern_candidates(&source, &p, &cancel).unwrap();
            assert_eq!(
                idx.pattern_hits(&source, &p, Scope::Mainline, Occurrences::All, &cancel)
                    .unwrap(),
                expected
            );
            let mut ns = vec![];
            for _ in 0..5 {
                let t = Instant::now();
                assert_eq!(
                    idx.pattern_hits(&source, &p, Scope::Mainline, Occurrences::All, &cancel)
                        .unwrap(),
                    expected
                );
                ns.push(t.elapsed().as_nanos() as u64);
            }
            Some(
                serde_json::json!({"candidates":candidates.len(),"matches":expected.len(),"query_ns":ns,"description":"exact piece placement of rare real position, ignoring turn/castling/EP; replay-based pattern API"}),
            )
        } else {
            None
        };
        output.push(serde_json::json!({"mode":format!("{mode:?}"),"build_ns":build_ns,"reach_payload_bytes":idx.reach_payload_bytes(),"spill":spill.map(|s|serde_json::json!({"scratch_bytes":s.scratch_bytes,"max_partition_records":s.max_partition_records,"partitions":s.partitions})),"pattern":patterns,"positions":idx.position_count(),"posting_payload_bytes":idx.posting_payload_bytes(),"key_payload_bytes":idx.key_payload_bytes(),"metadata_payload_bytes":idx.metadata_payload_bytes(),"flat_sparse_allocated_bytes":idx.flat_sparse_allocated_bytes(),"aggregate_payload_bytes":idx.aggregate_payload_bytes(),"workloads":workloads}));
    }
    println!("{}",serde_json::to_string_pretty(&serde_json::json!({"games":n,"seed":(!pgn).then_some(123456789),"mainline_plies":plies,"all_plies":all_plies,"corpus":if annotated{"shared annotated PGN"}else if pgn{"shared PGN mainline projection"}else{"synthetic random legal mainlines"},"results":output,"limitations":"process-warm, single pass, payload excludes map overhead; --pgn mode omits variations and annotations, --annotated-pgn retains them"})).unwrap());
}
