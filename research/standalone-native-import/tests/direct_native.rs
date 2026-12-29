//! Independently authored MIT fixture bytes and expected native move trees.
use cbvault::bridge::{Database, ReadMode};
use cbvault_fixtures::{classic, twocbh, TempDb};
use gigachess::{Board, Move};
use plybyte::{
    cbvault_bridge::{stream_playable_records, NativeRecordReader},
    records::Eligibility,
    Cancel, Error, Line, NativeDatabase, NativeOptions, ProfileOptions,
};
use std::{collections::BTreeMap, fs, path::Path};

fn absent_entities(h: &mut [u8; 192]) {
    h[0x18..0x58].fill(0xff);
}
fn fixtures() -> [TempDb; 2] {
    use classic::Tok::{End, Mv, Var};
    let toks = [
        Mv("e2e4"),
        Mv("e7e5"),
        Var,
        Mv("g1f3"),
        Mv("b8c6"),
        Mv("d2d3"),
        End,
        Var,
        Mv("f1c4"),
        Var,
        Mv("g8f6"),
        End,
        Mv("f8c5"),
        Mv("d2d3"),
        End,
        Mv("d2d4"),
        End,
    ];
    let rec = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &toks, 0, false),
    );
    let mut a = classic::Builder::new();
    a.game(&rec);
    let mut items = (-1..=10)
        .map(|i| classic::text_item(i, i % 2 == 0, 42, &format!("index {i}")))
        .collect::<Vec<_>>();
    items.extend([
        classic::symbols_item(8, 3, 14, 140),
        classic::squares_item(3, &[(2, 1)]),
    ]);
    a.annotations(&classic::annotation_items(1, &items));
    a.game(&rec);
    a.text(&[]);
    let classic = a.write("direct-logical-classic");
    let mut main = Board::startpos();
    let mut words = twocbh::words(&mut main, "e2e4 e7e5");
    let mut alt = main;
    let mut sibling = main;
    words.extend(twocbh::words(&mut main, "g1f3"));
    words.push(0xfffd);
    words.extend(twocbh::words(&mut main, "b8c6 d2d3"));
    words.push(0xffff);
    words.extend(twocbh::words(&mut alt, "f1c4"));
    words.push(0xfffd);
    let mut nested = alt;
    words.extend(twocbh::words(&mut alt, "g8f6"));
    words.extend([0xfffd, 0xffff]);
    words.extend(twocbh::words(&mut nested, "f8c5 d2d3"));
    words.push(0xffff);
    words.extend(twocbh::words(&mut sibling, "d2d4"));
    words.push(0xffff);
    let modern = TempDb::create("direct-logical-modern");
    let mut b = twocbh::Builder::new();
    let off = b.moves(1, &words);
    // Independent fixture coordinates: classic stored replay visits the
    // complete mainline before its alternatives. Modern annotation positions
    // follow PGN emission order: e4, e5, Nf3, Bc4, Nf6, Bc5, d3,
    // d4, Nc6, d3. Encode the same logical labels in that order, without
    // asking either decoder to compute the expected mapping.
    let emission_to_classic = [-1, 0, 1, 2, 5, 6, 7, 8, 9, 3, 4, 10];
    let mut blocks = (-1..=10)
        .zip(emission_to_classic)
        .map(|(i, label)| {
            (
                i,
                vec![twocbh::text_annotation(
                    label % 2 == 0,
                    0,
                    &format!("index {label}"),
                )],
            )
        })
        .collect::<Vec<_>>();
    blocks[7].1.push(twocbh::symbols_annotation(3, 14, 140));
    blocks[9].1.push(twocbh::squares_annotation(&[(2, "a1")]));
    let ann = b.annotations(&twocbh::annotations(&blocks));
    absent_entities(b.annotated_game(off, ann));
    absent_entities(b.game(off));
    absent_entities(b.deleted_game(off));
    b.write_to(&modern);
    [classic, modern]
}
fn files(path: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(path)
        .unwrap()
        .map(|p| {
            let p = p.unwrap();
            (
                p.file_name().to_string_lossy().into_owned(),
                fs::read(p.path()).unwrap(),
            )
        })
        .collect()
}
fn moves(l: &Line) -> Vec<String> {
    l.moves
        .iter()
        .map(|n| Move::from_word(n.word).to_uci_string())
        .collect()
}
#[test]
fn direct_nested_tree_coverage_and_committed_prefix() {
    let mut expected_line = None;
    for fixture in fixtures() {
        let original = files(fixture.dir());
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = chessdb::read::DatabaseDriver::open(
                &cbvault::query::DatabaseFactory,
                fixture.base().to_path_buf(),
                mode,
                &Cancel::default(),
            )
            .unwrap();
            let mut reader = NativeRecordReader::new(&db);
            let native = reader.read(plybyte::GameId(1), &Cancel::default()).unwrap();
            let g = &native.record.game;
            assert_eq!(
                g.start.board().unwrap().to_board96().unwrap(),
                Board::startpos().to_board96().unwrap()
            );
            assert_eq!(moves(&g.line), ["e2e4", "e7e5", "g1f3", "b8c6", "d2d3"]);
            let alt = &g.line.moves[2].alternatives;
            assert_eq!(alt.len(), 2);
            assert_eq!(moves(&alt[0]), ["f1c4", "g8f6"]);
            let nested = &alt[0].moves[1].alternatives;
            assert_eq!(nested.len(), 1);
            assert_eq!(moves(&nested[0]), ["f8c5", "d2d3"]);
            assert_eq!(moves(&alt[1]), ["d2d4"]);
            assert_eq!(g.line.initial_comments, ["index -1"]);
            assert_eq!(g.line.moves[0].annotation.before, ["index 0"]);
            assert_eq!(g.line.moves[1].annotation.after, ["index 1"]);
            assert_eq!(alt[0].moves[0].annotation.after, ["index 5"]);
            assert_eq!(nested[0].moves[1].annotation.before, ["index 8"]);
            assert_eq!(nested[0].moves[1].annotation.nags, [140, 3, 14]);
            assert_eq!(alt[1].moves[0].annotation.after, ["index 9"]);
            if let Some(expected) = &expected_line {
                assert_eq!(&g.line, expected);
            } else {
                expected_line = Some(g.line.clone());
            }
            let c = &native.coverage;
            assert_eq!(
                (
                    c.source_items,
                    c.text_items,
                    c.symbol_items,
                    c.unrepresented_items
                ),
                (14, 11, 1, 2)
            );
            assert_eq!(c.unresolved_attachments, 1);
            assert_eq!(c.unsupported_codes.get(&4), Some(&1));
            assert_eq!(c.record_text_relocated, 1);
            assert_eq!(c.language_labels_not_stored, 11);
            assert_eq!(c.symbol_roles_not_stored, 1);
            assert!(c.metadata_coverage_incomplete);
            assert_eq!(
                native
                    .record
                    .attributes
                    .provenance
                    .as_ref()
                    .and_then(|p| p.source_record()),
                Some(plybyte::GameId(1))
            );
            let clean = reader.read(plybyte::GameId(2), &Cancel::default()).unwrap();
            assert_eq!(clean.coverage.source_items, 0);
            assert!(clean.record.game.line.initial_comments.is_empty());
            let c = Cancel::default();
            c.cancel();
            assert!(matches!(
                reader.read(plybyte::GameId(1), &c),
                Err(Error::Cancelled)
            ));
        }
        let mut count = 0;
        let catalogue = stream_playable_records(
            &fixture.base(),
            Eligibility::GamesAndAnalysis,
            &Cancel::default(),
            |_| {
                count += 1;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(catalogue.selected, 2);
        assert_eq!(catalogue.active.games, 2);
        assert_eq!(
            u128::from(catalogue.active.guiding_texts) + catalogue.marked_deleted.total(),
            1
        );
        assert_eq!(count, 2);
        let out = TempDb::create("direct-native-output");
        let db = NativeDatabase::create(
            &out.path(".pbyte"),
            ProfileOptions::BALANCED,
            NativeOptions::default(),
        )
        .unwrap();
        let c = Cancel::default();
        let failure = standalone_native_import_evaluation::import_chessbase_with_progress(
            &db,
            &fixture.base(),
            Eligibility::GamesAndAnalysis,
            1,
            &c,
            |p| {
                assert_eq!(p.committed, 1);
                assert_eq!(p.coverage.source_items, 14);
                c.cancel();
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(failure.error, Error::Cancelled);
        assert_eq!(failure.progress.committed, 1);
        assert_eq!(failure.progress.coverage.source_items, 14);
        assert!(failure.progress.catalogue.is_none());
        db.read(&Cancel::default(), |s| {
            assert_eq!(s.count()?, 1);
            let source = Database::open(fixture.base()).unwrap();
            let expected =
                NativeRecordReader::new(&source).read(plybyte::GameId(1), &Cancel::default())?;
            assert_eq!(s.record(plybyte::GameId(1))?, expected.record);
            Ok(())
        })
        .unwrap();
        db.close();
        assert_eq!(files(fixture.dir()), original);
    }
}

#[test]
fn custom_board96_and_null_moves_are_not_text_roundtripped() {
    use gigachess::{Color, Role};
    let pieces = [
        ("e8", Role::King, Color::Black),
        ("e2", Role::Pawn, Color::White),
        ("e1", Role::King, Color::White),
    ];
    let board = gigachess::fen::parse_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 10").unwrap();
    let mut setup = classic::start_position(&pieces, false, 0, 0);
    setup[3] = 10;
    let toks = [
        classic::Tok::Mv("--"),
        classic::Tok::Mv("e8d8"),
        classic::Tok::Mv("e2e4"),
        classic::Tok::Mv("--"),
        classic::Tok::End,
    ];
    let rec = classic::move_record(
        0x40 | 4,
        Some(&setup),
        None,
        &classic::encode(&board, &toks, 4, false),
    );
    let mut a = classic::Builder::new();
    a.game(&rec);
    a.annotations(&classic::annotation_items(
        1,
        &[
            classic::text_item(0, true, 42, "first"),
            classic::text_item(3, false, 42, "last"),
        ],
    ));
    let classic = a.write("direct-custom-classic");
    // Fixture builder's independent native encoded start layout.
    let mut words = vec![0xfffb, 10, 0, 0];
    // Use the same independently specified piece-word encoder as CBVault's fixtures.
    use cbvault_chess::movetable::{encode_piece_word, Color as C, Piece as P};
    words.extend([
        encode_piece_word(C::Black, P::King, 60).unwrap(),
        encode_piece_word(C::White, P::Pawn, 12).unwrap(),
        encode_piece_word(C::White, P::King, 4).unwrap(),
        0xfffc,
    ]);
    words.extend(twocbh::words(&mut { board }, "-- e8d8 e2e4 --"));
    let modern = TempDb::create("direct-custom-modern");
    let mut b = twocbh::Builder::new();
    let off = b.moves(1, &words);
    let ann = b.annotations(&twocbh::annotations(&[
        (0, vec![twocbh::text_annotation(true, 0, "first")]),
        (3, vec![twocbh::text_annotation(false, 0, "last")]),
    ]));
    absent_entities(b.annotated_game(off, ann));
    b.write_to(&modern);
    for f in [classic, modern] {
        let db = Database::open(f.base()).unwrap();
        let r = NativeRecordReader::new(&db)
            .read(plybyte::GameId(1), &Cancel::default())
            .unwrap();
        assert_eq!(
            r.record.game.start.board().unwrap().to_board96().unwrap(),
            board.to_board96().unwrap()
        );
        assert_eq!(r.record.game.line.moves.len(), 4);
        assert_eq!(r.record.game.line.moves[0].word, Move::NULL.word());
        assert_eq!(r.record.game.line.moves[3].word, Move::NULL.word());
        assert_eq!(r.record.game.line.moves[0].annotation.before, ["first"]);
        assert_eq!(r.record.game.line.moves[3].annotation.after, ["last"]);
        let mut pgn = Vec::new();
        plybyte::pgn::write_pgn(&r.record.game, &mut pgn, &Cancel::default()).unwrap();
        let mut decoded = Vec::new();
        plybyte::pgn::read_pgn(pgn.as_slice(), &Cancel::default(), |g| {
            decoded.push(g);
            Ok(())
        })
        .unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(
            decoded[0].start.board().unwrap().to_board96().unwrap(),
            board.to_board96().unwrap()
        );
        assert_eq!(decoded[0].line, r.record.game.line);
    }
}

#[test]
fn typed_plybyte_factory_reopens_existing_database() {
    use chessdb::read::DatabaseDriver;
    let tmp = TempDb::create("typed-plybyte-factory");
    let path = tmp.dir().join("typed.pbyte");
    let options = NativeOptions::default();
    let db = NativeDatabase::create(&path, ProfileOptions::COMPACT, options).unwrap();
    let snapshot = db.snapshot_id().unwrap();
    drop(db);
    let reopened = plybyte::DatabaseFactory
        .open(
            path,
            plybyte::OpenOptions {
                native: options,
                read_only: true,
            },
            &Cancel::default(),
        )
        .unwrap();
    assert_eq!(reopened.snapshot_id().unwrap(), snapshot);
    assert!(chessdb::read::Database::write_profiles(&reopened).is_empty());
}
