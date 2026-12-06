//! Independent sequential receipt-enabled revision compatibility.
use plybyte::*;
use std::{io::Cursor, path::Path};
const PGN: &str = r#"[White "Alpha"]
[Black "Beta"]
[Result "*"]

1. e4 {main} (1. d4 d5 {branch}) e5 *

[White "Gamma"]
[Black "Delta"]
[Result "1-0"]

1. c4 e5 1-0

[White "Epsilon"]
[Black "Zeta"]
[Result "*"]

1. Nf3 d5 *
"#;
fn batch(request: &serde_json::Value) -> Result<Vec<Mutation>> {
    let game: Game =
        serde_json::from_value(request["game"].clone()).map_err(|e| Error::Io(e.to_string()))?;
    let record: records::PlayableRecord =
        serde_json::from_value(request["record"].clone()).map_err(|e| Error::Io(e.to_string()))?;
    let mut edited_game = game.clone();
    edited_game.header.white.name = Some("Edited first".into());
    let mut edited_record = record.clone();
    edited_record.game.header.black.name = Some("Edited second".into());
    Ok(vec![
        Mutation::Insert(game),
        Mutation::Replace(edited_game),
        Mutation::InsertRecord(record),
        Mutation::ReplaceRecord(edited_record),
        Mutation::Delete(GameId(3)),
    ])
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 3);
    let mode = args[0].to_str().unwrap();
    let path = Path::new(&args[1]);
    let request_file = Path::new(&args[2]);
    let opts = NativeOptions {
        map_bytes: 64 * 1024 * 1024,
        ..Default::default()
    };
    let c = Cancel::default();
    let key = MutationKey([92; 16]);
    if mode == "produce" {
        let db = NativeDatabase::create(path, IndexOptions::PERSONAL, opts)?;
        db.import_pgn(Cursor::new(PGN), 3, &c)?;
        let expected = db.snapshot_id()?;
        let (game, record) = db.read(&c, |s| Ok((s.game(GameId(1))?, s.record(GameId(2))?)))?;
        let request = serde_json::json!({"expected":expected,"game":game,"record":record});
        let r = db.commit_idempotent(expected, key, batch(&request)?, &c)?;
        assert_eq!(r.inserted, vec![GameId(4), GameId(5)]);
        assert_eq!(db.read(&c, |s| s.verify())?, 4);
        std::fs::write(
            request_file,
            serde_json::to_vec(
                &serde_json::json!({"request":request,"snapshot":r.snapshot,"inserted":r.inserted}),
            )?,
        )?;
        db.close();
    } else if mode == "retry" {
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(request_file)?)?;
        let request = &saved["request"];
        let expected: SnapshotId = serde_json::from_value(request["expected"].clone())?;
        let wanted: SnapshotId = serde_json::from_value(saved["snapshot"].clone())?;
        let inserted: Vec<GameId> = serde_json::from_value(saved["inserted"].clone())?;
        let db = NativeDatabase::open(path, opts)?;
        let live = db.snapshot_id()?;
        let r = db
            .read(&c, |s| s.mutation_receipt(key))?
            .ok_or("missing durable receipt")?;
        assert_eq!(r.snapshot, wanted);
        assert_eq!(r.inserted, inserted);
        assert_eq!(db.commit_idempotent(expected, key, batch(request)?, &c)?, r);
        assert_eq!(
            db.commit_idempotent(expected, key, vec![Mutation::Delete(GameId(1))], &c),
            Err(Error::Conflict)
        );
        assert_eq!(db.snapshot_id()?, live);
        assert_eq!(db.read(&c, |s| s.verify())?, 4);
        let mut copy = path.as_os_str().to_owned();
        copy.push(".compact");
        db.compact_copy(Path::new(&copy))?;
        db.close();
        let ro = NativeDatabase::open_read_only(Path::new(&copy), opts)?;
        assert_eq!(ro.read(&c, |s| s.mutation_receipt(key))?, Some(r));
        assert_eq!(ro.read(&c, |s| s.verify())?, 4);
        ro.close();
    } else {
        return Err("produce or retry".into());
    }
    println!("{{\"mode\":\"{mode}\",\"verified\":true}}");
    Ok(())
}
