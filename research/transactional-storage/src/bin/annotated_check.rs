use plybyte_core::*;
use plybyte_transactional_experiments::{self as s, semantic::ExperimentalDb};
use std::io::Cursor;
fn main() -> s::Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let engine = format!("{}+idx", a[1]);
    let path = std::path::Path::new(&a[2]);
    assert!(!path.exists());
    let c = Cancel::default();
    let games = plybyte_conformance::fixtures::semantic_games()?;
    let db = ExperimentalDb::open(&engine, path, [19; 16])?;
    let mut transport = Vec::new();
    for g in &games {
        plybyte_conformance::canonical::write_record(&mut transport, g)?;
        let b = s::encode(g)?;
        assert_eq!(s::decode(&b)?, *g);
        for cut in [0, 4, 7, b.len() - 1] {
            assert!(s::decode(&b[..cut]).is_err());
        }
        let mut trailing = b.clone();
        trailing.push(0);
        assert!(s::decode(&trailing).is_err());
        // Corrupt the mainline length before serde allocates.
        let mut bad = b.clone();
        let h = u32::from_le_bytes(bad[4..8].try_into()?) as usize;
        let i = 8
            + h
            + match &g.start {
                Start::Standard => 4,
                Start::Fen { fen, .. } => 4 + 8 + fen.len() + 1,
                Start::Board96(bytes) => 4 + 8 + bytes.len(),
            };
        bad[i..i + 8].fill(255);
        assert!(s::decode(&bad).is_err());
    }
    let mut tx = db.begin_write()?;
    assert_eq!(
        tx.import(
            ExchangeFormat::CanonicalV1,
            &mut Cursor::new(&transport),
            &c
        )?,
        games.len() as u64
    );
    tx.commit()?;
    let snap = db.snapshot()?;
    plybyte_conformance::suite::assert_records(snap.as_ref(), &games)?;
    for q in plybyte_conformance::fixtures::semantic_queries(&games) {
        plybyte_conformance::suite::assert_query_path(
            snap.id(),
            &games,
            &q,
            2,
            |q, p, c| snap.query(q, p, c),
            |q, c| snap.aggregate(q, c),
        )?;
    }
    let mut out = Vec::new();
    snap.export(ExchangeFormat::CanonicalV1, &mut out, &c)?;
    assert_eq!(transport, out);
    let mut tx = db.begin_write()?;
    let input=b"[White \"\xc3\x85sa\"]\n[Result \"*\"]\n\n{initial} 1. e4 $1 {comment} (1. d4 d5 (1... Nf6)) e5 *\n";
    assert_eq!(
        tx.import(ExchangeFormat::Pgn, &mut Cursor::new(input), &c)?,
        1
    );
    // Failure after a valid prefix must restore staged changes.
    let malformed = b"1. d4 *\n\n1. e5 *\n";
    assert!(tx
        .import(ExchangeFormat::Pgn, &mut Cursor::new(malformed), &c)
        .is_err());
    tx.commit()?;
    let new = db.snapshot()?;
    assert_eq!(new.verify(&c)?.games, games.len() as u64 + 1);
    let added = new.game(GameId(games.len() as u64 + 1), &c)?;
    let mut pgn = Vec::new();
    plybyte_core::pgn::write_pgn(&added, &mut pgn, &c)?;
    plybyte_core::pgn::read_pgn(pgn.as_slice(), &c, |mut g| {
        g.header.id = added.header.id;
        assert_eq!(g, added);
        Ok(())
    })?;
    // Dedicated PGN-exportable database, as Unknown result cannot be exported.
    let export_path = path.with_extension("pgn-control");
    let export_db = ExperimentalDb::open(&engine, &export_path, [20; 16])?;
    let mut tx = export_db.begin_write()?;
    tx.import(ExchangeFormat::Pgn, &mut Cursor::new(input), &c)?;
    tx.commit()?;
    let mut out = Vec::new();
    export_db
        .snapshot()?
        .export(ExchangeFormat::Pgn, &mut out, &c)?;
    let mut decoded = Vec::new();
    plybyte_core::pgn::read_pgn(out.as_slice(), &c, |g| {
        decoded.push(g);
        Ok(())
    })?;
    plybyte_conformance::suite::assert_records(export_db.snapshot()?.as_ref(), &decoded)?;
    let q = Query {
        filter: Filter::All,
        position: None,
        sort: Sort::Id,
    };
    let page = snap.query(
        &q,
        &PageRequest {
            limit: 1,
            after: None,
            exact_total: true,
        },
        &c,
    )?;
    let cursor = page.next.unwrap();
    assert!(matches!(
        new.query(
            &q,
            &PageRequest {
                limit: 1,
                after: Some(cursor.clone()),
                exact_total: true
            },
            &c
        ),
        Err(Error::StaleCursor)
    ));
    let mut forged = cursor;
    forged.opaque = vec![255; 8];
    assert!(matches!(
        snap.query(
            &q,
            &PageRequest {
                limit: 1,
                after: Some(forged),
                exact_total: true
            },
            &c
        ),
        Err(Error::StaleCursor)
    ));
    drop(db);
    let reopened = ExperimentalDb::open(&engine, path, [19; 16])?;
    assert_eq!(
        reopened.snapshot()?.verify(&c)?.games,
        games.len() as u64 + 1
    );
    println!("{engine} annotated canonical/PGN, corruption, cursor, queries, aggregation and reopen: pass");
    Ok(())
}
