// Direct generated logical records, native LMDB only. No PGN intermediate.
use chessdb::{
    metadata::*,
    query as q,
    record::{
        records::{PlayableRecord, RecordAttributes},
        Annotation, Cancel, Entity, Game, Header, Line, Node, Start,
    },
};
use gigachess::{Move, Square};
use plybyte_index::Source;
use plybyte_native::unified_api::{IndexOptions, Mutation, UnifiedLab};
use serde_json::json;
use std::{
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};
type Any<T> = Result<T, Box<dyn std::error::Error>>;
const MAP: usize = 512 * 1024 * 1024;
fn record(i: u64, kind: &str) -> PlayableRecord {
    let node = |f: &str, t: &str| Node {
        word: Move::quiet(Square::from_alg(f).unwrap(), Square::from_alg(t).unwrap()).word(),
        annotation: Annotation {
            before: vec![],
            after: vec![],
            nags: vec![],
        },
        alternatives: vec![],
    };
    let g = Game {
        header: Header {
            id: chessdb::GameId(i + 1),
            white: Entity {
                id: None,
                name: Some(format!("Player {}", i % 431)),
            },
            black: Entity {
                id: None,
                name: Some("Opponent".into()),
            },
            event: Entity::default(),
            site: Entity::default(),
            date: PartialDate {
                year: 2000 + (i % 25) as u16,
                month: None,
                day: None,
            },
            white_elo: Fact::Value((1500 + i % 1200) as u32),
            black_elo: Fact::Value(2100),
            result: Fact::Value(Score::WhiteWin),
            eco: None,
            round: None,
            tags: Default::default(),
            mainline_plies: 4,
        },
        start: Start::Standard,
        line: Line {
            initial_comments: vec![],
            moves: vec![
                node("e2", "e4"),
                node("e7", "e5"),
                node("g1", "f3"),
                node("b8", "c6"),
            ],
        },
    };
    let mut a = RecordAttributes::authored(&g).unwrap();
    if kind != "bare" {
        let mut extra = AdditionalMetadata {
            event_date: Fact::Value(PartialDate {
                year: 2020,
                month: Some(1),
                day: None,
            }),
            award_method: Fact::Value(AwardMethod::NonForfeit),
            counts: [
                Fact::Unsupported,
                Fact::Value(ReportedCount {
                    value: 2,
                    unit: CountUnit::FullMoves,
                    precision: CountPrecision::Unspecified,
                }),
            ],
            ..Default::default()
        };
        if kind == "rich" {
            extra.details_mut().ratings[0]
                .set(
                    RatingKind {
                        system: RatingSystem::Uscf,
                        category: RatingCategory::Unspecified,
                    },
                    Fact::Value(2100),
                )
                .unwrap();
            extra.details_mut().provenance.push(
                SourceProvenance::new(
                    "forceply.scidvault",
                    "si4-index",
                    1,
                    Some(chessdb::GameId(i)),
                    &[3; 47],
                )
                .unwrap()
                .with_origin(q::Snapshot {
                    source: [5; 16],
                    generation: 1,
                }),
            );
        }
        a.additional = Some(Box::new(extra));
    }
    PlayableRecord {
        game: g,
        attributes: a,
    }
}
fn main() -> Any<()> {
    let a: Vec<_> = std::env::args().collect();
    let mode = &a[1];
    let path = Path::new(&a[2]);
    let kind = &a[3];
    let n: u64 = a[4].parse()?;
    let c = Cancel::default();
    if mode == "create" {
        let db = UnifiedLab::open_configured(
            path,
            Some(([73; 16], IndexOptions::REFERENCE)),
            false,
            MAP,
            Duration::from_secs(600),
        )?;
        let mut sid = db.read(|s, _| Ok(s.id()))?;
        let t = Instant::now();
        for base in (0..n).step_by(128) {
            let changes = (base..n.min(base + 128))
                .map(|i| Mutation::InsertRecord(record(i, kind)))
                .collect();
            let (next, ids) = db.apply(sid, changes, &c)?;
            assert_eq!(ids[0].0, base + 1);
            sid = next;
        }
        let ns = t.elapsed().as_nanos();
        let table = db.read(|s, _| s.physical_table_bytes())?;
        db.read(|s, c| {
            assert_eq!(s.verify(c)?, n as usize);
            Ok(())
        })?;
        db.close();
        println!("{}", json!({"ns":ns as u64,"table_bytes":table,"n":n}));
        return Ok(());
    }
    let db = UnifiedLab::open_configured(path, None, true, MAP, Duration::from_secs(600))?;
    // Independent full logical check before timing, including provenance.
    db.read(|s, c| {
        assert_eq!(s.verify(c)?, n as usize);
        for i in 0..n {
            assert_eq!(
                s.playable_record(chessdb::GameId(i + 1), c)?,
                record(i, kind)
            );
        }
        Ok(())
    })?;
    let q = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(
        q::MetadataAtom::Text {
            field: TextField::White,
            mode: TextMatch::Exact,
            value: "Player 12".into(),
        },
    )));
    let expected: Vec<_> = (0..n)
        .filter(|i| i % 431 == 12)
        .map(|i| chessdb::GameId(i + 1))
        .collect();
    let req = if mode == "count" {
        q::PageRequest::count_only()
    } else {
        q::PageRequest::new(10)?.with_total()
    };
    let mut ts = vec![];
    for r in 0..7 {
        let t = Instant::now();
        db.read(|s, c| {
            match mode.as_str() {
                "retrieve" => {
                    for i in 0..n {
                        black_box(s.playable_record(chessdb::GameId(i + 1), c)?);
                    }
                }
                "page" | "count" => {
                    let got = s.shared_query_page(&q, &req, c)?;
                    assert_eq!(got.exact_total, Some(expected.len() as u64));
                    assert_eq!(got.ids, expected[..req.limit().min(expected.len())]);
                }
                _ => panic!("mode"),
            }
            Ok(())
        })?;
        if r != 0 {
            ts.push(t.elapsed().as_nanos() as u64)
        }
    }
    ts.sort_unstable();
    println!(
        "{}",
        json!({"ns":(ts[2]+ts[3])/2,"n":n,"matches":expected.len()})
    );
    db.close();
    Ok(())
}
