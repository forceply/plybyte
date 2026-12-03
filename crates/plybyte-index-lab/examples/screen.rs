use gigachess::{Board, Move};
use plybyte_core::*;
use plybyte_index_lab::*;
use std::{collections::BTreeMap, hint::black_box, time::Instant};

struct Memory {
    snapshot: SnapshotId,
    games: BTreeMap<GameId, Game>,
}
impl Source for Memory {
    fn id(&self) -> SnapshotId {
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
        g.header.date.year = Some(1990 + (i % 35) as u16);
        g.header.white_elo = Some(1600 + (i % 1000) as u16);
        g.header.black_elo = Some(1800 + (i % 900) as u16);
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
                    .find(|m| m.from().0 == 12 && m.to().0 == 28)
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
    let (games, rare) = generate(n);
    let source = Memory {
        snapshot: SnapshotId {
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
            scope: Scope::Mainline,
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
                Filter::And(vec![
                    Filter::Year {
                        min: 2005,
                        max: 2020,
                    },
                    Filter::EloBoth {
                        min: 2100,
                        max: 2600,
                    },
                ]),
            ),
        ),
    ];
    let expected: Vec<_> = queries
        .iter()
        .map(|(_, q)| plybyte_conformance::query(&games, q, &cancel).unwrap())
        .collect();
    let mut output = Vec::new();
    for mode in [
        Mode::GameIds,
        Mode::Ply,
        Mode::NextMove,
        Mode::Adaptive,
        Mode::AdaptiveCached,
        Mode::Roaring,
    ] {
        let t = Instant::now();
        let idx = Index::build(source.id(), games.iter().cloned(), mode, &cancel).unwrap();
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
            workloads.push(serde_json::json!({"name":name,"count":exp.len(),"query_ns":timed(||idx.query(&source,q,&cancel).unwrap()),"aggregate_ns":timed(||idx.aggregate(&source,q,&cancel).unwrap()),"page_ns":timed(||idx.page(&source,q,&p,&cancel).unwrap())}));
        }
        output.push(serde_json::json!({"mode":format!("{mode:?}"),"build_ns":build_ns,"positions":idx.position_count(),"posting_payload_bytes":idx.posting_payload_bytes(),"aggregate_payload_bytes":idx.aggregate_payload_bytes(),"workloads":workloads}));
    }
    println!("{}",serde_json::to_string_pretty(&serde_json::json!({"games":n,"seed":123456789,"plies":12,"results":output,"limitations":"synthetic random legal mainlines, process-warm, single pass, excludes map and key overhead"})).unwrap());
}
