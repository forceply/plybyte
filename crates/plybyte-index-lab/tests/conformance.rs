#![cfg(feature = "experiments")]
use gigachess::{Board, Move, Role, Square};
use plybyte_core::*;
use plybyte_index_lab::*;
use std::{cell::Cell, collections::BTreeMap};

struct Memory {
    id: SnapshotId,
    games: BTreeMap<GameId, Game>,
    reads: Cell<usize>,
}
impl Source for Memory {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.reads.set(self.reads.get() + 1);
        self.games.get(&id).cloned().ok_or(Error::NotFound)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.games
            .get(&id)
            .map(|g| g.header.clone())
            .ok_or(Error::NotFound)
    }
}
fn make(start: Start, words: Vec<u16>, id: u64) -> Game {
    let mut g = plybyte_conformance::sample_game();
    g.header.id = GameId(id);
    g.start = start;
    g.header.mainline_plies = words.len() as u32;
    g.line.moves = words
        .into_iter()
        .map(|word| Node {
            word,
            annotation: Annotation {
                before: vec![],
                after: vec![],
                nags: vec![],
            },
            alternatives: vec![],
        })
        .collect();
    g
}
fn fen(f: &str) -> Start {
    let b = gigachess::fen::parse_fen(f).unwrap();
    Start::Board96(b.to_board96().unwrap().to_vec())
}
fn word(a: &str, b: &str, r: Option<Role>) -> u16 {
    Move::new(
        Square::from_alg(a).unwrap(),
        Square::from_alg(b).unwrap(),
        r,
    )
    .word()
}
fn q(p: Position, s: Scope, o: Occurrences) -> Query {
    Query {
        position: Some(PositionQuery {
            position: p,
            scope: s,
            occurrences: o,
        }),
        filter: Filter::All,
        sort: Sort::Id,
    }
}
#[test]
fn all_modes_against_oracle() {
    let mut games = Vec::new();
    for i in 1..=12 {
        let mut g = plybyte_conformance::sample_game();
        g.header.id = GameId(i);
        g.header.date.year = Some(2000 + i as u16);
        games.push(g);
    }
    let ep = fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1");
    let no_ep = fen("4k3/8/8/3pP3/8/8/8/4K3 w - - 8 9");
    let rights = fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
    let no_rights = fen("r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1");
    let x960 = fen("rkr5/8/8/8/8/8/8/RKR5 w ACac - 0 1");
    for (i, s) in [
        ep.clone(),
        no_ep.clone(),
        rights.clone(),
        no_rights.clone(),
        x960.clone(),
    ]
    .into_iter()
    .enumerate()
    {
        games.push(make(s, vec![], 100 + i as u64));
    }
    let promo = fen("4k3/P7/8/8/8/8/8/4K3 w - - 0 1");
    for (i, r) in [Role::Knight, Role::Bishop, Role::Rook, Role::Queen]
        .into_iter()
        .enumerate()
    {
        games.push(make(
            promo.clone(),
            vec![word("a7", "a8", Some(r))],
            200 + i as u64,
        ));
    }
    let mut transposed = Vec::new();
    for seq in [
        [("g1", "f3"), ("g8", "f6"), ("b1", "c3"), ("b8", "c6")],
        [("b1", "c3"), ("b8", "c6"), ("g1", "f3"), ("g8", "f6")],
    ] {
        let words: Vec<_> = seq.into_iter().map(|(a, b)| word(a, b, None)).collect();
        let mut board = Board::startpos();
        for &w in &words {
            board.play(Move::from_word(w)).unwrap();
        }
        transposed.push(Start::Board96(board.to_board96().unwrap().to_vec()));
        games.push(make(Start::Standard, words, 300 + transposed.len() as u64));
    }
    let mut queries = vec![];
    for p in [
        Start::Standard,
        ep,
        no_ep,
        rights,
        no_rights,
        x960,
        promo,
        transposed[0].clone(),
    ] {
        for scope in [Scope::Mainline, Scope::AllVariations] {
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                queries.push(q(Position::Exact(p.clone()), scope, occ));
            }
        }
    }
    queries.push(q(
        Position::Partial {
            masks: vec![PieceMask {
                color: 0,
                role: 1,
                required: 1 << 21,
                forbidden: 1 << 6,
            }],
            turn: None,
        },
        Scope::AllVariations,
        Occurrences::All,
    ));
    let mut filtered = queries[3].clone();
    filtered.filter = Filter::Year {
        min: 2002,
        max: 2008,
    };
    filtered.sort = Sort::YearDescending;
    queries.push(filtered);
    let id = SnapshotId {
        source: [42; 16],
        generation: 9,
    };
    let mut source = Memory {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
        reads: Cell::new(0),
    };
    let cancel = Cancel::default();
    for mode in [
        Mode::GameIds,
        Mode::Ply,
        Mode::NextMove,
        Mode::Adaptive,
        Mode::AdaptiveCached,
        Mode::Roaring,
    ] {
        let idx = Index::build(id, games.iter().cloned().rev(), mode, &cancel).unwrap();
        for query in &queries {
            let exp = plybyte_conformance::query(&games, query, &cancel).unwrap();
            source.reads.set(0);
            assert_eq!(
                idx.query(&source, query, &cancel).unwrap(),
                exp,
                "{mode:?} {query:?}"
            );
            assert_eq!(
                idx.aggregate(&source, query, &cancel).unwrap(),
                plybyte_conformance::aggregate(&exp)
            );
            if matches!(mode, Mode::NextMove | Mode::Adaptive | Mode::AdaptiveCached) {
                assert_eq!(source.reads.get(), 0);
            }
            let mut all = vec![];
            let mut after = None;
            loop {
                let p = idx
                    .page(
                        &source,
                        query,
                        &PageRequest {
                            limit: 3,
                            after,
                            exact_total: true,
                        },
                        &cancel,
                    )
                    .unwrap();
                assert_eq!(p.exact_total, Some(exp.len() as u64));
                all.extend(p.rows);
                after = p.next;
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(all, exp);
        }
        let stale = idx
            .page(
                &source,
                &queries[3],
                &PageRequest {
                    limit: 1,
                    after: None,
                    exact_total: true,
                },
                &cancel,
            )
            .unwrap()
            .next
            .unwrap();
        assert_eq!(
            idx.page(
                &source,
                &queries[0],
                &PageRequest {
                    limit: 1,
                    after: Some(stale),
                    exact_total: true
                },
                &cancel
            ),
            Err(Error::StaleCursor)
        );
        source.id.generation += 1;
        assert_eq!(
            idx.query(&source, &queries[0], &cancel),
            Err(Error::Conflict)
        );
        source.id.generation -= 1;
        let stop = Cancel::default();
        stop.cancel();
        assert_eq!(
            idx.query(&source, &queries[0], &stop),
            Err(Error::Cancelled)
        );
    }
}
