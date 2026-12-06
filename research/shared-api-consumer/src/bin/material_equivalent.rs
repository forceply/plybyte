//! Equivalent one-worker complete ascending ID output, no occurrence collection,
//! no pagination, exact count obtained from the same returned membership.
use cbvault::bridge::Database;
use cbvault::query::native_expression::{contracts as q, MetadataSession};
use cbvault_material_reference::query as r;
use sha2::{Digest, Sha256};
use std::{path::Path, time::Instant};
fn legacy_material(
    m: &q::MaterialCondition,
    last: u16,
    length: u16,
) -> cbvault_material_reference::query::MaterialQuery {
    use cbvault_material_reference::query as r;
    let count = |c: q::Count| r::Count {
        min: c.min,
        max: c.max,
    };
    let side = |s: q::SideMaterial| r::SideMaterial {
        queens: s.queens.map(count),
        rooks: s.rooks.map(count),
        bishops: s.bishops.map(count),
        knights: s.knights.map(count),
        pawns: s.pawns.map(count),
        minors: s.minors.map(count),
        total: s.total.map(count),
        pawn_flags: r::PawnFlags {
            doubled: s.pawn_flags.doubled,
            passed: s.pawn_flags.passed,
            connected: s.pawn_flags.connected,
            isolated: s.pawn_flags.isolated,
            backward: s.pawn_flags.backward,
        },
    };
    r::MaterialQuery {
        white: side(m.white),
        black: side(m.black),
        ignore_colours: m.ignore_colours,
        difference: m.difference,
        total: m.total,
        tablebases: m.tablebases,
        opposite_bishops: m.opposite_bishops,
        even_bishops: m.even_bishops,
        good_bishop: m.good_bishop,
        bad_bishop: m.bad_bishop,
        blocked: m.blocked,
        not_blocked: m.not_blocked,
        symmetric: m.symmetric,
        not_symmetric: m.not_symmetric,
        both_wings: m.both_wings,
        one_wing: m.one_wing,
        length,
        last,
        numbering: r::MoveNumbering::Relative,
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let source = Path::new(&args[0]);
    let db = Database::open(source).unwrap();
    let reference = cbvault_material_reference::bridge::Database::open(source).unwrap();
    let session = MetadataSession::new(&db).unwrap();
    assert_eq!(db.records(), reference.records());
    let side = q::SideMaterial {
        queens: Some(q::Count::exactly(0)),
        rooks: Some(q::Count::exactly(1)),
        minors: Some(q::Count::exactly(0)),
        ..Default::default()
    };
    let rook = q::MaterialCondition {
        white: side,
        black: side,
        ..Default::default()
    };
    let passed = q::MaterialCondition {
        white: q::SideMaterial {
            pawn_flags: q::PawnFlags {
                passed: Some(true),
                doubled: Some(false),
                ..Default::default()
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let backward = q::MaterialCondition {
        white: q::SideMaterial {
            pawn_flags: q::PawnFlags {
                backward: Some(true),
                ..Default::default()
            },
            ..Default::default()
        },
        ignore_colours: true,
        ..Default::default()
    };
    let difference = q::MaterialCondition {
        black: q::SideMaterial {
            pawns: Some(q::Count::exactly(-1)),
            ..Default::default()
        },
        difference: true,
        ignore_colours: true,
        ..Default::default()
    };
    let total = q::MaterialCondition {
        white: q::SideMaterial {
            minors: Some(q::Count { min: 0, max: 1 }),
            ..Default::default()
        },
        total: true,
        ..Default::default()
    };
    let opposite = q::MaterialCondition {
        opposite_bishops: true,
        ..Default::default()
    };

    let mut results = serde_json::Map::new();
    for (name, condition, last, length) in [
        ("rook-ending", rook, 999, 1),
        ("passed-length3", passed, 40, 3),
        ("backward-swapped", backward, 999, 1),
        ("signed-difference", difference, 40, 1),
        ("total-minors", total, 999, 1),
        ("opposite-bishops", opposite, 999, 1),
    ] {
        let old = r::GameDataQuery {
            material: Some(legacy_material(&condition, last, length)),
            ..Default::default()
        };
        let w = q::Window::new(
            1,
            last,
            length,
            cbvault::query::MoveNumbering::Relative,
            q::VariationScope::Mainline,
        )
        .unwrap();
        let query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(q::Expr::atom(q::BoardAtom::Material(condition)), w).unwrap(),
        )));
        let mut legacy_ms = Vec::new();
        let mut shared_ms = Vec::new();
        let mut expected = None;
        let mut counts = None;
        for round in 0..10 {
            let mut a = None;
            let mut b = None;
            for shared in if round % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                let t = Instant::now();
                if shared {
                    let (ids, diag) = session
                        .search_ids(&query, q::Cancellation::default())
                        .unwrap();
                    // Normalize output representation in both timed arms.
                    let ids: Vec<u64> = ids.into_iter().map(|id| id.0).collect();
                    let elapsed = t.elapsed().as_secs_f64() * 1000.;
                    if round > 0 {
                        shared_ms.push(elapsed);
                    }
                    assert_eq!(diag.matches, ids.len() as u64);
                    b = Some((ids, diag.replayed_records));
                } else {
                    let found = r::search(&reference, &old, 1).unwrap();
                    assert!(found.complete && found.failed == 0);
                    let ids: Vec<u64> = found.ids.into_iter().map(u64::from).collect();
                    let elapsed = t.elapsed().as_secs_f64() * 1000.;
                    if round > 0 {
                        legacy_ms.push(elapsed);
                    }
                    a = Some((ids, found.replayed));
                }
            }
            let (a, ar) = a.unwrap();
            let (b, br) = b.unwrap();
            assert_eq!(a, b, "{name} exact full membership");
            if let Some(ref prior) = expected {
                assert_eq!(&a, prior);
            }
            counts = Some((ar, br));
            expected = Some(a);
        }
        let ids = expected.unwrap();
        let mut hash = Sha256::new();
        for id in &ids {
            hash.update(id.to_be_bytes());
        }
        results.insert(name.into(),serde_json::json!({"count":ids.len(),"sha256":format!("{:x}",hash.finalize()),"legacy_ms":legacy_ms,"shared_ms":shared_ms,"replayed":counts.unwrap()}));
    }
    println!(
        "{}",
        serde_json::json!({"complete":true,"records":db.records(),"workers":1,"projection":"all ascending IDs plus exact count; no occurrences; no pagination","warmups":1,"paired_repetitions":9,"results":results})
    );
}
