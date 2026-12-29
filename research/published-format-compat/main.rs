//! Published 0.3.0 -> 0.4.0 current-format qualification. Both arms compile
//! this identical synthetic public-interface probe in independent workspaces.
use plybyte::{research::*, *};
use serde_json::{json, Value};
use std::{fs, io::Cursor as Input, path::Path};

const PGN: &str = r#"[Event "Receipt fixture alpha"]
[Site "Synthetic"]
[Date "2024.01.??"]
[White "Alpha"]
[Black "Beta"]
[Result "*"]

1. e4 {main comment} (1. d4 d5 {variation comment}) e5 2. Nf3 Nc6 *

[Event "Receipt fixture beta"]
[White "Gamma"]
[Black "Beta"]
[Result "*"]

1. d4 d5 2. c4 $1 *
"#;
const OLD_KEY: MutationKey = MutationKey([79; 16]);
const NEW_KEY: MutationKey = MutationKey([80; 16]);
fn options() -> NativeOptions {
    NativeOptions {
        map_bytes: 64 * 1024 * 1024,
        ..Default::default()
    }
}
fn query() -> Query {
    Query {
        filter: Filter::All,
        position: None,
        sort: Sort::Id,
    }
}
fn request(after: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: 1,
        after,
        exact_total: true,
    }
}
fn value_receipt(r: &CommitReceipt) -> Value {
    json!({"snapshot":r.snapshot,"inserted":r.inserted})
}
fn state(db: &NativeDatabase, c: &Cancel) -> Value {
    let cap = db.capabilities(c).unwrap();
    assert_eq!(cap.format_revision, FORMAT_REVISION);
    assert_eq!(cap.index_version, INDEX_VERSION);
    db.read(c, |s| {
        let mut records = Vec::new();
        s.visit(|record| {
            records.push(record);
            Ok(())
        })?;
        let mut ids = Vec::new();
        let mut after = None;
        loop {
            let p = s.page(&query(), &request(after))?;
            assert_eq!(p.exact_total, Some(records.len() as u64));
            ids.extend(p.rows.iter().map(|row| row.header.id));
            after = p.next;
            if after.is_none() {
                break;
            }
        }
        assert_eq!(s.verify()?, records.len());
        Ok(
            json!({"snapshot":cap.snapshot,"format":cap.format_revision,"index":cap.index_version,
                  "records":records,"ids":ids,"cache":cap.opening_cache_positions,"profile":format!("{:?}",cap.profile),"extended_positions":cap.extended_occurrence_positions}),
        )
    })
    .unwrap()
}

