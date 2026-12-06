//! Cross-backend parity is asserted only for the explicitly preserved
//! plain text and NAG fixture. Native source coverage is not projected
//! into the imported logical store by this test.
use cbvault::bridge::Database;
use cbvault::query::native_expression::{contracts as cq, MetadataSession};
use cbvault_fixtures::{twocbh, TempDb};
use gigachess::Board;
use plybyte::{native_query as q, Cancel, IndexOptions, NativeDatabase, NativeOptions};
use q::annotation::{Attachment, Criterion, Demand, Inventory, Kind, Predicate, Scope, Value};
use q::Capabilities;
use std::time::Duration;

fn atom(scope: Scope, criterion: Criterion) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Annotation(Predicate { scope, criterion }))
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
    builder.annotated_game(e4, a);
    let a = builder.annotations(&twocbh::annotations(&[(
        0,
        vec![
            twocbh::text_annotation(false, 0, "beta marker"),
            twocbh::symbols_annotation(5, 0, 0),
        ],
    )]));
    builder.annotated_game(d4, a);
    builder.game(e4);
    builder.write_to(&temp);
    let source = temp.base();
    let cb = Database::open(&source).unwrap();
    let session = MetadataSession::new(&cb).unwrap();
    assert_eq!(
        session.capabilities().annotation_inventory(),
        Inventory::NativeSource
    );
    let c = Cancel::default();
    let db = NativeDatabase::create(
        &temp.path(".pb"),
        IndexOptions::PERSONAL,
        NativeOptions {
            map_bytes: 128 * 1024 * 1024,
            max_read_age: Duration::from_secs(30),
        },
    )
    .unwrap();
    let imported = plybyte::native_import::import_chessbase(
        &db,
        &source,
        plybyte::records::RecordScope::Games,
        3,
        &c,
    )
    .unwrap();
    assert_eq!(imported.committed, 3);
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
        let caps = s.shared_metadata_capabilities();
        assert_eq!(caps.annotation_inventory(), Inventory::StoredLogical);
        for (e, expected) in cases {
            // The compiler enforces identical nominal contract types.
            let native: cq::Query =
                q::Query::new(e.clone()).with_annotation_inventory(Inventory::NativeSource);
            let logical = q::Query::new(e).with_annotation_inventory(Inventory::StoredLogical);
            let a = session
                .page(&native, &request, q::Cancellation::default())
                .unwrap();
            let b = s.shared_query_page(&logical, &request)?;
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
                        .source_record
                        .unwrap()
                        .0
                })
                .collect::<Vec<_>>();
            assert_eq!(mapped, expected);
            assert!(s.shared_query_page(&native, &request).is_err());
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

// This is the actual published API, not a Git-path substitute. Keep the
// existing public re-exports nominally interchangeable across releases.
#[test]
fn published_query_identity_and_backward_compatible_construction() {
    let query = chessdb::query::Query::new(chessdb::query::Expr::True);
    let _: &cbvault::query::native_expression::contracts::Query = &query;
    let _: &plybyte::native_query::Query = &query;
    let board = gigachess::Board::startpos();
    let _ = chessdb::query::ExactPosition::from_board(&board);
}
