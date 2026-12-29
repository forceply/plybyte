//! Cross-backend parity is asserted only for the explicitly preserved
//! plain text and NAG fixture. Native source coverage is not projected
//! into the imported logical store by this test.
use cbvault::bridge::Database;
use cbvault::query::{contracts as cq, NativeQuerySession};
use cbvault_fixtures::{twocbh, TempDb};
use gigachess::Board;
use plybyte::{query as q, Cancel, NativeDatabase, NativeOptions, ProfileOptions};
use q::annotation::{Attachment, Criterion, Demand, Inventory, Kind, Predicate, Scope, Value};
use q::Capabilities;
use std::time::Duration;

fn atom(scope: Scope, criterion: Criterion) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)))
}
// In the native format, zero is a reference to entity 0, not absence.
// This fixture has no entity records, so all eight game entity references
// must be -1. Do not weaken CBVault's malformed-reference validation.
fn no_entities(record: &mut [u8; 192]) {
    record[0x18..0x58].fill(0xff);
}

#[test]
fn coordinated_plain_annotations_and_explicit_inventory() {
    let temp = TempDb::create("coordinated-annotations");
    let mut builder = twocbh::Builder::new();
    let e4 = builder.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    let d4 = builder.moves(2, &twocbh::words(&mut Board::startpos(), "d2d4"));
    let a = builder.annotations(&twocbh::annotations(&[(
        0,
        vec![
            twocbh::text_annotation(false, 0, "alpha marker"),
            twocbh::symbols_annotation(3, 0, 0),
        ],
    )]));
    no_entities(builder.annotated_game(e4, a));
    let a = builder.annotations(&twocbh::annotations(&[(
        0,
        vec![
            twocbh::text_annotation(false, 0, "beta marker"),
            twocbh::symbols_annotation(5, 0, 0),
        ],
    )]));
    no_entities(builder.annotated_game(d4, a));
    no_entities(builder.game(e4));
    builder.write_to(&temp);
    let source = temp.base();
    let cb = Database::open(&source).unwrap();
    let session = NativeQuerySession::new(&cb).unwrap();
    assert_eq!(
        session.capabilities().annotation_inventory(),
        Inventory::NativeSource
    );
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &temp.path(".pbyte"),
        ProfileOptions::BALANCED,
        NativeOptions {
            map_bytes: 128 * 1024 * 1024,
            max_read_age: Duration::from_secs(30),
        },
    )
    .unwrap();
    let imported = standalone_native_import_evaluation::import_chessbase(
        &db,
        &source,
        plybyte::records::Eligibility::Games,
        3,
        &c,
    )
    .unwrap();
    assert_eq!(imported.committed, 3);
    let (source_records, source_inventory) = browse_generic(&cb, &c).unwrap();
    let (stored_records, stored_inventory) = browse_generic(&db, &c).unwrap();
    // The selection is made once at the operation boundary. Both arms call
    // the same statically dispatched consumer; native errors stay classified.
    for selected in [Selected::ChessBase(&cb), Selected::PlyByte(&db)] {
        assert_eq!(selected.browse(&c).unwrap().0, source_records);
    }
    assert!(chessdb::read::Database::write_profiles(&cb).is_empty());
    assert!(chessdb::profile::supports(
        chessdb::read::Database::write_profiles(&db),
        chessdb::profile::SupportedProfile::experimental(
            chessdb::profile::Profile::DurableBatchWriter
        )
    ));
    let cb_headers = chessdb::read::Database::read(&cb, &c, |s| check_headers(s)).unwrap();
    let pb_headers = chessdb::read::Database::read(&db, &c, |s| check_headers(s)).unwrap();
    assert_eq!(cb_headers, pb_headers);
    chessdb::read::Database::read(&cb, &c, |s| check_active_only(s)).unwrap();
    chessdb::read::Database::read(&db, &c, |s| check_active_only(s)).unwrap();
    assert_eq!(source_records, stored_records);
    assert_eq!(source_inventory, Inventory::NativeSource);
    assert_eq!(stored_inventory, Inventory::StoredLogical);
    assert_eq!(
        source_records
            .iter()
            .map(|(id, _)| id.0)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    chessdb::read::Database::read(&cb, &c, |s| check_opening(s)).unwrap();
    chessdb::read::Database::read(&db, &c, |s| check_opening(s)).unwrap();

    chessdb::read::Database::read(&cb, &c, |s| {
        check_stream(s, &source_records, source_inventory)
    })
    .unwrap();
    chessdb::read::Database::read(&db, &c, |s| {
        check_stream(s, &stored_records, stored_inventory)
    })
    .unwrap();

    let any = atom(Scope::Any, Criterion::Any);
    let alpha = atom(Scope::MainlineMove, Criterion::WholeWord("alpha".into()));
    let symbol = atom(Scope::Any, Criterion::Symbol(3));
    let mut board = Board::startpos();
    board
        .play_checkered(gigachess::san::san_to_move(&board, "e4").unwrap())
        .unwrap();
    let exact = q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(&board))),
            q::Window::new(
                1,
                2,
                1,
                cbvault::query::MoveNumbering::Relative,
                q::VariationScope::Mainline,
            )
            .unwrap(),
        )
        .unwrap(),
    ));
    let cases = [
        (any.clone(), vec![1, 2]),
        (any.clone().negate(), vec![3]),
        (alpha.clone(), vec![1]),
        (symbol.clone(), vec![1]),
        (symbol.clone().negate(), vec![2, 3]),
        (alpha.clone().and(symbol.clone()), vec![1]),
        (atom(Scope::Any, Criterion::Kind(Kind::Text)), vec![1, 2]),
        (symbol.and(exact.clone()), vec![1]),
        (any.negate().and(exact), vec![3]),
    ];
    let request = q::PageRequest::new(10).unwrap().with_total();
    db.read(&c, |s| {
        let caps = q::QueryPages::capabilities(s);
        assert_eq!(caps.annotation_inventory(), Inventory::StoredLogical);
        for (e, expected) in cases {
            // The compiler enforces identical nominal contract types.
            let native: cq::Query =
                q::Query::new(e.clone()).with_annotation_inventory(Inventory::NativeSource);
            let logical = q::Query::new(e).with_annotation_inventory(Inventory::StoredLogical);
            let a = session
                .page(&native, &request, q::Cancellation::default())
                .unwrap();
            let b = q::QueryPages::page(s, &logical, &request, q::Cancellation::default())?;
            assert_eq!(a.exact_total, b.exact_total);
            assert_eq!(a.exact_total, Some(expected.len() as u64));
            assert_eq!(a.ids.iter().map(|id| id.0).collect::<Vec<_>>(), expected);
            let mapped = b
                .ids
                .iter()
                .map(|id| {
                    s.record(plybyte::GameId(id.0))
                        .unwrap()
                        .attributes
                        .provenance
                        .as_ref()
                        .and_then(|p| p.source_record())
                        .unwrap()
                        .0
                })
                .collect::<Vec<_>>();
            assert_eq!(mapped, expected);
            assert!(q::QueryPages::page(s, &native, &request, q::Cancellation::default()).is_err());
            assert!(session
                .page(&logical, &request, q::Cancellation::default())
                .is_err());
        }
        // Same resolved move, not a claimed source-format reconstruction.
        let mut cb_text = Vec::new();
        let mut scratch = Vec::new();
        session
            .visit_resolved_annotations(
                cbvault::query::GameId(1),
                Demand::ALL,
                &mut scratch,
                |a| {
                    if let Value::Text(t) = a.value {
                        if let Attachment::Move {
                            path,
                            ply,
                            placement,
                        } = a.attachment
                        {
                            cb_text.push((path.to_vec(), ply, placement, t.to_owned()));
                        }
                    }
                    Ok(())
                },
                q::Cancellation::default(),
            )
            .unwrap();
        let mut pb_text = Vec::new();
        s.visit_shared_annotations(plybyte::GameId(1), Demand::ALL, |a| {
            if let Value::Text(t) = a.value {
                if let Attachment::Move {
                    path,
                    ply,
                    placement,
                } = a.attachment
                {
                    pb_text.push((path.to_vec(), ply, placement, t.to_owned()));
                }
            }
            Ok(())
        })?;
        assert_eq!(cb_text, pb_text);
        assert_eq!(pb_text.len(), 1);
        Ok(())
    })
    .unwrap();
    db.close();
}

