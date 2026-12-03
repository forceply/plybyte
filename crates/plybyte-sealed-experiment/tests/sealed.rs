use plybyte_conformance::{assert_snapshot, sample_game};
use plybyte_core::*;
use plybyte_sealed_experiment::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static ID: AtomicU64 = AtomicU64::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "plybyte-p2-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn game(id: u64) -> Game {
    let mut g = sample_game();
    g.header.id = GameId(id);
    g.header.date.year = (!id.is_multiple_of(3)).then_some(2000 + (id % 5) as u16);
    g.header.black_elo = (id.is_multiple_of(2)).then_some(2300);
    g.header.black.name = (id.is_multiple_of(2)).then_some("李".into());
    g.header.white.name = Some(
        if id.is_multiple_of(2) {
            "Åsa"
        } else {
            "Борис"
        }
        .into(),
    );
    g
}
fn sid() -> SnapshotId {
    SnapshotId {
        source: [7; 16],
        generation: 1,
    }
}
fn all() -> Query {
    Query {
        filter: Filter::All,
        position: None,
        sort: Sort::Id,
    }
}
#[test]
fn lifecycle_and_exact_queries() {
    let tmp = Temp::new();
    let c = Cancel::default();
    let gs: Vec<_> = (1..=13).map(game).collect();
    create(&tmp.0, sid(), 20, gs.clone().into_iter().map(Ok), &c).unwrap();
    let old = Sealed::open(&tmp.0).unwrap();
    assert_eq!(old.high_water(), 20);
    let raw: Vec<u8> = gs[0]
        .line
        .moves
        .iter()
        .flat_map(|n| n.word.to_le_bytes())
        .collect();
    assert_eq!(old.move_bytes(GameId(1)).unwrap(), raw);
    for sort in [
        Sort::Id,
        Sort::YearAscending,
        Sort::YearDescending,
        Sort::WhiteEloDescending,
    ] {
        for filter in [
            Filter::All,
            Filter::And(vec![
                Filter::Text {
                    field: Field::EitherPlayer,
                    mode: TextMatch::Exact,
                    value: "åSA".into(),
                },
                Filter::EloBoth {
                    min: 2200,
                    max: 2500,
                },
                Filter::Year {
                    min: 2000,
                    max: 2004,
                },
            ]),
            Filter::Not(Box::new(Filter::Year {
                min: 2000,
                max: 2004,
            })),
            Filter::Text {
                field: Field::Site,
                mode: TextMatch::Contains,
                value: "absent".into(),
            },
        ] {
            assert_snapshot(
                &old,
                &gs,
                &Query {
                    filter,
                    position: None,
                    sort,
                },
                3,
            )
            .unwrap();
        }
    }
    let page = old
        .query(
            &all(),
            &PageRequest {
                limit: 2,
                after: None,
                exact_total: true,
            },
            &c,
        )
        .unwrap();
    let cursor = page.next.unwrap();
    assert_eq!(
        append(&tmp.0, sid(), [Ok(game(15))], &c),
        Err(Error::Conflict)
    );
    let next = append(&tmp.0, sid(), [Ok(game(21)), Ok(game(22))], &c).unwrap();
    assert_eq!(old.count(), 13);
    assert_eq!(old.game(GameId(21), &c), Err(Error::NotFound));
    let new = Sealed::open(&tmp.0).unwrap();
    assert_eq!(new.count(), 15);
    assert_eq!(new.id(), next);
    assert_eq!(
        new.query(
            &all(),
            &PageRequest {
                limit: 2,
                after: Some(cursor),
                exact_total: true
            },
            &c
        ),
        Err(Error::StaleCursor)
    );
    let compacted = compact(&tmp.0, next, &c).unwrap();
    let final_db = Sealed::open(&tmp.0).unwrap();
    assert_eq!(final_db.id(), compacted);
    assert_eq!(final_db.high_water(), 22);
    assert_eq!(new.game(GameId(21), &c).unwrap(), game(21));
    assert_eq!(final_db.verify(&c).unwrap().games, 15);
    let dst = Temp::new();
    seal(&dst.0, &final_db, 22, &c).unwrap();
    let copy = Sealed::open(&dst.0).unwrap();
    assert_eq!(copy.id(), compacted);
    assert_eq!(copy.game(GameId(1), &c).unwrap(), gs[0]);
}
#[test]
fn interrupted_append_and_corruption() {
    let tmp = Temp::new();
    let c = Cancel::default();
    create(&tmp.0, sid(), 1, [Ok(game(1))], &c).unwrap();
    // Error after writing a valid game leaves old manifest visible, orphan not reused.
    assert!(append(&tmp.0, sid(), [Ok(game(2)), Err(Error::Cancelled)], &c).is_err());
    let old = Sealed::open(&tmp.0).unwrap();
    assert_eq!(old.id(), sid());
    assert_eq!(old.count(), 1);
    let next = append(&tmp.0, sid(), [Ok(game(2))], &c).unwrap();
    let db = Sealed::open(&tmp.0).unwrap();
    assert_eq!(db.id(), next);
    let path = tmp.0.join("seg-1-0/moves");
    let mut b = fs::read(&path).unwrap();
    b[0] ^= 1;
    fs::write(path, b).unwrap();
    assert!(matches!(db.verify(&c), Err(Error::Corrupt(_))));
}
#[test]
fn invalid_and_cancelled_publications() {
    let t = Temp::new();
    let c = Cancel::default();
    let mut bad = game(1);
    bad.line.moves[0].word = 0x9000;
    assert!(create(&t.0, sid(), 1, [Ok(bad)], &c).is_err());
    assert!(!t.0.join("manifest.json").exists());
    c.cancel();
    assert_eq!(
        create(&t.0, sid(), 1, [Ok(game(1))], &c),
        Err(Error::Cancelled)
    );
    assert!(!t.0.join("manifest.json").exists());
}

