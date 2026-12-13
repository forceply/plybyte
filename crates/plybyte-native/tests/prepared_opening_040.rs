use chessdb::{
    metadata::{PartialDate, Score},
    profile::Profile,
    query::{ExactPosition, Expr, PageRequest, Query, Sort},
    read::{
        OpeningCount, OpeningPreparationLimits, OpeningRows, OpeningStatistics,
        PreparedOpening as _, PreparedOpeningExplorer, Session as _,
    },
    record::{
        records::{PlayableRecord, RecordAttributes},
        Annotation, Cancel, Entity, Error, Fact, Game, Header, Line, Node, Start,
    },
};
use chessdb_conformance::{check_prepared_opening, GoldenOpening, GoldenPreparedOpening};
use gigachess::{Board, Move, Square};
use plybyte_core::GameId;
use plybyte_native::{IndexOptions, Mutation, NativeDatabase, NativeOptions};
use std::path::PathBuf;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "plybyte-prepared-040-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_record(id: u64, score: Score, w_elo: u32, b_elo: u32, moves: &[Move]) -> PlayableRecord {
    let game = Game {
        header: Header {
            id: GameId(id),
            white: Entity {
                id: None,
                name: Some(format!("White{id}")),
            },
            black: Entity {
                id: None,
                name: Some(format!("Black{id}")),
            },
            event: Entity {
                id: None,
                name: Some("PlyByte030".into()),
            },
            site: Entity {
                id: None,
                name: Some("Local".into()),
            },
            date: PartialDate {
                year: 2024,
                month: Some(5),
                day: Some(1 + (id as u8 % 20)),
            },
            white_elo: Fact::Value(w_elo),
            black_elo: Fact::Value(b_elo),
            result: Fact::Value(score),
            eco: None,
            round: None,
            tags: Default::default(),
            mainline_plies: moves.len() as u32,
        },
        start: Start::Standard,
        line: Line {
            initial_comments: Vec::new(),
            moves: moves
                .iter()
                .map(|m| Node {
                    word: m.word(),
                    annotation: Annotation {
                        before: Vec::new(),
                        after: Vec::new(),
                        nags: Vec::new(),
                    },
                    alternatives: Vec::new(),
                })
                .collect(),
        },
    };
    PlayableRecord {
        attributes: RecordAttributes::authored(&game).expect("attributes"),
        game,
    }
}

#[test]
fn plybyte_prepared_opening_conformance_and_generation_invalidation() {
    let dir = temp_dir("conformance");
    let cancel = Cancel::default();
    let db_path = dir.join("test.plybyte");
    let indexes = IndexOptions {
        metadata: true,
        exact_positions: true,
        advanced_search: true,
    };
    let db = NativeDatabase::create(&db_path, indexes, NativeOptions::default())
        .expect("create plybyte");

    let e4 = Move::quiet(Square::from_coords(4, 1), Square::from_coords(4, 3));
    let e5 = Move::quiet(Square::from_coords(4, 6), Square::from_coords(4, 4));
    let c5 = Move::quiet(Square::from_coords(2, 6), Square::from_coords(2, 4));
    let nf3 = Move::quiet(Square::from_coords(6, 0), Square::from_coords(5, 2));

    let recs = [
        make_record(1, Score::WhiteWin, 2700, 2650, &[e4, e5, nf3]),
        make_record(2, Score::Draw, 2600, 2620, &[e4, c5, nf3]),
        make_record(3, Score::BlackWin, 2500, 2580, &[e4, c5]),
    ];
    let sid = db.read(&cancel, |s| Ok(s.snapshot())).unwrap();
    let (sid, _) = db
        .commit(
            sid,
            recs.into_iter().map(Mutation::InsertRecord).collect(),
            &cancel,
        )
        .expect("commit initial batch");

    let start = Board::startpos();
    let mut after_e4 = start;
    let _ = after_e4.play_checkered(e4);
    let target = ExactPosition::from_board(&after_e4);
    let mismatch_target = ExactPosition::from_board(&start);
    let query = Query::new(Expr::True).with_sort(Sort::WhiteEloDescending);

    let (rows, stats) = db
        .read(&cancel, |s| {
            assert!(s
                .profiles()
                .iter()
                .any(|p| p.profile == Profile::PreparedOpeningExplorer));
            assert_eq!(s.opening_count(&query, &target)?, 3);
            let rows = s.opening_rows(&query, &target, &PageRequest::new(10)?.with_total())?;
            let stats = s.opening_statistics(&query, &target)?;
            Ok((rows, stats))
        })
        .expect("ordinary opening");

    let golden = GoldenPreparedOpening {
        opening: GoldenOpening {
            query: &query,
            target: &target,
            rows: &rows.rows,
            continuations: &stats.continuations,
        },
        additional_sorts: &[
            Sort::Id,
            Sort::BlackEloDescending,
            Sort::StrongestDescending,
            Sort::DateAscending,
            Sort::DateDescending,
        ],
        mismatch_target: &mismatch_target,
        stale_database: None,
    };
    check_prepared_opening(&db, &golden).expect("PlyByte check_prepared_opening");

    // Prepare across read scopes, then commit a mutation and verify StaleCursor invalidation.
    let prepared = db
        .read(&cancel, |s| {
            s.prepare_opening(&query, &target, OpeningPreparationLimits::default())
        })
        .expect("prepare");
    assert!(prepared.retained_bytes() > 0);
    db.read(&cancel, |s| {
        assert_eq!(s.prepared_opening_count(&prepared)?, 3);
        Ok(())
    })
    .expect("same-generation reuse");

    // Commit a new record — advances MVCC generation and invalidates `prepared`.
    let extra = make_record(4, Score::WhiteWin, 2750, 2710, &[e4, e5]);
    db.commit(sid, vec![Mutation::InsertRecord(extra)], &cancel)
        .expect("commit mutation");

    let stale = db.read(&cancel, |s| s.prepared_opening_count(&prepared));
    assert!(matches!(stale, Err(Error::StaleCursor)));

    // Tight resource limit fails closed.
    let tight = OpeningPreparationLimits {
        max_matches: 1,
        ..OpeningPreparationLimits::default()
    };
    let limited = db.read(&cancel, |s| s.prepare_opening(&query, &target, tight));
    assert!(matches!(limited, Err(Error::ResourceLimit)));

    let _ = std::fs::remove_dir_all(&dir);
}