fn write(root: &Path, profile: ProfileOptions) {
    let path = root.join("current.pbyte");
    let c = Cancel::default();
    let db = NativeDatabase::create(&path, profile, options()).unwrap();
    assert_eq!(db.capabilities(&c).unwrap().profile, profile);
    db.import_pgn(Input::new(PGN), 2, &c).unwrap();
    let initial = db.snapshot_id().unwrap();
    let record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let batch = vec![
        Mutation::InsertRecord(record.clone()),
        Mutation::InsertRecord(record),
    ];
    let receipt = db.commit_idempotent(initial, OLD_KEY, batch, &c).unwrap();
    assert_eq!(receipt.inserted, vec![GameId(3), GameId(4)]);
    let after_delete = db
        .commit(receipt.snapshot, vec![Mutation::Delete(GameId(3))], &c)
        .unwrap()
        .0;
    db.configure_opening_cache(after_delete, &[Start::Standard], &c)
        .unwrap();
    let expected = state(&db, &c);
    assert_eq!(expected["ids"], json!([1, 2, 4]));
    let first = db.read(&c, |s| s.page(&query(), &request(None))).unwrap();
    let next = first.next.clone().expect("old published cursor");
    let second = db
        .read(&c, |s| s.page(&query(), &request(Some(next))))
        .unwrap();
    let meta = json!({"initial": initial,"receipt":value_receipt(&receipt),"state":expected,
                      "first":first,"second":second});
    db.close();
    fs::write(
        root.join("expected.json"),
        serde_json::to_vec_pretty(&meta).unwrap(),
    )
    .unwrap();
    println!("PUBLISHED_WRITER_OK records=3 format={FORMAT_REVISION}");
}
fn read(root: &Path) {
    let path = root.join("current.pbyte");
    let c = Cancel::default();
    let m: Value = serde_json::from_slice(&fs::read(root.join("expected.json")).unwrap()).unwrap();
    let initial: Snapshot = serde_json::from_value(m["initial"].clone()).unwrap();
    let first: Page = serde_json::from_value(m["first"].clone()).unwrap();
    let old_cursor = first.next.expect("old cursor");
    let ro = NativeDatabase::open_read_only(&path, options()).unwrap();
    assert_eq!(state(&ro, &c), m["state"]);
    assert_eq!(
        value_receipt(
            &ro.read(&c, |s| s.mutation_receipt(OLD_KEY))
                .unwrap()
                .unwrap()
        ),
        m["receipt"]
    );
    assert_eq!(
        json!(ro
            .read(&c, |s| s.page(&query(), &request(Some(old_cursor.clone()))))
            .unwrap()),
        m["second"]
    );
    ro.close();

    let db = NativeDatabase::open(&path, options()).unwrap();
    let old_record = db.read(&c, |s| s.record(GameId(1))).unwrap();
    let batch = vec![
        Mutation::InsertRecord(old_record.clone()),
        Mutation::InsertRecord(old_record.clone()),
    ];
    let previous = db.snapshot_id().unwrap();
    let retry = db.commit_idempotent(initial, OLD_KEY, batch, &c).unwrap();
    assert_eq!(value_receipt(&retry), m["receipt"]);
    assert_eq!(db.snapshot_id().unwrap(), previous);
    assert_eq!(
        db.commit_idempotent(initial, OLD_KEY, vec![Mutation::Delete(GameId(1))], &c),
        Err(Error::Conflict)
    );

    let changes = vec![
        Mutation::Delete(GameId(2)),
        Mutation::InsertRecord(old_record.clone()),
    ];
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert_eq!(
        db.commit_idempotent(previous, NEW_KEY, changes.clone(), &cancelled),
        Err(Error::Cancelled)
    );
    assert_eq!(db.read(&c, |s| s.mutation_receipt(NEW_KEY)).unwrap(), None);
    assert_eq!(db.snapshot_id().unwrap(), previous);
    let next = db
        .commit_idempotent(previous, NEW_KEY, changes.clone(), &c)
        .unwrap();
    assert_eq!(next.inserted, vec![GameId(5)]);
    assert_eq!(next.snapshot.generation, previous.generation + 1);
    assert_eq!(
        db.read(&c, |s| s.page(&query(), &request(Some(old_cursor.clone())))),
        Err(Error::StaleCursor)
    );
    let final_state = state(&db, &c);
    assert_eq!(final_state["ids"], json!([1, 4, 5]));
    let compact = root.join("compacted.pbyte");
    db.compact_copy(&compact).unwrap();
    db.close();
    for path in [&path, &compact] {
        let db = NativeDatabase::open(path, options()).unwrap();
        assert_eq!(state(&db, &c), final_state);
        assert_eq!(
            db.read(&c, |s| s.mutation_receipt(OLD_KEY)).unwrap(),
            Some(retry.clone())
        );
        assert_eq!(
            db.commit_idempotent(previous, NEW_KEY, changes.clone(), &c)
                .unwrap(),
            next
        );
        assert_eq!(db.snapshot_id().unwrap(), next.snapshot);
        db.close();
    }
    assert!(NativeDatabase::create(
        &root.join("obsolete.pb"),
        ProfileOptions::BALANCED,
        options()
    )
    .is_err());
    assert!(!root.join("obsolete.pb").exists());
    println!("CURRENT_READER_OK records=3 old_receipt=true cursor=true new_receipt=true atomic_cancel=true compact_reopen=true");
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().expect("writer or reader");
    let root_arg = args.next().expect("fixture directory");
    let root = Path::new(&root_arg);
    assert!(args.next().is_none());
    match mode.to_str().unwrap() {
        "write-compact" => write(root, ProfileOptions::COMPACT),
        "write-balanced" => write(root, ProfileOptions::BALANCED),
        "write-extended" => write(root, ProfileOptions::EXTENDED),
        "read" => read(root),
        _ => panic!("unsupported mode"),
    }
}