// One exact common nominal identity, with no compatibility model.
#[test]
fn canonical_query_identity() {
    let query = chessdb::query::Query::new(chessdb::query::Expr::True);
    let _: &cbvault::query::contracts::Query = &query;
    let _: &plybyte::query::Query = &query;
    let board = gigachess::Board::startpos();
    let _ = chessdb::query::ExactPosition::from_board(&board);
}

enum Selected<'a> {
    ChessBase(&'a Database),
    PlyByte(&'a NativeDatabase),
}
impl Selected<'_> {
    fn browse(&self, cancel: &Cancel) -> Result<BrowseResult, chessdb::read::ErrorKind> {
        use chessdb::read::ClassifiedError;
        match self {
            Self::ChessBase(db) => browse_generic(*db, cancel).map_err(|e| e.kind()),
            Self::PlyByte(db) => browse_generic(*db, cancel).map_err(|e| e.kind()),
        }
    }
}

type BrowseResult = (Vec<(chessdb::GameId, Vec<u16>)>, Inventory);
fn browse_generic<D: chessdb::read::Database>(
    db: &D,
    cancel: &Cancel,
) -> Result<BrowseResult, D::Error>
where
    for<'a> D::Session<'a>: chessdb::read::RecordBrowse + chessdb::read::RecordRead,
{
    use chessdb::read::{ProjectionCoverage, RecordBrowse, RecordRead, Session};
    db.read(cancel, |s| {
        use chessdb::profile::{supports, Profile as P, SupportedProfile as S};
        for profile in [
            P::RecordBrowse,
            P::RecordRead,
            P::QueryPages,
            P::QueryWitnesses,
            P::QueryCount,
            P::OpeningStatistics,
            P::OpeningRows,
            P::OpeningCount,
            P::RecordStream,
        ] {
            assert!(supports(s.profiles(), S::experimental(profile)));
        }
        let mut records = Vec::new();
        let mut inventory = None;
        let mut scratch = <D::Session<'_> as RecordRead>::Scratch::default();
        let mut request = q::PageRequest::new(1).unwrap();
        loop {
            let page = s.browse(q::Eligibility::Games, &request)?;
            assert_eq!(page.exact_total, None);
            for id in page.ids {
                let value = s.read_record(id, &mut scratch)?;
                assert_eq!(value.record.game.header.id, id);
                let observed = value.coverage.summary().inventory();
                assert!(inventory.is_none_or(|old| old == observed));
                inventory = Some(observed);
                records.push((
                    id,
                    value
                        .record
                        .game
                        .line
                        .moves
                        .iter()
                        .map(|m| m.word)
                        .collect(),
                ));
            }
            match page.next {
                Some(cursor) => request = q::PageRequest::new(1).unwrap().after(cursor),
                None => break,
            }
        }
        assert_eq!(
            s.browse(q::Eligibility::Games, &q::PageRequest::count_only())?
                .exact_total,
            Some(3)
        );
        Ok((records, inventory.expect("fixture has games")))
    })
}