#[cfg(unix)]
#[test]
fn child_interrupted_writer() {
    let Some(root) = std::env::var_os("PLYBYTE_P2_CRASH_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let games = std::iter::once(Ok(game(2))).chain(std::iter::once_with(|| {
        fs::write(root.join("child-ready"), b"ready").unwrap();
        loop {
            std::thread::park();
        }
    }));
    append(&root, sid(), games, &Cancel::default()).unwrap();
}

#[cfg(unix)]
#[test]
fn killed_publisher_releases_lock_and_preserves_snapshot() {
    let t = Temp::new();
    let c = Cancel::default();
    create(&t.0, sid(), 1, [Ok(game(1))], &c).unwrap();
    let pinned = Sealed::open(&t.0).unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_interrupted_writer"])
        .env("PLYBYTE_P2_CRASH_ROOT", &t.0)
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !t.0.join("child-ready").exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let ready = t.0.join("child-ready").exists();
    let blocked = append(&t.0, sid(), [Ok(game(3))], &c);
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
    assert!(ready);
    assert_eq!(blocked, Err(Error::Conflict));
    assert_eq!(Sealed::open(&t.0).unwrap().id(), sid());
    let next = append(&t.0, sid(), [Ok(game(2))], &c).unwrap();
    assert_eq!(pinned.count(), 1);
    let reopened = Sealed::open(&t.0).unwrap();
    assert_eq!(reopened.id(), next);
    assert_eq!(reopened.game(GameId(2), &c).unwrap(), game(2));
    assert_eq!(reopened.verify(&c).unwrap().games, 2);
}

#[test]
fn positioned_and_legacy_equal_for_sparse_ids_and_concurrent_reads() {
    let t = Temp::new();
    let c = Cancel::default();
    let games: Vec<_> = [1, 2, 5, 8, 10].into_iter().map(game).collect();
    create(&t.0, sid(), 10, games.clone().into_iter().map(Ok), &c).unwrap();
    let a = Sealed::open_with(&t.0, ReadStrategy::LegacySeek).unwrap();
    let b = Sealed::open_with(&t.0, ReadStrategy::Positioned).unwrap();
    for (i, g) in games.iter().enumerate() {
        assert_eq!(b.game_id_at(i as u64).unwrap(), g.header.id);
        assert_eq!(
            a.game(g.header.id, &c).unwrap(),
            b.game(g.header.id, &c).unwrap()
        );
        assert_eq!(
            a.move_bytes(g.header.id).unwrap(),
            b.move_bytes(g.header.id).unwrap()
        );
    }
    assert_eq!(b.game_id_at(5), Err(Error::NotFound));
    assert_eq!(b.header(GameId(3)), Err(Error::NotFound));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..20 {
                    for g in &games {
                        assert_eq!(b.game(g.header.id, &c).unwrap(), *g);
                    }
                }
            });
        }
    });
    assert_snapshot(&a, &games, &all(), 2).unwrap();
    assert_snapshot(&b, &games, &all(), 2).unwrap();
}

