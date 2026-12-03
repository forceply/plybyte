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

#[cfg(unix)]
#[test]
fn lease_safe_explicit_reclaim_preserves_live_and_unknown_files() {
    let t = Temp::new();
    let c = Cancel::default();
    create(&t.0, sid(), 1, [Ok(game(1))], &c).unwrap();
    let old = Sealed::open(&t.0).unwrap();
    assert_eq!(old.id(), sid());
    let next = append(&t.0, sid(), [Ok(game(2))], &c).unwrap();
    assert!(append(&t.0, next, [Ok(game(3)), Err(Error::Cancelled)], &c).is_err());
    let current = compact(&t.0, next, &c).unwrap();
    assert_eq!(old.game(GameId(1), &c).unwrap(), game(1));
    assert_eq!(reclaim(&t.0, current, true, &c), Err(Error::Conflict));
    drop(old);
    let extra = t.0.join("seg-999-0");
    fs::create_dir(&extra).unwrap();
    fs::write(extra.join("unrecognized"), b"keep").unwrap();
    let symlink = t.0.join("seg-999-1");
    std::os::unix::fs::symlink(&extra, &symlink).unwrap();
    let dry = reclaim(&t.0, current, false, &c).unwrap();
    assert_eq!(dry.segments.len(), 3);
    assert!(dry.bytes > 0);
    assert!(!dry.executed);
    let report = reclaim(&t.0, current, true, &c).unwrap();
    assert_eq!(report.segments, dry.segments);
    assert_eq!(report.bytes, dry.bytes);
    assert!(report.executed);
    assert!(extra.join("unrecognized").exists());
    assert!(symlink.exists());
    assert!(reclaim(&t.0, current, false, &c)
        .unwrap()
        .segments
        .is_empty());
    let live = Sealed::open(&t.0).unwrap();
    assert_eq!(live.verify(&c).unwrap().games, 2);
    assert_eq!(live.game(GameId(2), &c).unwrap(), game(2));
}
#[cfg(unix)]
#[test]
fn legacy_manifest_is_readable_but_not_reclaimable() {
    let t = Temp::new();
    let c = Cancel::default();
    create(&t.0, sid(), 1, [Ok(game(1))], &c).unwrap();
    let path = t.0.join("manifest.json");
    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    m["version"] = 1.into();
    fs::write(&path, serde_json::to_vec(&m).unwrap()).unwrap();
    fs::remove_file(t.0.join("readers.lock")).unwrap();
    assert_eq!(
        Sealed::open(&t.0).unwrap().game(GameId(1), &c).unwrap(),
        game(1)
    );
    assert!(matches!(
        reclaim(&t.0, sid(), true, &c),
        Err(Error::Unsupported(_))
    ));
}
#[cfg(unix)]
#[test]
fn manifest_publication_io_failure_preserves_generation() {
    let t = Temp::new();
    let c = Cancel::default();
    create(&t.0, sid(), 1, [Ok(game(1))], &c).unwrap();
    fs::create_dir(t.0.join("manifest.pending")).unwrap();
    assert!(matches!(
        append(&t.0, sid(), [Ok(game(2))], &c),
        Err(Error::Io(_))
    ));
    assert_eq!(Sealed::open(&t.0).unwrap().id(), sid());
    fs::remove_dir(t.0.join("manifest.pending")).unwrap();
    let next = append(&t.0, sid(), [Ok(game(2))], &c).unwrap();
    assert_eq!(Sealed::open(&t.0).unwrap().id(), next);
}
#[cfg(target_os = "linux")]
#[test]
fn isolated_disk_full_preserves_generation() {
    // Only invoked in the isolated runner-owned 2 MiB filesystem.
    let Some(path) = std::env::var_os("P2_ENOSPC_ROOT") else {
        return;
    };
    let root = PathBuf::from(path).join("db");
    let c = Cancel::default();
    create(&root, sid(), 1, [Ok(game(1))], &c).unwrap();
    let mut huge = game(2);
    huge.line.initial_comments.push("x".repeat(3 * 1024 * 1024));
    let e = append(&root, sid(), [Ok(huge)], &c).unwrap_err();
    assert!(
        matches!(&e,Error::Io(s) if s.contains("No space left on device")),
        "{e:?}"
    );
    let r = Sealed::open(&root).unwrap();
    assert_eq!(r.id(), sid());
    assert_eq!(r.verify(&c).unwrap().games, 1);
    drop(r);
    assert!(!reclaim(&root, sid(), true, &c).unwrap().segments.is_empty());
    let next = append(&root, sid(), [Ok(game(2))], &c).unwrap();
    assert_eq!(Sealed::open(&root).unwrap().id(), next);
}

#[cfg(feature = "compressed-annotations")]
#[test]
fn compressed_annotations_lifecycle_and_corruption() {
    let tmp = Temp::new();
    let c = Cancel::default();
    let mut games = plybyte_conformance::fixtures::semantic_games().unwrap();
    for (i, g) in games.iter_mut().enumerate() {
        g.header.id = GameId(i as u64 + 1);
        g.line
            .initial_comments
            .push("שלום — variation ".repeat(1024));
    }
    let count = games.len() as u64;
    create_compressed(&tmp.0, sid(), count, &c, |emit| {
        for g in &games {
            emit(g.clone())?;
        }
        Ok(())
    })
    .unwrap();
    let old = Sealed::open(&tmp.0).unwrap();
    for strategy in [
        ReadStrategy::LegacySeek,
        ReadStrategy::Positioned,
        ReadStrategy::Buffered,
    ] {
        let r = Sealed::open_with(&tmp.0, strategy).unwrap();
        assert_eq!(r.verify(&c).unwrap().games, count);
        for g in &games {
            assert_eq!(r.game(g.header.id, &c).unwrap(), *g);
        }
        let mut actual = Vec::new();
        r.stream(&c, &mut |g| {
            actual.push(g);
            Ok(())
        })
        .unwrap();
        assert_eq!(actual, games);
    }
    let next = append(&tmp.0, sid(), [Ok(game(count + 1))], &c).unwrap();
    assert_eq!(old.count(), count);
    let final_id = compact(&tmp.0, next, &c).unwrap();
    assert!(matches!(
        reclaim(&tmp.0, final_id, true, &c),
        Err(Error::Conflict)
    ));
    drop(old);
    reclaim(&tmp.0, final_id, true, &c).unwrap();
    let latest = Sealed::open(&tmp.0).unwrap();
    assert_eq!(latest.count(), count + 1);
    assert_eq!(latest.verify(&c).unwrap().games, count + 1);
    for g in &games {
        assert_eq!(latest.game(g.header.id, &c).unwrap(), *g);
    }
    drop(latest);
    let m: serde_json::Value =
        serde_json::from_slice(&fs::read(tmp.0.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(m["version"], 3);
    let path = tmp
        .0
        .join(m["segments"][0]["name"].as_str().unwrap())
        .join("annotations");
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(bytes[0], 1);
    bytes[1..5].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(path, bytes).unwrap();
    let r = Sealed::open(&tmp.0).unwrap();
    assert!(matches!(r.game(GameId(1), &c), Err(Error::Corrupt(_))));
    assert!(r.verify(&c).is_err());
}