fn check_opening<
    S: chessdb::read::Session + chessdb::read::OpeningExplorer + chessdb::read::SearchCount,
>(
    s: &S,
) -> Result<(), S::Error> {
    let query = q::Query::new(q::Expr::True);
    let target = q::ExactPosition::from_board(&Board::startpos());
    let stats = s.opening_statistics(&query, &target)?;
    assert_eq!(stats.total, 3);
    assert_eq!(s.opening_count(&query, &target)?, 3);
    assert_eq!(s.query_count(&query)?, 3);
    let rows = s.opening_rows(&query, &target, &q::PageRequest::new(1).unwrap())?;
    assert_eq!(rows.page.ids, [chessdb::GameId(1)]);
    assert_eq!(rows.page.exact_total, None);
    Ok(())
}

fn check_stream<S: chessdb::read::RecordStream>(
    session: &S,
    expected: &[(chessdb::GameId, Vec<u16>)],
    inventory: Inventory,
) -> Result<(), S::Error> {
    use chessdb::read::{ClassifiedError, ErrorKind, ProjectionCoverage, VisitError};
    let mut delivered = 0;
    let catalogue = session
        .stream_records(q::Eligibility::GamesAndAnalysis, |r| {
            assert_eq!(r.record.game.header.id, expected[delivered].0);
            assert_eq!(
                r.record
                    .game
                    .line
                    .moves
                    .iter()
                    .map(|n| n.word)
                    .collect::<Vec<_>>(),
                expected[delivered].1
            );
            assert_eq!(r.coverage.summary().inventory(), inventory);
            delivered += 1;
            Ok::<(), chessdb::record::Error>(())
        })
        .unwrap_or_else(|e| panic!("stream: {e}"));
    assert_eq!(delivered, expected.len());
    assert_eq!(catalogue.active.games, expected.len() as u64);
    assert_eq!(catalogue.selected, expected.len() as u64);
    let analyses = session
        .stream_records(
            q::Eligibility::Analysis,
            |_| -> Result<(), chessdb::record::Error> { panic!("game delivered as analysis") },
        )
        .unwrap_or_else(|e| panic!("analysis stream: {e}"));
    assert_eq!(analyses.active.games, expected.len() as u64);
    assert_eq!(analyses.selected, 0);
    assert!(
        matches!(session.stream_records(q::Eligibility::GuidingTexts, |_| -> Result<(), chessdb::record::Error> { panic!("unsupported scope delivered") }), Err(VisitError::Request(e)) if e.kind() == ErrorKind::Unsupported)
    );
    let mut prefix = 0;
    assert!(matches!(
        session.stream_records(q::Eligibility::Games, |_| {
            prefix += 1;
            Err(chessdb::record::Error::Cancelled)
        }),
        Err(VisitError::Visitor(chessdb::record::Error::Cancelled))
    ));
    assert_eq!(prefix, 1);
    Ok(())
}