#[test]
fn buffered_scan_spans_blocks_and_preserves_sparse_ids() {
    let t = Temp::new();
    let c = Cancel::default();
    let games: Vec<_> = (1..=750).map(|i| game(i * 2)).collect();
    create(&t.0, sid(), 1500, games.clone().into_iter().map(Ok), &c).unwrap();
    let r = Sealed::open_with(&t.0, ReadStrategy::Buffered).unwrap();
    let mut observed = Vec::new();
    r.stream(&c, &mut |g| {
        observed.push(g);
        Ok(())
    })
    .unwrap();
    assert_eq!(observed, games);
    assert_snapshot(&r, &games, &all(), 51).unwrap();
    let cancel = Cancel::default();
    let mut seen = 0;
    assert_eq!(
        r.stream(&cancel, &mut |_| {
            seen += 1;
            if seen == 17 {
                cancel.cancel();
            }
            Ok(())
        }),
        Err(Error::Cancelled)
    );
    assert_eq!(seen, 17);
}

#[test]
fn shared_semantic_games_preserved_and_metadata_conformant() {
    use plybyte_conformance::{
        fixtures::{semantic_games, semantic_queries},
        suite::assert_query_path,
    };
    let t = Temp::new();
    let c = Cancel::default();
    let gs = semantic_games().unwrap();
    create(
        &t.0,
        sid(),
        gs.len() as u64,
        gs.clone().into_iter().map(Ok),
        &c,
    )
    .unwrap();
    let r = Sealed::open_with(&t.0, ReadStrategy::Buffered).unwrap();
    let mut got = Vec::new();
    r.stream(&c, &mut |g| {
        got.push(g);
        Ok(())
    })
    .unwrap();
    assert_eq!(got, gs);
    for q in semantic_queries(&gs)
        .into_iter()
        .filter(|q| q.position.is_none())
    {
        assert_query_path(
            r.id(),
            &gs,
            &q,
            3,
            |q, p, c| r.query(q, p, c),
            |q, c| r.aggregate(q, c),
        )
        .unwrap();
    }
    assert_eq!(r.verify(&c).unwrap().games, gs.len() as u64);
}

#[test]
fn complete_annotated_pgn_roundtrip_and_invalid_import() {
    let t = Temp::new();
    let c = Cancel::default();
    let input = r#"[Event "P2"]
[White "Åsa"]
[Black "Иван"]
[Result "*"]
[Date "2026.??.??"]

{initial} 1. {before} e4!? $14 {[%eval 0.25] עברית} (1. d4 $5 d5 (1... Nf6)) e5 2. Nf3 *

[SetUp "1"]
[FEN "4k3/P7/8/8/8/8/8/4K3 w - - 0 1"]
[Result "*"]

1. a8=N (1. a8=Q+) *
"#;
    let mut expected = Vec::new();
    pgn::read_pgn(input.as_bytes(), &c, |g| {
        expected.push(g);
        Ok(())
    })
    .unwrap();
    create_pgn(&t.0, sid(), 2, input.as_bytes(), &c).unwrap();
    let r = Sealed::open(&t.0).unwrap();
    let mut exported = Vec::new();
    r.export(ExchangeFormat::Pgn, &mut exported, &c).unwrap();
    let mut actual = Vec::new();
    pgn::read_pgn(exported.as_slice(), &c, |g| {
        actual.push(g);
        Ok(())
    })
    .unwrap();
    assert_eq!(actual, expected);
    let bad = Temp::new();
    assert!(create_pgn(&bad.0, sid(), 2, "1. e4 *\n\n1. e5 *".as_bytes(), &c).is_err());
    assert!(!bad.0.join("manifest.json").exists());
    let bad = Temp::new();
    assert!(create_pgn(&bad.0, sid(), 3, input.as_bytes(), &c).is_err());
    assert!(!bad.0.join("manifest.json").exists());
}
