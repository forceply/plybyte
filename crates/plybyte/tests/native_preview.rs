#![cfg(feature = "native")]
use plybyte::*;
use std::{io::Cursor as Input, path::PathBuf};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scratch() -> Scratch {
    let p = std::env::temp_dir().join(format!(
        "plybyte-preview-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&p).unwrap();
    Scratch(p)
}
fn opts() -> NativeOptions {
    NativeOptions {
        map_bytes: 64 * 1024 * 1024,
        ..Default::default()
    }
}
const PGN: &str = r#"[Event "Test"]
[Site "Site"]
[Date "2024.01.??"]
[White "Alpha"]
[Black "Beta"]
[Result "*"]

1. e4 {main comment} (1. d4 d5 {variation comment}) e5 2. Nf3 Nc6 *

[Event "Other"]
[White "Gamma"]
[Black "Beta"]
[Result "*"]

1. d4 d5 2. c4 *
"#;
fn query() -> Query {
    Query {
        filter: Filter::All,
        position: Some(PositionQuery {
            position: Position::Exact(Start::Standard),
            scope: Scope::AllVariations,
            occurrences: Occurrences::All,
        }),
        sort: Sort::Id,
    }
}
fn req() -> PageRequest {
    PageRequest {
        limit: 1,
        after: None,
        exact_total: true,
    }
}
#[allow(clippy::type_complexity)]
fn observations(
    db: &NativeDatabase,
) -> (
    Vec<Row>,
    Vec<Row>,
    std::collections::BTreeMap<Option<MoveWord>, OpeningStats>,
    Vec<(GameId, Vec<Hit>)>,
    Vec<records::PlayableRecord>,
) {
    db.read(&Cancel::default(), |s| {
        let q = query();
        let mut rows = vec![];
        let mut page = req();
        loop {
            let p = s.page(&q, &page)?;
            assert_eq!(p.exact_total, Some(2));
            rows.extend(p.rows);
            page.after = p.next;
            if page.after.is_none() {
                break;
            }
        }
        let q2 = Query {
            filter: Filter::Text {
                field: Field::EitherPlayer,
                mode: TextMatch::Prefix,
                value: "Al".into(),
            },
            position: None,
            sort: Sort::YearDescending,
        };
        let metadata = s.page(&q2, &req())?.rows;
        let q3 = advanced::FragmentQuery {
            look_for: advanced::parse_fragment("Pd4")?,
            scope: Scope::AllVariations,
            ..Default::default()
        };
        let mut hits = vec![];
        s.fragment(
            &q3,
            &Filter::All,
            &advanced::Criteria::default(),
            Occurrences::All,
            |id, h| {
                hits.push((id, h));
                Ok(())
            },
        )?;
        let mut games = vec![];
        s.visit(|g| {
            games.push(g);
            Ok(())
        })?;
        assert_eq!(s.verify()?, 2);
        Ok((rows, metadata, s.aggregate(&q)?, hits, games))
    })
    .unwrap()
}
#[test]
fn preview_workflow_all_index_combinations() {
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));
    let root = scratch();
    let path = root.0.join("db");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, IndexOptions::COMPACT, opts()).unwrap();
    let report = db.import_pgn(Input::new(PGN), 1, &c).unwrap();
    assert_eq!(report.committed, 2);
    let baseline = observations(&db);
    assert_eq!(baseline.0.len(), 2);
    assert_eq!(baseline.1.len(), 1);
    assert_eq!(baseline.3.len(), 2);
    assert!(!baseline.4[0].game.line.moves[0].alternatives.is_empty());
    let first = db.read(&c, |s| s.page(&query(), &req())).unwrap();
    let old_cursor = first.next.unwrap();
    for mask in [1, 2, 4, 3, 5, 6, 7, 0] {
        let indexes = IndexOptions {
            metadata: mask & 1 != 0,
            exact_positions: mask & 2 != 0,
            advanced_search: mask & 4 != 0,
        };
        let sid = db.snapshot_id().unwrap();
        db.set_indexes(sid, indexes, &c).unwrap();
        assert_eq!(db.read(&c, |s| Ok(s.indexes())).unwrap(), indexes);
        assert_eq!(observations(&db), baseline);
        assert!(db
            .read(&c, |s| s.page(
                &query(),
                &PageRequest {
                    after: Some(old_cursor.clone()),
                    ..req()
                }
            ))
            .is_err());
        let b = db.read(&c, |s| s.table_bytes()).unwrap();
        for (name, on) in [
            ("secondary", indexes.metadata),
            ("position-index", indexes.exact_positions),
            ("fragment-summary", indexes.advanced_search),
        ] {
            assert_eq!(b[name] > 0, on);
        }
    }
    db.set_indexes(db.snapshot_id().unwrap(), IndexOptions::REFERENCE, &c)
        .unwrap();
    let sid = db.snapshot_id().unwrap();
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(db
        .set_indexes(sid, IndexOptions::COMPACT, &cancelled)
        .is_err());
    assert_eq!(db.snapshot_id().unwrap(), sid);
    let mut r = baseline.4[0].clone();
    r.game.line.moves[0]
        .annotation
        .after
        .push("new comment".into());
    assert!(db
        .commit(
            sid,
            vec![
                Mutation::ReplaceRecord(r.clone()),
                Mutation::Delete(GameId(9999))
            ],
            &c
        )
        .is_err());
    assert_eq!(observations(&db), baseline);
    let (sid, _) = db
        .commit(sid, vec![Mutation::ReplaceRecord(r.clone())], &c)
        .unwrap();
    assert_eq!(db.read(&c, |s| s.record(GameId(1))).unwrap(), r);
    let (sid, ids) = db
        .commit(
            sid,
            vec![
                Mutation::Delete(GameId(2)),
                Mutation::InsertRecord(baseline.4[1].clone()),
            ],
            &c,
        )
        .unwrap();
    assert_eq!(ids, vec![GameId(3)]);
    db.rebuild_indexes(sid, &c).unwrap();
    db.reclaim_dictionary(db.snapshot_id().unwrap(), &c)
        .unwrap();
    let mut exported = vec![];
    db.read(&c, |s| s.export_records(&mut exported)).unwrap();
    let compact = root.0.join("compact");
    db.compact_copy(&compact).unwrap();
    db.close();
    let ro = NativeDatabase::open_read_only(&compact, opts()).unwrap();
    assert_eq!(ro.read(&c, |s| s.verify()).unwrap(), 2);
    assert!(ro
        .commit(
            ro.snapshot_id().unwrap(),
            vec![Mutation::Delete(GameId(1))],
            &c
        )
        .is_err());
    let mut copied = vec![];
    ro.read(&c, |s| s.export_records(&mut copied)).unwrap();
    assert_eq!(copied, exported);
    ro.close();
    let dest =
        NativeDatabase::create(&root.0.join("imported"), IndexOptions::PERSONAL, opts()).unwrap();
    assert_eq!(
        dest.import_records(Input::new(&exported), 2, &c)
            .unwrap()
            .committed,
        2
    );
    let mut records = vec![];
    dest.read(&c, |s| {
        s.visit(|r| {
            records.push(r);
            Ok(())
        })
    })
    .unwrap();
    let expected: Vec<records::PlayableRecord> = std::str::from_utf8(&exported)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    for (a, b) in records.iter().zip(expected) {
        let mut b = b;
        b.game.header.id = a.game.header.id;
        assert_eq!(a, &b);
    }
    dest.close();
}
#[test]
fn partial_import_reports_durable_prefix() {
    let root = scratch();
    let db = NativeDatabase::create(&root.0.join("db"), IndexOptions::COMPACT, opts()).unwrap();
    let c = Cancel::default();
    let report = db
        .import_pgn(
            Input::new(format!("{PGN}\n[White \"Bad\"]\n\n1. Zzz *")),
            1,
            &c,
        )
        .unwrap_err();
    assert_eq!(report.progress.committed, 2);
    assert_eq!(db.read(&c, |s| s.count()).unwrap(), 2);
    db.close();
}