type HeaderResult = Vec<(chessdb::GameId, Option<String>, Option<u32>)>;
#[derive(Default)]
struct Headers(HeaderResult);
impl chessdb::header::Visitor for Headers {
    type Error = chessdb::record::Error;
    fn header<V: q::MetadataView>(
        &mut self,
        id: chessdb::GameId,
        view: chessdb::header::Projection<'_, V>,
    ) -> Result<(), chessdb::record::Error> {
        use chessdb::header::Value;
        let event = match view.get(q::Field::Text(q::TextField::Event)) {
            Some(Value::Text(q::Fact::Value(s))) => Some(s.to_owned()),
            Some(Value::Text(q::Fact::Missing)) => None,
            other => panic!("event projection: {other:?}"),
        };
        let year = match view.get(q::Field::Number(q::NumberField::Year)) {
            Some(Value::Number(q::Fact::Value(y))) => Some(y),
            Some(Value::Number(q::Fact::Missing)) => None,
            other => panic!("year projection: {other:?}"),
        };
        assert_eq!(view.get(q::Field::Score), None);
        self.0.push((id, event, year));
        Ok(())
    }
}
fn check_headers<S: chessdb::header::HeaderReader>(s: &S) -> Result<HeaderResult, S::Error> {
    use chessdb::read::{ClassifiedError, ErrorKind};
    let ids = [chessdb::GameId(3), chessdb::GameId(1), chessdb::GameId(3)];
    let fields = [
        q::Field::Text(q::TextField::Event),
        q::Field::Number(q::NumberField::Year),
    ];
    let mut visitor = Headers::default();
    s.visit_headers(
        chessdb::header::Request::indexed(&ids, &fields),
        &mut visitor,
    )
    .unwrap_or_else(|e| panic!("headers: {e}"));
    assert_eq!(visitor.0.iter().map(|r| r.0).collect::<Vec<_>>(), ids);
    assert_eq!(visitor.0[0], visitor.0[2]);
    assert!(
        matches!(s.visit_headers(chessdb::header::Request::indexed(&ids,&[q::Field::Text(q::TextField::GuidingTextBody)]),&mut visitor),Err(chessdb::read::VisitError::Request(e)) if e.kind()==ErrorKind::Unsupported)
    );
    assert_eq!(visitor.0.len(), 3);
    Ok(visitor.0)
}
fn check_active_only<
    S: q::QueryPages + chessdb::read::SearchCount + chessdb::read::OpeningCount,
>(
    s: &S,
) -> Result<(), S::Error> {
    use chessdb::read::{ClassifiedError, ErrorKind};
    let query =
        q::Query::new(q::Expr::True).with_state(chessdb::lifecycle::StateSelection::MarkedDeleted);
    assert!(
        matches!(s.page(&query,&q::PageRequest::new(1).unwrap(),q::Cancellation::default()),Err(e) if e.kind()==ErrorKind::Unsupported)
    );
    assert!(matches!(s.query_count(&query),Err(e) if e.kind()==ErrorKind::Unsupported));
    assert!(
        matches!(s.opening_count(&query,&q::ExactPosition::from_board(&Board::startpos())),Err(e) if e.kind()==ErrorKind::Unsupported)
    );
    Ok(())
}
